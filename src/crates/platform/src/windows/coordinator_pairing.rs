//! Store only this installation's explicitly approved pairing, never enumerate
//! or access unrelated credentials. LOCAL_MACHINE is non-roaming, per-user.
use sha2::{Digest, Sha256};
use std::path::Path;
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_NOT_FOUND},
    Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    },
};

pub const SUPPORTED: bool = true;
const LIMIT: usize = 2560; // CRED_MAX_CREDENTIAL_BLOB_SIZE

fn target(directory: &Path) -> Result<Vec<u16>, String> {
    let canonical = directory
        .canonicalize()
        .map_err(|_| "Pairing data directory unavailable")?;
    let key = Sha256::digest(canonical.to_string_lossy().to_lowercase().as_bytes());
    Ok(format!("AgentHUD:ExternalCoordinatorPairing:v1:{key:x}")
        .encode_utf16()
        .chain([0])
        .collect())
}

struct Credential(*mut CREDENTIALW);
impl Drop for Credential {
    fn drop(&mut self) {
        unsafe { CredFree(self.0.cast()) };
    }
}

pub fn read(directory: &Path) -> Result<Option<Vec<u8>>, String> {
    let target = target(directory)?;
    let mut raw = std::ptr::null_mut();
    if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) } == 0 {
        return if unsafe { GetLastError() } == ERROR_NOT_FOUND {
            Ok(None)
        } else {
            Err("Could not read coordinator pairing from Windows Credential Manager".into())
        };
    }
    if raw.is_null() {
        return Err("Invalid coordinator pairing credential".into());
    }
    let allocation = Credential(raw);
    let credential = unsafe { &*allocation.0 };
    let len = credential.CredentialBlobSize as usize;
    if len == 0 || len > LIMIT || credential.CredentialBlob.is_null() {
        return Err("Invalid coordinator pairing credential".into());
    }
    Ok(Some(
        unsafe { std::slice::from_raw_parts(credential.CredentialBlob, len) }.to_vec(),
    ))
}

pub fn write(directory: &Path, bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() || bytes.len() > LIMIT {
        return Err("Pairing scope is too large; choose fewer projects".into());
    }
    let mut target = target(directory)?;
    let mut credential: CREDENTIALW = unsafe { std::mem::zeroed() };
    credential.Type = CRED_TYPE_GENERIC;
    credential.TargetName = target.as_mut_ptr();
    credential.CredentialBlob = bytes.as_ptr().cast_mut();
    credential.CredentialBlobSize = bytes.len() as u32;
    credential.Persist = CRED_PERSIST_LOCAL_MACHINE;
    if unsafe { CredWriteW(&credential, 0) } == 0 {
        return Err("Could not save coordinator pairing in Windows Credential Manager".into());
    }
    Ok(())
}

pub fn delete(directory: &Path) -> Result<(), String> {
    let target = target(directory)?;
    if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0
        && unsafe { GetLastError() } != ERROR_NOT_FOUND
    {
        return Err("Could not revoke coordinator pairing in Windows Credential Manager".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn credential_roundtrip_and_revocation() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read(dir.path()).unwrap(), None);
        write(dir.path(), b"synthetic-test-record").unwrap();
        assert_eq!(
            read(dir.path()).unwrap().as_deref(),
            Some(b"synthetic-test-record".as_slice())
        );
        write(dir.path(), b"replacement").unwrap();
        assert_eq!(
            read(dir.path()).unwrap().as_deref(),
            Some(b"replacement".as_slice())
        );
        delete(dir.path()).unwrap();
        delete(dir.path()).unwrap();
        assert_eq!(read(dir.path()).unwrap(), None);
    }
}

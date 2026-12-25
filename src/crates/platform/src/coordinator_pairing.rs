//! Opt-in external coordinator pairing. The OS account is the trust boundary;
//! any process running as that account may access its own generic credential.
use std::path::Path;

#[cfg(target_os = "windows")]
#[path = "windows/coordinator_pairing.rs"]
mod native;
#[cfg(not(target_os = "windows"))]
#[path = "coordinator_pairing_unsupported.rs"]
mod native;

pub const SUPPORTED: bool = native::SUPPORTED;
pub fn read(directory: &Path) -> Result<Option<Vec<u8>>, String> {
    native::read(directory)
}
pub fn write(directory: &Path, bytes: &[u8]) -> Result<(), String> {
    native::write(directory, bytes)
}
pub fn delete(directory: &Path) -> Result<(), String> {
    native::delete(directory)
}

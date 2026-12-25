use std::path::Path;
pub const SUPPORTED: bool = false;
pub fn read(_: &Path) -> Result<Option<Vec<u8>>, String> {
    Ok(None)
}
pub fn write(_: &Path, _: &[u8]) -> Result<(), String> {
    Err("Persistent coordinator pairing is not supported on this platform".into())
}
pub fn delete(_: &Path) -> Result<(), String> {
    Err("Persistent coordinator pairing is not supported on this platform".into())
}

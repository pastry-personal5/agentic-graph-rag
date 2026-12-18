//! Darwin system calls used by the private file checks.
use crate::Error;
use std::{
    ffi::{CString, c_char, c_int},
    os::unix::ffi::OsStrExt,
    path::Path,
};

unsafe extern "C" {
    fn geteuid() -> u32;
    fn flock(fd: c_int, operation: c_int) -> c_int;
    fn arc4random_buf(buffer: *mut u8, length: usize);
    fn platform_no_allow_acl(path: *const c_char) -> bool;
}

pub fn uid() -> u32 {
    // No arguments or memory access.
    unsafe { geteuid() }
}

pub fn lock(fd: c_int) -> bool {
    // LOCK_EX | LOCK_NB. The caller keeps the file open until the lock is done.
    unsafe { flock(fd, 2 | 4) == 0 }
}

/// A random version 4 UUID.
pub fn new_id() -> Result<String, Error> {
    let mut bytes = [0u8; 16];
    // Darwin fills the entire live byte array.
    unsafe { arc4random_buf(bytes.as_mut_ptr(), bytes.len()) };
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    use std::fmt::Write;
    let mut id = String::with_capacity(36);
    for (index, byte) in bytes.iter().enumerate() {
        if [4, 6, 8, 10].contains(&index) {
            id.push('-');
        }
        write!(id, "{byte:02x}").map_err(|_| Error::Settings)?;
    }
    Ok(id)
}

pub fn no_allow_acl(path: &Path) -> bool {
    // The nul-terminated path remains valid for the call.
    CString::new(path.as_os_str().as_bytes())
        .is_ok_and(|path| unsafe { platform_no_allow_acl(path.as_ptr()) })
}

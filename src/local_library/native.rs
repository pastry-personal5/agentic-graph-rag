use super::{
    Failure,
    settings::{CheckedService, Target},
};
use std::{
    ffi::{CStr, CString, c_char, c_int, c_long},
    net::{SocketAddr, TcpStream},
    os::{fd::IntoRawFd, unix::ffi::OsStrExt},
    path::Path,
    ptr,
    time::Duration,
};

unsafe extern "C" {
    fn geteuid() -> u32;
    fn flock(fd: c_int, operation: c_int) -> c_int;
    fn arc4random_buf(buffer: *mut u8, length: usize);
    fn library_no_allow_acl(path: *const c_char) -> bool;
    fn library_http(
        fd: c_int,
        pid: c_int,
        home: *const c_char,
        conf: *const c_char,
        lock_path: *const c_char,
        log_path: *const c_char,
        port: c_int,
        method: *const c_char,
        url: *const c_char,
        timeout_ms: c_long,
        certificate: *const c_char,
        statement: *const c_char,
        username: *const c_char,
        password: *const c_char,
        response: *mut u8,
        capacity: usize,
        length: *mut usize,
    ) -> c_int;
}

pub fn uid() -> u32 {
    // No arguments or memory access.
    unsafe { geteuid() }
}

pub fn lock(fd: c_int) -> bool {
    // LOCK_EX | LOCK_NB. The caller keeps the file open until the lock is done.
    unsafe { flock(fd, 2 | 4) == 0 }
}

pub fn new_id() -> Result<String, Failure> {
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
        write!(id, "{byte:02x}").map_err(|_| Failure::Settings)?;
    }
    Ok(id)
}

fn c_path(path: &Path) -> Result<CString, Failure> {
    CString::new(path.as_os_str().as_bytes()).map_err(|_| Failure::Settings)
}

pub fn no_allow_acl(path: &Path) -> bool {
    // The nul-terminated path remains valid for the call.
    c_path(path).is_ok_and(|path| unsafe { library_no_allow_acl(path.as_ptr()) })
}

pub struct Password(Vec<u8>);

impl Password {
    // Every instance is ready for the native adapter, including fixture callers.
    pub fn from_input(password: String) -> Result<Self, Failure> {
        let password = Self(password.into_bytes());
        if password.0 == b"neo4j"
            || password.0.is_empty()
            || password.0.len() > 4096
            || password.0.contains(&0)
        {
            return Err(Failure::Credentials);
        }
        // Pushing in place could reallocate and free an unzeroed copy; `password`
        // is zeroed on drop. The raw config bytes still hold a copy, so this is best effort.
        let mut terminated = Vec::with_capacity(password.0.len() + 1);
        terminated.extend_from_slice(&password.0);
        terminated.push(0);
        Ok(Self(terminated))
    }

    #[cfg(test)]
    pub fn text(&self) -> &str {
        CStr::from_bytes_with_nul(&self.0)
            .unwrap()
            .to_str()
            .unwrap()
    }

    fn pointer(&self) -> *const c_char {
        self.0.as_ptr().cast()
    }
}

impl Drop for Password {
    fn drop(&mut self) {
        for byte in &mut self.0 {
            // Keep the overwrite observable even when the allocation is freed.
            unsafe { ptr::write_volatile(byte, 0) };
        }
    }
}

#[test]
fn password_is_validated_and_terminated_at_construction() {
    for invalid in [
        String::new(),
        "neo4j".into(),
        "a\0b".into(),
        "x".repeat(4097),
    ] {
        assert!(matches!(
            Password::from_input(invalid),
            Err(Failure::Credentials)
        ));
    }
    let input = "é".repeat(2048);
    let password = Password::from_input(input.clone()).unwrap();
    assert_eq!(password.text(), input);
}

pub const REQUEST_TIMEOUT: Duration = Duration::from_millis(4500);

pub struct Transport {
    target: Target,
    service: CheckedService,
    home: CString,
    conf: CString,
    lock_path: CString,
    log_path: CString,
    certificate: Option<CString>,
    username: CString,
}

impl Transport {
    pub fn connect(target: &Target) -> Result<Self, Failure> {
        let service = target.checked_service()?;
        let certificate = service
            .certificate
            .as_ref()
            .map(|cert| CString::new(cert.as_slice()).map_err(|_| Failure::Certificate))
            .transpose()?;
        Ok(Self {
            target: target.clone(),
            service,
            home: c_path(&target.home)?,
            conf: c_path(&target.conf)?,
            lock_path: c_path(&target.data.join("databases/store_lock"))?,
            log_path: c_path(&target.logs.join("neo4j.log"))?,
            certificate,
            username: CString::new(target.username.as_str()).map_err(|_| Failure::Settings)?,
        })
    }

    pub fn post(
        &self,
        database: &str,
        body: &str,
        password: Option<&Password>,
    ) -> Result<(u16, Vec<u8>), Failure> {
        let path = format!("/db/{database}/query/v2");
        self.request(c"POST", &path, body, password, REQUEST_TIMEOUT)
    }

    /// Send one request over a newly verified connection.
    pub fn request(
        &self,
        method: &CStr,
        path: &str,
        body: &str,
        password: Option<&Password>,
        timeout: Duration,
    ) -> Result<(u16, Vec<u8>), Failure> {
        let url = CString::new(format!("{}{path}", self.target.endpoint()))
            .map_err(|_| Failure::Settings)?;
        let body = CString::new(body).map_err(|_| Failure::Protocol)?;
        let address = SocketAddr::from((self.target.host, self.target.port));
        let socket = TcpStream::connect_timeout(&address, Duration::from_secs(2))
            .map_err(|_| Failure::Unavailable)?;
        let mut response = vec![0; 1024 * 1024];
        let mut length = 0;
        // Ownership of fd moves to the adapter. It verifies the actual
        // connected peer and writes at most response.len() bytes.
        let status = unsafe {
            library_http(
                socket.into_raw_fd(),
                self.service.pid,
                self.home.as_ptr(),
                self.conf.as_ptr(),
                self.lock_path.as_ptr(),
                self.log_path.as_ptr(),
                self.target.port.into(),
                method.as_ptr(),
                url.as_ptr(),
                timeout.as_millis() as c_long,
                self.certificate
                    .as_ref()
                    .map_or(ptr::null(), |cert| cert.as_ptr()),
                body.as_ptr(),
                self.username.as_ptr(),
                password.map_or(ptr::null(), Password::pointer),
                response.as_mut_ptr(),
                response.len(),
                &mut length,
            )
        };
        match status {
            -1 => Err(Failure::Peer),
            -3 => Err(Failure::Certificate),
            100..=599 if length <= response.len() => {
                response.truncate(length);
                Ok((status as u16, response))
            }
            _ if self.certificate.is_some() => Err(Failure::Certificate),
            _ => Err(Failure::Unavailable),
        }
    }
}

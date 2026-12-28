//! Downloads through WinHTTP, which knows the system's proxy and certificates

use std::ffi::c_void;
use std::io;
use std::mem::size_of;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};

use crate::wide;

/// Nothing we ask for comes close to this
const LIMIT: usize = 64 * 1024 * 1024;

struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> io::Result<Self> {
        if handle.is_null() {
            Err(last_error())
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: valid, and closed only here
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn last_error() -> io::Error {
    let code = io::Error::last_os_error()
        .raw_os_error()
        .unwrap_or_default();
    // Windows has no text for WinHTTP's own errors
    io::Error::other(match code {
        12002 => "máy chủ trả lời quá chậm".to_owned(),
        12007 | 12029 | 12030 => "không kết nối được mạng".to_owned(),
        12175 => "kết nối không an toàn".to_owned(),
        _ => format!("lỗi mạng {code}"),
    })
}

/// `progress` gets the percentage, when the server says how much there is
pub fn get(url: &str, progress: impl Fn(u32)) -> io::Result<Vec<u8>> {
    let (secure, host, port, path) =
        split(url).ok_or_else(|| io::Error::other("địa chỉ không hợp lệ"))?;
    let agent = wide(concat!("GoRush/", env!("CARGO_PKG_VERSION")));
    // SAFETY: every string outlives the call it is passed to, and each handle those made from it
    unsafe {
        let session = Handle::new(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000);
        let connection = Handle::new(WinHttpConnect(session.0, wide(host).as_ptr(), port, 0))?;
        // Redirects are followed, but never from https to http
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            wide("GET").as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            if secure { WINHTTP_FLAG_SECURE } else { 0 },
        ))?;
        if WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, null_mut()) == 0
        {
            return Err(last_error());
        }
        match number(&request, WINHTTP_QUERY_STATUS_CODE) {
            Some(200) => {}
            Some(403 | 429) => return Err(io::Error::other("máy chủ đang bận, hãy thử lại sau")),
            status => {
                let status = status.unwrap_or_default();
                return Err(io::Error::other(format!("máy chủ trả lời {status}")));
            }
        }
        let total = number(&request, WINHTTP_QUERY_CONTENT_LENGTH);
        read(&request, total, progress)
    }
}

fn read(request: &Handle, total: Option<u32>, progress: impl Fn(u32)) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let mut len = 0;
        // SAFETY: the length passed is the buffer's
        let read = unsafe {
            WinHttpReadData(
                request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut len,
            )
        };
        if read == 0 {
            return Err(last_error());
        }
        if len == 0 {
            break;
        }
        data.extend_from_slice(&buffer[..len as usize]);
        if data.len() > LIMIT {
            return Err(io::Error::other("tệp lớn bất thường"));
        }
        if let Some(total) = total.filter(|&total| total > 0) {
            progress((data.len() as u64 * 100 / total as u64).min(100) as u32);
        }
    }
    if total.is_some_and(|total| total as usize != data.len()) {
        return Err(io::Error::other("tải chưa hết, hãy thử lại"));
    }
    Ok(data)
}

fn number(request: &Handle, header: u32) -> Option<u32> {
    let mut value = 0u32;
    let mut len = size_of::<u32>() as u32;
    // SAFETY: with this flag Windows writes a u32
    let found = unsafe {
        WinHttpQueryHeaders(
            request.0,
            header | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut value).cast(),
            &mut len,
            null_mut(),
        )
    };
    (found != 0).then_some(value)
}

/// Whether it is https, the host, the port and the path
fn split(url: &str) -> Option<(bool, &str, u16, &str)> {
    let (secure, rest) = match url.strip_prefix("https://") {
        Some(rest) => (true, rest),
        // Only for tests, against a server on this computer
        None => (
            false,
            url.strip_prefix("http://localhost:").map(|_| &url[7..])?,
        ),
    };
    let (host, path) = rest.split_at(rest.find('/')?);
    let default = if secure { 443 } else { 80 };
    let (host, port) = match host.split_once(':') {
        Some((host, port)) => (host, port.parse().ok()?),
        None => (host, default),
    };
    (!host.is_empty()).then_some((secure, host, port, path))
}

pub fn sha256(data: &[u8]) -> io::Result<[u8; 32]> {
    let mut hash = [0; 32];
    // SAFETY: the lengths passed are those of the buffers
    let status = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            null(),
            0,
            data.as_ptr(),
            data.len() as u32,
            hash.as_mut_ptr(),
            hash.len() as u32,
        )
    };
    if status == 0 {
        Ok(hash)
    } else {
        Err(io::Error::other(format!("lỗi mã băm {status:#x}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(
            split("https://api.github.com/repos?a=1"),
            Some((true, "api.github.com", 443, "/repos?a=1"))
        );
        assert_eq!(
            split("http://localhost:8123/a"),
            Some((false, "localhost", 8123, "/a"))
        );
        for wrong in [
            "http://github.com/a",
            "https:///a",
            "https://a",
            "ftp://a/b",
        ] {
            assert_eq!(split(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn hash_of_a_known_text() {
        let hash = sha256(b"abc").unwrap();
        assert_eq!(hash[..4], [0xba, 0x78, 0x16, 0xbf]);
        assert_eq!(hash[28..], [0xf2, 0x00, 0x15, 0xad]);
    }
}

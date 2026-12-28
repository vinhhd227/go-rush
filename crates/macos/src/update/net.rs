//! Downloads through the system, which knows its proxy and certificates

use std::io;
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::Duration;

use block2::RcBlock;
use objc2_foundation::*;

/// Far more than any release
const LIMIT: usize = 64 * 1024 * 1024;

/// `progress` gets the percentage, when the server says how much there is
pub fn get(url: &str, progress: impl Fn(u32)) -> io::Result<Vec<u8>> {
    let url = NSURL::URLWithString(&NSString::from_str(url))
        .ok_or_else(|| io::Error::other("địa chỉ không hợp lệ"))?;
    let configuration = NSURLSessionConfiguration::ephemeralSessionConfiguration();
    configuration.setTimeoutIntervalForRequest(30.0);
    let session = NSURLSession::sessionWithConfiguration(&configuration);
    let (sender, receiver) = channel();
    let done = RcBlock::new(
        move |data: *mut NSData, response: *mut NSURLResponse, error: *mut NSError| {
            // SAFETY: each is null or valid during this call
            let answer = unsafe { answer(data.as_ref(), response.as_ref(), error.as_ref()) };
            let _ = sender.send(answer);
        },
    );
    // SAFETY: the block takes what it is given, on any thread
    let task = unsafe {
        session.dataTaskWithRequest_completionHandler(&NSURLRequest::requestWithURL(&url), &done)
    };
    task.resume();
    session.finishTasksAndInvalidate();
    loop {
        match receiver.recv_timeout(Duration::from_millis(100)) {
            Ok(answer) => return answer,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err(io::Error::other("không có câu trả lời"))
            }
        }
        let (received, total) = (
            task.countOfBytesReceived(),
            task.countOfBytesExpectedToReceive(),
        );
        if received > LIMIT as i64 {
            task.cancel();
            return Err(io::Error::other("tệp lớn bất thường"));
        }
        if total > 0 {
            progress((received * 100 / total).clamp(0, 100) as u32);
        }
    }
}

fn answer(
    data: Option<&NSData>,
    response: Option<&NSURLResponse>,
    error: Option<&NSError>,
) -> io::Result<Vec<u8>> {
    if let Some(error) = error {
        return Err(io::Error::other(match error.code() {
            -1001 => "máy chủ trả lời quá chậm".to_owned(),
            -1009 | -1006..=-1003 => "không kết nối được mạng".to_owned(),
            -1022 | -1206..=-1200 => "kết nối không an toàn".to_owned(),
            code => format!("lỗi mạng {code}"),
        }));
    }
    let status = response
        .and_then(|response| response.downcast_ref::<NSHTTPURLResponse>())
        .map_or(0, |response| response.statusCode());
    match status {
        200 => Ok(data.map(NSData::to_vec).unwrap_or_default()),
        403 | 429 => Err(io::Error::other("máy chủ đang bận, hãy thử lại sau")),
        _ => Err(io::Error::other(format!("máy chủ trả lời {status}"))),
    }
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    unsafe extern "C" {
        fn CC_SHA256(data: *const u8, len: u32, hash: *mut u8) -> *mut u8;
    }
    let mut hash = [0; 32];
    // SAFETY: the length is that of the data, which `LIMIT` keeps far below 4 GB, and the hash has
    // 32 bytes
    unsafe { CC_SHA256(data.as_ptr(), data.len() as u32, hash.as_mut_ptr()) };
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes() {
        let hex: String = sha256(b"abc").iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}

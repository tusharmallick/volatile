//! HTTPS-only WinHTTP client with strict TLS enforcement, explicit timeouts,
//! bounded response size, and RAII handle cleanup.

use std::ffi::c_void;

use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
};
use windows::core::HSTRING;

const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024; // 2 MiB hard cap

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpError {
    NonHttpsRejected,
    InvalidUrl,
    RequestFailed(String),
    ResponseTooLarge,
}

struct WinHttpHandle(*mut c_void);

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

/// Performs a bounded HTTPS-only GET request. Plain `http://` and all other
/// schemes are strictly rejected.
pub fn https_get(url: &str, timeout_ms: i32) -> Result<Vec<u8>, HttpError> {
    let trimmed = url.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("HTTPS://"))
        .ok_or(HttpError::NonHttpsRejected)?;
    let (authority, path) = match rest.find('/') {
        Some(pos) => (&rest[..pos], &rest[pos..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || authority.contains(char::is_whitespace) {
        return Err(HttpError::InvalidUrl);
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().map_err(|_| HttpError::InvalidUrl)?),
        None => (authority, 443u16),
    };

    unsafe {
        let ua = HSTRING::from("VOLATILE/0.1");
        let raw_session = WinHttpOpen(&ua, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, None, None, 0);
        if raw_session.is_null() {
            return Err(HttpError::RequestFailed("WinHttpOpen failed".to_string()));
        }
        let session = WinHttpHandle(raw_session);
        let t = timeout_ms.clamp(1000, 30_000);
        let _ = WinHttpSetTimeouts(session.0, t, t, t, t);

        let host_w = HSTRING::from(host);
        let raw_conn = WinHttpConnect(session.0, &host_w, port, 0);
        if raw_conn.is_null() {
            return Err(HttpError::RequestFailed(
                "WinHttpConnect failed".to_string(),
            ));
        }
        let conn = WinHttpHandle(raw_conn);

        let verb_w = HSTRING::from("GET");
        let path_w = HSTRING::from(path);
        let raw_req = WinHttpOpenRequest(
            conn.0,
            &verb_w,
            &path_w,
            None,
            None,
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if raw_req.is_null() {
            return Err(HttpError::RequestFailed(
                "WinHttpOpenRequest failed".to_string(),
            ));
        }
        let req = WinHttpHandle(raw_req);

        WinHttpSendRequest(req.0, None, None, 0, 0, 0)
            .map_err(|e| HttpError::RequestFailed(format!("WinHttpSendRequest: {e}")))?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut())
            .map_err(|e| HttpError::RequestFailed(format!("WinHttpReceiveResponse: {e}")))?;

        let mut body = Vec::new();
        loop {
            let mut avail = 0u32;
            WinHttpQueryDataAvailable(req.0, &mut avail)
                .map_err(|e| HttpError::RequestFailed(format!("WinHttpQueryDataAvailable: {e}")))?;
            if avail == 0 {
                break;
            }
            if body.len().saturating_add(avail as usize) > MAX_RESPONSE_BYTES {
                return Err(HttpError::ResponseTooLarge);
            }
            let mut chunk = vec![0u8; avail as usize];
            let mut read = 0u32;
            WinHttpReadData(req.0, chunk.as_mut_ptr().cast(), avail, &mut read)
                .map_err(|e| HttpError::RequestFailed(format!("WinHttpReadData: {e}")))?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read as usize]);
        }
        Ok(body)
    }
}

//! Minimal HTTP(S) GET using WinHTTP (system TLS and proxy settings, no extra crates).

use windows::Win32::Networking::WinHttp::*;
use windows::core::{PCWSTR, w};

/// Returns (status code, body) or None on network failure.
pub fn get(url: &str) -> Option<(u32, String)> {
    let mut body = Vec::new();
    let status = fetch(url, &mut |chunk, _| {
        body.extend_from_slice(chunk);
        body.len() <= 4 * 1024 * 1024
    })?;
    Some((status, String::from_utf8_lossy(&body).into_owned()))
}

/// Save `url` (redirects followed) to the file `to`, telling `progress` (bytes so far, total or
/// 0) as it goes. True when the whole file arrived with status 200.
pub fn download(url: &str, to: &std::path::Path, progress: &mut dyn FnMut(u64, u64)) -> bool {
    use std::io::Write;
    let Ok(mut f) = std::fs::File::create(to) else { return false };
    let mut got = 0u64;
    let mut ok = true;
    let status = fetch(url, &mut |chunk, total| {
        ok = f.write_all(chunk).is_ok();
        got += chunk.len() as u64;
        progress(got, total);
        ok
    });
    ok && status == Some(200) && got > 0 && f.flush().is_ok()
}

/// GET `url`, handing the body to `sink` piece by piece (with the full length, 0 if unknown);
/// `sink` returns false to stop. The status code, or None on network failure.
fn fetch(url: &str, sink: &mut dyn FnMut(&[u8], u64) -> bool) -> Option<u32> {
    unsafe {
        let session = WinHttpOpen(w!("walmig"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0);
        if session.is_null() {
            return None;
        }
        let _ = WinHttpSetTimeouts(session, 5000, 5000, 10000, 15000);
        let out = request(session, url, sink);
        let _ = WinHttpCloseHandle(session);
        out
    }
}

unsafe fn request(session: *mut core::ffi::c_void, url: &str, sink: &mut dyn FnMut(&[u8], u64) -> bool) -> Option<u32> {
    unsafe {
        let wurl: Vec<u16> = url.encode_utf16().collect();
        let mut host = vec![0u16; 256];
        let mut path = vec![0u16; 4096];
        let mut extra = vec![0u16; 4096];
        let mut uc = URL_COMPONENTS {
            dwStructSize: size_of::<URL_COMPONENTS>() as u32,
            lpszHostName: windows::core::PWSTR(host.as_mut_ptr()),
            dwHostNameLength: host.len() as u32,
            lpszUrlPath: windows::core::PWSTR(path.as_mut_ptr()),
            dwUrlPathLength: path.len() as u32,
            lpszExtraInfo: windows::core::PWSTR(extra.as_mut_ptr()),
            dwExtraInfoLength: extra.len() as u32,
            ..Default::default()
        };
        WinHttpCrackUrl(&wurl, 0, &mut uc).ok()?;
        let secure = uc.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS;
        let mut object: Vec<u16> = path[..uc.dwUrlPathLength as usize].to_vec();
        object.extend_from_slice(&extra[..uc.dwExtraInfoLength as usize]);
        object.push(0);

        let conn = WinHttpConnect(session, PCWSTR(host.as_ptr()), uc.nPort, 0);
        if conn.is_null() {
            return None;
        }
        let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let req = WinHttpOpenRequest(conn, w!("GET"), PCWSTR(object.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags);
        let result = (|| {
            if req.is_null() {
                return None;
            }
            WinHttpSendRequest(req, None, None, 0, 0, 0).ok()?;
            WinHttpReceiveResponse(req, std::ptr::null_mut()).ok()?;
            let mut status = 0u32;
            let mut size = 4u32;
            let mut index = 0u32;
            WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some(&mut status as *mut u32 as *mut _),
                &mut size,
                &mut index,
            )
            .ok()?;
            // the full length, when the server says (0 if not)
            let mut total = 0u64;
            let mut len = [0u16; 32];
            let (mut size, mut index) = (std::mem::size_of_val(&len) as u32, 0u32);
            if WinHttpQueryHeaders(req, WINHTTP_QUERY_CONTENT_LENGTH, PCWSTR::null(), Some(len.as_mut_ptr() as *mut _), &mut size, &mut index).is_ok() {
                total = String::from_utf16_lossy(&len[..size as usize / 2]).trim().parse().unwrap_or(0);
            }
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let mut read = 0u32;
                WinHttpReadData(req, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut read).ok()?;
                if read == 0 || !sink(&buf[..read as usize], total) {
                    break;
                }
            }
            Some(status)
        })();
        if !req.is_null() {
            let _ = WinHttpCloseHandle(req);
        }
        let _ = WinHttpCloseHandle(conn);
        result
    }
}

#[cfg(test)]
mod tests {
    /// Cần mạng: cargo test --release -- --ignored downloads_the_installer
    #[test]
    #[ignore]
    fn downloads_the_installer() {
        let to = std::env::temp_dir().join("walmig-net-test.exe");
        let mut last = (0, 0);
        let ok = super::download("https://github.com/nameisminh/walmig/releases/latest/download/walmig-Setup.exe", &to, &mut |g, t| last = (g, t));
        let bytes = std::fs::read(&to).unwrap();
        let _ = std::fs::remove_file(&to);
        assert!(ok, "{last:?}");
        assert_eq!(&bytes[..2], b"MZ");
    }
}

//! Tự cập nhật qua GitHub Releases (giống mig).
//!
//! Lúc mở app (sau 20 giây) và mỗi 12 giờ, hỏi GitHub bản phát hành mới nhất của walmig. Nếu mới
//! hơn bản đang chạy thì nhớ lại; `install` tải `walmig-Setup.exe` về thư mục tạm và chạy im lặng:
//! bộ cài đóng walmig, chép bản mới vào rồi mở lại (setup.iss: dòng [Run] chỉ dành cho chế độ im lặng).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/nameisminh/walmig/releases/latest";
pub const RELEASES: &str = "https://github.com/nameisminh/walmig/releases/latest";
/// Tên file bộ cài trong mỗi bản phát hành.
const SETUP: &str = "walmig-Setup.exe";

/// Bản mới hơn: (phiên bản không có chữ "v", link tải bộ cài nếu có).
static NEWER: Mutex<Option<(String, Option<String>)>> = Mutex::new(None);
/// Đang tải / cài: bấm lần nữa không làm gì.
static BUSY: AtomicBool = AtomicBool::new(false);

#[derive(Debug, PartialEq)]
pub enum Check {
    /// Có bản mới (phiên bản).
    Newer(String),
    /// Đang dùng bản mới nhất.
    Latest,
    /// Không hỏi được GitHub (mất mạng, chưa có bản phát hành...).
    Failed,
}

/// Kiểm tra nền định kỳ.
pub fn spawn_auto_check() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(20));
        loop {
            check();
            std::thread::sleep(Duration::from_secs(12 * 3600));
        }
    });
}

/// Hỏi GitHub ngay (chặn luồng gọi, vài giây là cùng).
pub fn check() -> Check {
    let Some((200, body)) = crate::net::get(LATEST) else { return Check::Failed };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) else { return Check::Failed };
    let Some(tag) = json["tag_name"].as_str() else { return Check::Failed };
    let tag = tag.trim_start_matches(['v', 'V']).to_string();
    if !newer(&tag, env!("CARGO_PKG_VERSION")) {
        return Check::Latest;
    }
    let setup = json["assets"].as_array().and_then(|a| {
        a.iter()
            .find(|f| f["name"].as_str() == Some(SETUP))
            .and_then(|f| f["browser_download_url"].as_str())
            .map(str::to_string)
    });
    *NEWER.lock().unwrap() = Some((tag.clone(), setup));
    Check::Newer(tag)
}

/// Phiên bản mới hơn đã biết (nếu có).
pub fn available() -> Option<String> {
    NEWER.lock().unwrap().as_ref().map(|(v, _)| v.clone())
}

/// Tải bộ cài của bản mới và chạy im lặng. Trả về true khi bộ cài đã chạy: walmig nên thoát ngay
/// để bộ cài thay file. Không có bộ cài hoặc tải lỗi thì mở trang phát hành cho người dùng tự tải.
pub fn install() -> bool {
    let Some((v, url)) = NEWER.lock().unwrap().clone() else { return false };
    let Some(url) = url else {
        open_url(RELEASES);
        return false;
    };
    if BUSY.swap(true, Ordering::SeqCst) {
        return false;
    }
    let path = std::env::temp_dir().join(format!("walmig-Setup-{v}.exe"));
    let ok = crate::net::download(&url, &path, &mut |_, _| {}) && run_setup(&path);
    if !ok {
        let _ = std::fs::remove_file(&path);
        BUSY.store(false, Ordering::SeqCst);
        open_url(RELEASES);
    }
    ok
}

fn run_setup(path: &std::path::Path) -> bool {
    std::process::Command::new(path)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS", "/FORCECLOSEAPPLICATIONS"])
        .spawn()
        .is_ok()
}

pub fn open_url(url: &str) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = std::process::Command::new("explorer").arg(url).creation_flags(CREATE_NO_WINDOW).spawn();
}

/// Phiên bản `a` có mới hơn `b` không ("0.2.1" > "0.2.0").
fn newer(a: &str, b: &str) -> bool {
    let parse = |s: &str| -> Vec<u32> { s.split(['.', '-']).map(|p| p.parse().unwrap_or(0)).collect() };
    let (a, b) = (parse(a), parse(b));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(newer("0.1.1", "0.1.0"));
        assert!(newer("1.0.0", "0.99.9"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.0.9", "0.1.0"));
    }
}

//! "Chạy khi mở máy": một dòng trong HKCU\...\Run trỏ tới file exe đang chạy (không cần quyền admin).

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("walmig");
/// Tên cũ khi còn là bản thử nghiệm: xoá đi để không chạy hai app cùng lúc.
const OLD_NAME: PCWSTR = w!("vibewall");

fn open(access: REG_SAM_FLAGS) -> Option<HKEY> {
    let mut key = HKEY::default();
    (unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN, None, access, &mut key) } == ERROR_SUCCESS).then_some(key)
}

/// Xoá dòng khởi động của bản thử nghiệm cũ (vibewall), nếu còn.
pub fn remove_old() {
    if let Some(key) = open(KEY_SET_VALUE) {
        unsafe {
            let _ = RegDeleteValueW(key, OLD_NAME);
            let _ = RegCloseKey(key);
        }
    }
}

pub fn is_enabled() -> bool {
    let Some(key) = open(KEY_QUERY_VALUE) else { return false };
    let found = unsafe { RegQueryValueExW(key, NAME, None, None, None, None) } == ERROR_SUCCESS;
    unsafe {
        let _ = RegCloseKey(key);
    }
    found
}

/// Bật / tắt. Khi bật luôn ghi lại đường dẫn exe hiện tại (phòng khi file đã bị chuyển chỗ).
pub fn set(on: bool) -> bool {
    let Some(key) = open(KEY_SET_VALUE) else { return false };
    let ok = if on {
        let Ok(exe) = std::env::current_exe() else { return false };
        let cmd = format!("\"{}\"", exe.display());
        let bytes: Vec<u8> = cmd.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        unsafe { RegSetValueExW(key, NAME, None, REG_SZ, Some(&bytes)) == ERROR_SUCCESS }
    } else {
        let r = unsafe { RegDeleteValueW(key, NAME) };
        r == ERROR_SUCCESS || r == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND
    };
    unsafe {
        let _ = RegCloseKey(key);
    }
    ok
}

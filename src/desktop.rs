//! Gắn cửa sổ vào lớp hình nền (bên dưới icon desktop) và các tiện ích Win32 khác.

use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Kích thước toàn bộ màn hình ảo (gộp mọi màn hình).
pub fn virtual_screen() -> (i32, i32, i32, i32) {
    unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}

/// Đặt cửa sổ `hwnd` vào phía sau icon desktop. Trả về false nếu không tìm được lớp hình nền.
pub fn attach_to_desktop(hwnd: HWND) -> bool {
    unsafe {
        let Ok(progman) = FindWindowW(w!("Progman"), PCWSTR::null()) else {
            return false;
        };

        // Bảo Explorer tạo lớp WorkerW nằm giữa hình nền và icon.
        SendMessageTimeoutW(progman, 0x052C, WPARAM(0xD), LPARAM(0x1), SMTO_NORMAL, 1000, None);

        // Biến cửa sổ thành cửa sổ con, không viền, không lấy focus.
        apply_wallpaper_style(hwnd);

        let (_, _, cw, ch) = virtual_screen();

        // Kiểu cũ (Windows 10 và Windows 11 trước 24H2): WorkerW cấp cao nằm sau cửa sổ chứa icon.
        if let Some(workerw) = find_legacy_workerw() {
            let _ = SetParent(hwnd, Some(workerw));
            let _ = SetWindowPos(hwnd, None, 0, 0, cw, ch, SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED);
            eprintln!("[desktop] kiểu cũ: progman={progman:?} workerw={workerw:?}");
            return true;
        }

        // Kiểu mới (Windows 11 24H2 trở lên): icon và WorkerW đều là con của Progman.
        let defview = FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), PCWSTR::null()).ok();
        let workerw = FindWindowExW(Some(progman), None, w!("WorkerW"), PCWSTR::null()).ok();
        let _ = SetParent(hwnd, Some(progman));
        // Đặt ngay dưới lớp icon...
        let _ = SetWindowPos(hwnd, defview, 0, 0, cw, ch, SWP_NOACTIVATE | SWP_FRAMECHANGED);
        // ...và đẩy WorkerW (lớp hình nền gốc) xuống dưới cửa sổ của mình.
        if let Some(workerw) = workerw {
            let _ = SetWindowPos(workerw, Some(hwnd), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
        }
        eprintln!("[desktop] kiểu mới: progman={progman:?} defview={defview:?} workerw={workerw:?}");
        true
    }
}

unsafe fn find_legacy_workerw() -> Option<HWND> {
    unsafe extern "system" fn enum_cb(top: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            if FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok() && class_is(top, "WorkerW") {
                if let Ok(next) = FindWindowExW(None, Some(top), w!("WorkerW"), PCWSTR::null()) {
                    *(lparam.0 as *mut HWND) = next;
                    return BOOL(0);
                }
            }
            BOOL(1)
        }
    }
    let mut found = HWND::default();
    let _ = EnumWindows(Some(enum_cb), LPARAM(&mut found as *mut HWND as isize));
    (!found.is_invalid()).then_some(found)
}

fn class_is(hwnd: HWND, name: &str) -> bool {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n]) == name
}

/// Có app nào đang chiếm toàn màn hình (game, video toàn màn hình...) không?
pub fn fullscreen_app_running() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() {
            return false;
        }
        for shell in ["Progman", "WorkerW", "Shell_TrayWnd", "Windows.UI.Core.CoreWindow"] {
            if class_is(fg, shell) {
                return false;
            }
        }
        let mut r = RECT::default();
        if GetWindowRect(fg, &mut r).is_err() {
            return false;
        }
        let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(mon, &mut mi).as_bool() {
            return false;
        }
        let m = mi.rcMonitor;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

/// Vẽ lại hình nền gốc của Windows (gọi khi thoát để không để lại khung hình cuối).
pub fn restore_wallpaper() {
    unsafe {
        let mut buf = [0u16; 520];
        let flags = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
        if SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, Some(buf.as_mut_ptr().cast()), flags).is_ok() {
            let _ = SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(buf.as_mut_ptr().cast()), flags);
        }
    }
}

/// Vị trí màn hình chính bên trong màn hình ảo: (x, y, rộng, cao).
pub fn primary_in_virtual() -> [f32; 4] {
    let (vx, vy, _, _) = virtual_screen();
    unsafe {
        [(-vx) as f32, (-vy) as f32, GetSystemMetrics(SM_CXSCREEN) as f32, GetSystemMetrics(SM_CYSCREEN) as f32]
    }
}

/// Kiểu cửa sổ của lớp hình nền: cửa sổ con, không viền, không bao giờ lấy focus.
/// Nhờ vậy app khác (Dynamic Island, Mèo Gõ Phím, MingKey...) không bao giờ thấy nó là
/// "cửa sổ đang dùng phủ kín màn hình" mà tự ẩn / tự tắt.
fn apply_wallpaper_style(hwnd: HWND) {
    unsafe {
        SetWindowLongPtrW(hwnd, GWL_STYLE, (WS_CHILD | WS_VISIBLE).0 as isize);
        SetWindowLongPtrW(
            hwnd,
            GWL_EXSTYLE,
            (WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT).0 as isize,
        );
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
    }
}

/// Gọi định kỳ: nếu thư viện cửa sổ lỡ đặt lại kiểu (có viền, lấy được focus) thì sửa lại.
pub fn keep_wallpaper_style(hwnd: HWND) {
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
    let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    if style & WS_CHILD.0 == 0 || style & WS_CAPTION.0 != 0 || ex & WS_EX_NOACTIVATE.0 == 0 {
        apply_wallpaper_style(hwnd);
        unsafe {
            let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
    }
}

/// Hiện cửa sổ mà không lấy focus và không để thư viện cửa sổ đổi kiểu.
pub fn show_no_activate(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}

/// Trả lại cho Windows phần bộ nhớ chỉ dùng lúc khởi động (driver đồ hoạ biên dịch shader, tạo GPU...).
/// Phần còn dùng mỗi khung hình sẽ tự nạp lại (chỉ vài MB), Task Manager từ ~110 MB còn ~6 MB.
pub fn trim_memory() {
    use windows::Win32::System::ProcessStatus::K32EmptyWorkingSet;
    use windows::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let _ = K32EmptyWorkingSet(GetCurrentProcess());
    }
}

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

/// Trạng thái chuột so với hình nền.
pub struct Mouse {
    /// Vị trí tính bằng pixel trong màn hình ảo (cùng hệ toạ độ với cửa sổ hình nền).
    pub x: f32,
    pub y: f32,
    /// Chuột đang nằm trên desktop (không bị cửa sổ khác che).
    pub on_desktop: bool,
    /// Chuột nằm thẳng trên desktop (không qua widget nổi nào): chỉ khi đó click mới tạo nhịp sáng.
    pub on_desktop_direct: bool,
    /// Nút trái đang được giữ.
    pub left_down: bool,
}

pub fn mouse() -> Mouse {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    unsafe {
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let under = WindowFromPoint(pt);
        let direct = is_desktop(under);
        // Chuột nằm trên widget nổi (mèo gõ phím, Dynamic Island, popup bộ gõ...) mà phía sau là desktop:
        // vẫn tính là trên desktop để vệt sáng không tắt khi lướt qua.
        let on_desktop = direct || desktop_behind_overlay(under, pt);
        let (vx, vy, _, _) = virtual_screen();
        Mouse {
            x: (pt.x - vx) as f32,
            y: (pt.y - vy) as f32,
            on_desktop,
            on_desktop_direct: direct,
            left_down: (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0,
        }
    }
}

fn is_desktop(h: HWND) -> bool {
    !h.is_invalid() && ["SysListView32", "SHELLDLL_DefView", "Progman", "WorkerW"].iter().any(|c| class_is(h, c))
}

/// Cửa sổ nổi kiểu widget: luôn nằm trên cùng và là cửa sổ phụ / không lấy focus / trong suốt.
/// Thanh tác vụ cũng nằm trên cùng nhưng không tính (phía sau nó không thấy hình nền).
fn is_overlay(h: HWND) -> bool {
    if class_is(h, "Shell_TrayWnd") || class_is(h, "Shell_SecondaryTrayWnd") {
        return false;
    }
    let ex = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32;
    ex & WS_EX_TOPMOST.0 != 0 && ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_LAYERED.0) != 0
}

fn is_cloaked(h: HWND) -> bool {
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    let mut v = 0u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut v as *mut u32 as *mut _, 4) }.is_ok() && v != 0
}

/// Nhìn xuyên qua các widget nổi tại điểm `pt`: cửa sổ thật đầu tiên phía sau có phải desktop không?
fn desktop_behind_overlay(under: HWND, pt: windows::Win32::Foundation::POINT) -> bool {
    if under.is_invalid() {
        return false;
    }
    unsafe {
        let root = GetAncestor(under, GA_ROOT);
        if !is_overlay(root) {
            return false;
        }
        let mut cur = GetWindow(root, GW_HWNDNEXT);
        for _ in 0..1024 {
            let Ok(h) = cur else { return false };
            let mut r = RECT::default();
            let hit = IsWindowVisible(h).as_bool()
                && GetWindowRect(h, &mut r).is_ok()
                && pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom
                && !is_cloaked(h);
            if hit && !is_overlay(h) {
                return is_desktop(h);
            }
            cur = GetWindow(h, GW_HWNDNEXT);
        }
        false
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

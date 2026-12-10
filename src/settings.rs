//! Tuỳ chọn của người dùng, lưu ở %APPDATA%\walmig\settings.txt (dạng khoá=giá trị).

use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    /// Tự dừng khi chơi game / app toàn màn hình.
    pub game_pause: bool,
    /// Có bản mới trên GitHub thì tự tải và cài (khi không chơi game / toàn màn hình).
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { game_pause: true, auto_update: true }
    }
}

impl Settings {
    fn path() -> Option<PathBuf> {
        Some(crate::background::data_dir()?.join("settings.txt"))
    }

    pub fn load() -> Self {
        let mut s = Self::default();
        // Lần đầu chạy walmig: nhận lại tuỳ chọn của bản thử nghiệm cũ (vibewall) nếu có.
        if let (Some(new), Some(old)) = (Self::path(), std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("vibewall").join("settings.txt"))) {
            if !new.exists() && old.exists() {
                if let Some(dir) = new.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::copy(&old, &new);
            }
        }
        let Some(text) = Self::path().and_then(|p| std::fs::read_to_string(p).ok()) else { return s };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let on = v.trim() == "1" || v.trim().eq_ignore_ascii_case("true");
            match k.trim() {
                "game_pause" => s.game_pause = on,
                "auto_update" => s.auto_update = on,
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) {
        let Some(p) = Self::path() else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let b = |v: bool| v as u8;
        let _ = std::fs::write(p, format!("game_pause={}\nauto_update={}\n", b(self.game_pause), b(self.auto_update)));
    }
}

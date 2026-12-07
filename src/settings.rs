//! Tuỳ chọn của người dùng, lưu ở %APPDATA%\walmig\settings.txt (dạng khoá=giá trị).

use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    /// Kiểu vệt chuột: 0 = tắt, 1 = đơn giản (một tông xanh), 2 = ánh kim (nhiều màu).
    pub style: u8,
    /// Độ dài vệt: 0 = ngắn, 1 = vừa, 2 = dài.
    pub length: u8,
    /// Cỡ vệt: 0 = nhỏ, 1 = vừa, 2 = to.
    pub size: u8,
    /// Hiện chữ ASCII trên vệt chuột.
    pub ascii: bool,
    /// Nhịp sáng khi bấm chuột trên desktop.
    pub click: bool,
    /// Ảnh nền lệch nhẹ theo chuột (cảm giác chiều sâu).
    pub parallax: bool,
    /// Tự dừng khi chơi game / app toàn màn hình.
    pub game_pause: bool,
    /// Gõ phím làm chữ loé lên và vệt sáng rực hơn.
    pub keys: bool,
    /// Có bản mới trên GitHub thì tự tải và cài (khi không chơi game / toàn màn hình).
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { style: 1, length: 1, size: 1, ascii: true, click: true, parallax: true, game_pause: true, keys: true, auto_update: true }
    }
}

pub const STYLE_NAMES: [&str; 3] = ["Tắt", "Đơn giản (một tông xanh)", "Ánh kim (nhiều màu)"];
pub const LENGTH_NAMES: [&str; 3] = ["Ngắn", "Vừa", "Dài"];
pub const SIZE_NAMES: [&str; 3] = ["Nhỏ", "Vừa", "To"];

impl Settings {
    /// Thời gian vệt chuột tồn tại (giây).
    pub fn trail_life(&self) -> f32 {
        [0.7, 1.3, 2.4][self.length.min(2) as usize]
    }
    /// Hệ số cỡ vệt.
    pub fn trail_size(&self) -> f32 {
        [0.7, 1.0, 1.4][self.size.min(2) as usize]
    }
    /// Gói gọn cho shader: (kiểu, thời gian vệt, cỡ, cờ bit: 1 click, 2 lệch nền, 4 chữ ASCII).
    pub fn uniform(&self) -> [f32; 4] {
        let flags = (self.click as u32) | (self.parallax as u32) << 1 | (self.ascii as u32) << 2;
        [self.style as f32, self.trail_life(), self.trail_size(), flags as f32]
    }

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
            let (k, v) = (k.trim(), v.trim());
            let num = v.parse::<u8>().ok().map(|n| n.min(2));
            let on = v == "1" || v.eq_ignore_ascii_case("true");
            match k {
                "style" => s.style = num.unwrap_or(s.style),
                "length" => s.length = num.unwrap_or(s.length),
                "size" => s.size = num.unwrap_or(s.size),
                "ascii" => s.ascii = on,
                "click" => s.click = on,
                "parallax" => s.parallax = on,
                "game_pause" => s.game_pause = on,
                "keys" => s.keys = on,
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
        let text = format!(
            "style={}\nlength={}\nsize={}\nascii={}\nclick={}\nparallax={}\ngame_pause={}\nkeys={}\nauto_update={}\n",
            self.style, self.length, self.size, b(self.ascii), b(self.click), b(self.parallax), b(self.game_pause), b(self.keys), b(self.auto_update)
        );
        let _ = std::fs::write(p, text);
    }
}

//! Ảnh nền: ảnh mặc định (vẽ bằng code, không chứa ảnh của ai) hoặc ảnh người dùng tự chọn.
//!
//! Ảnh tự chọn được cắt vừa khung, làm nhoè và chỉnh sang tông xanh đêm như video gốc, rồi lưu ở
//! %APPDATA%\walmig\bg.png để lần sau mở lên ngay (ảnh gốc không bị đụng tới).

use image::{imageops, Rgba, RgbaImage};
use std::path::{Path, PathBuf};

/// Kích thước ảnh nền mà shader dùng (khớp hằng IMG trong wall.wgsl).
pub const W: u32 = 1282;
pub const H: u32 = 718;

/// Thư mục dữ liệu của walmig: %APPDATA%\walmig.
pub fn data_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("walmig"))
}

fn custom_path() -> Option<PathBuf> {
    Some(data_dir()?.join("bg.png"))
}

/// Ảnh nền hiện tại: ảnh đã chọn nếu có, không thì ảnh mặc định.
pub fn load() -> RgbaImage {
    custom_path()
        .and_then(|p| image::open(p).ok())
        .map(|i| i.to_rgba8())
        .filter(|i| i.dimensions() == (W, H))
        .unwrap_or_else(default_photo)
}

/// Quay về ảnh mặc định.
pub fn reset() -> RgbaImage {
    if let Some(p) = custom_path() {
        let _ = std::fs::remove_file(p);
    }
    default_photo()
}

/// Dùng ảnh `path`: xử lý cho hợp hiệu ứng, lưu lại, trả về ảnh đã xử lý.
pub fn use_photo(path: &Path) -> Result<RgbaImage, String> {
    let src = image::open(path).map_err(|e| format!("Không đọc được ảnh: {e}"))?.to_rgba8();
    let out = process(&src);
    let dst = custom_path().ok_or("Không tìm thấy thư mục %APPDATA%")?;
    if let Some(dir) = dst.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    out.save(&dst).map_err(|e| format!("Không lưu được ảnh: {e}"))?;
    Ok(out)
}

/// Cắt vừa khung (giữa ảnh, hơi lệch lên trên vì mặt người thường ở nửa trên), làm nhoè, chỉnh tông xanh đêm.
pub fn process(src: &RgbaImage) -> RgbaImage {
    let (sw, sh) = src.dimensions();
    let want = W as f32 / H as f32;
    let (cw, ch) = if sw as f32 / sh as f32 > want {
        ((sh as f32 * want) as u32, sh)
    } else {
        (sw, (sw as f32 / want) as u32)
    };
    let x = (sw - cw) / 2;
    let y = ((sh - ch) as f32 * 0.35) as u32;
    let crop = imageops::crop_imm(src, x, y, cw.max(1), ch.max(1)).to_image();
    let small = imageops::resize(&crop, W, H, imageops::FilterType::Triangle);
    let blurred = imageops::fast_blur(&small, 9.0);

    // Tông xanh đêm: độ sáng -> dải màu tối / giữa / sáng, giữ lại chút màu gốc cho có hồn.
    let dark = [3.0, 6.0, 24.0];
    let mid = [30.0, 56.0, 98.0];
    let light = [110.0, 138.0, 175.0];
    let mut out = RgbaImage::new(W, H);
    for (x, y, p) in blurred.enumerate_pixels() {
        let [r, g, b, _] = p.0.map(|c| c as f32);
        let l = ((0.3 * r + 0.55 * g + 0.15 * b) / 255.0).clamp(0.0, 1.0);
        let l = l.powf(1.1);
        let mut c = [0.0f32; 3];
        for i in 0..3 {
            let base = if l < 0.5 { lerp(dark[i], mid[i], l / 0.5) } else { lerp(mid[i], light[i], (l - 0.5) / 0.5) };
            c[i] = lerp(base, [r, g, b][i], 0.12);
        }
        // Mép trái sáng mờ, mép phải và đáy tối hơn (như ảnh gốc).
        let (u, v) = (x as f32 / W as f32, y as f32 / H as f32);
        let k = 1.0 + 0.12 * (-(u - 0.15) * (u - 0.15) / 0.05).exp() - 0.25 * u.powi(3) - 0.2 * v.powi(3);
        out.put_pixel(x, y, Rgba([(c[0] * k) as u8, (c[1] * k) as u8, (c[2] * k) as u8, 255]));
    }
    out
}

/// Ảnh mặc định: đêm thành phố nhoè, các đốm đèn xanh và vàng mờ (vẽ bằng code).
pub fn default_photo() -> RgbaImage {
    let mut rng = 0x2545_F491u32;
    let mut rand = move || {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        (rng >> 8) as f32 / (1u32 << 24) as f32
    };
    // Đốm đèn: (x, y, bán kính, màu, độ đậm)
    let mut lights = Vec::new();
    for i in 0..22 {
        let warm = i % 5 == 0;
        let color = if warm { [170.0, 120.0, 70.0] } else if i % 3 == 0 { [50.0, 120.0, 140.0] } else { [70.0, 100.0, 170.0] };
        lights.push((rand() * W as f32, rand() * H as f32 * 0.85, 30.0 + rand() * 90.0, color, 0.12 + rand() * 0.22));
    }
    let mut img = RgbaImage::new(W, H);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let (u, v) = (x as f32 / W as f32, y as f32 / H as f32);
        // Nền: trên sáng hơn dưới, một vùng sáng mờ phía trái.
        let mut c = [lerp(18.0, 4.0, v), lerp(32.0, 8.0, v), lerp(66.0, 24.0, v)];
        let haze = 0.5 * (-((u - 0.28).powi(2) + (v - 0.35).powi(2)) / 0.06).exp();
        for (i, h) in [40.0, 60.0, 90.0].iter().enumerate() {
            c[i] += h * haze;
        }
        for &(lx, ly, r, col, a) in &lights {
            let d = ((x as f32 - lx).powi(2) + (y as f32 - ly).powi(2)).sqrt() / r;
            let disc = (1.0 - smooth(0.75, 1.0, d)) * a + (-d * d * 1.5).exp() * a * 0.5;
            for i in 0..3 {
                c[i] += (col[i] - c[i]) * disc.min(1.0) * 0.6;
            }
        }
        let vig = 1.0 - 0.45 * ((u - 0.5).powi(2) + (v - 0.5).powi(2));
        *p = Rgba([(c[0] * vig) as u8, (c[1] * vig) as u8, (c[2] * vig) as u8, 255]);
    }
    imageops::fast_blur(&img, 4.0)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Hộp thoại chọn file ảnh của Windows.
pub fn pick_file() -> Option<PathBuf> {
    use windows::core::{w, PWSTR};
    use windows::Win32::UI::Controls::Dialogs::*;
    let mut buf = vec![0u16; 1024];
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: w!("Ảnh (*.jpg;*.jpeg;*.png;*.webp;*.bmp)\0*.jpg;*.jpeg;*.png;*.webp;*.bmp\0Tất cả\0*.*\0\0"),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: w!("walmig: chọn ảnh nền"),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut ofn) }.as_bool() {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}

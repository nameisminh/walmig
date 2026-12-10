//! Ảnh nền: ảnh mặc định (nhúng sẵn trong app) hoặc ảnh người dùng tự chọn.
//!
//! Ảnh tự chọn được cắt vừa khung, làm nhoè và chỉnh sang tông xanh đêm như video gốc, rồi lưu ở
//! %APPDATA%\walmig\bg.jpg để lần sau mở lên ngay (ảnh gốc không bị đụng tới).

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
    Some(data_dir()?.join("bg.jpg"))
}

/// Bản cũ lưu PNG (~1 MB); bản mới lưu JPEG nhẹ hơn nhiều.
fn legacy_path() -> Option<PathBuf> {
    Some(data_dir()?.join("bg.png"))
}

fn open_sized(p: PathBuf) -> Option<RgbaImage> {
    image::open(p).ok().map(|i| i.to_rgba8()).filter(|i| i.dimensions() == (W, H))
}

/// Ghi ảnh nền ra JPEG (ảnh đã nhoè nên nén vẫn không thấy khác).
fn save(img: &RgbaImage, dst: &Path) -> Result<(), String> {
    let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
    let file = std::fs::File::create(dst).map_err(|e| e.to_string())?;
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(file), 90);
    rgb.write_with_encoder(enc).map_err(|e| e.to_string())
}

/// Ảnh nền hiện tại: ảnh đã chọn nếu có, không thì ảnh mặc định.
pub fn load() -> RgbaImage {
    if let Some(img) = custom_path().and_then(open_sized) {
        return img;
    }
    // Ảnh PNG từ bản cũ: chuyển sang JPEG cho nhẹ rồi xoá PNG.
    if let (Some(old), Some(new)) = (legacy_path(), custom_path()) {
        if let Some(img) = open_sized(old.clone()) {
            if save(&img, &new).is_ok() {
                let _ = std::fs::remove_file(old);
            }
            return img;
        }
    }
    default_photo()
}

/// Quay về ảnh mặc định.
pub fn reset() -> RgbaImage {
    for p in [custom_path(), legacy_path()].into_iter().flatten() {
        let _ = std::fs::remove_file(p);
    }
    default_photo()
}

/// Dùng ảnh `path`: xử lý cho hợp hiệu ứng, lưu lại, trả về ảnh đã xử lý.
/// Ảnh PNG đã xoá nền (trong suốt quanh người) được dựng lại theo khung hình video gốc.
pub fn use_photo(path: &Path) -> Result<RgbaImage, String> {
    let src = image::open(path).map_err(|e| format!("Không đọc được ảnh: {e}"))?.to_rgba8();
    let dst = custom_path().ok_or("Không tìm thấy thư mục %APPDATA%")?;
    if let Some(dir) = dst.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let out = process(&src);
    save(&out, &dst).map_err(|e| format!("Không lưu được ảnh: {e}"))?;
    if let Some(old) = legacy_path() {
        let _ = std::fs::remove_file(old);
    }
    Ok(out)
}

/// Đặt phần người (khung bao vùng không trong suốt) lên khung W×H trong suốt:
/// cao `height` × H, tâm ngang ở `cx` × W, đỉnh ở `top` × H. `local` = độ tăng tương phản cục bộ,
/// kéo giãn độ sáng cho ảnh chụp đêm đủ tương phản.
fn place(src: &RgbaImage, height: f32, cx: f32, top: f32, local: f32) -> RgbaImage {
    let (sw, sh) = src.dimensions();
    // Khung bao phần không trong suốt.
    let (mut x0, mut y0, mut x1, mut y1) = (sw, sh, 0, 0);
    for (x, y, p) in src.enumerate_pixels() {
        if p[3] > 24 {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
        }
    }
    if x1 <= x0 || y1 <= y0 {
        (x0, y0, x1, y1) = (0, 0, sw, sh);
    }
    let (cw, ch) = (x1 - x0, y1 - y0);
    let crop = imageops::crop_imm(src, x0, y0, cw, ch).to_image();
    let k = (H as f32 * height / ch as f32).min(W as f32 * 0.9 / cw as f32);
    let (nw, nh) = (((cw as f32 * k) as u32).max(1), ((ch as f32 * k) as u32).max(1));
    let mut small = imageops::resize(&crop, nw, nh, imageops::FilterType::Lanczos3);
    // Tăng tương phản cục bộ (như "unsharp mask" bán kính lớn) để mắt, kính, tóc nổi lên
    // thay vì cả khuôn mặt thành một mảng sáng đều.
    let soft = imageops::fast_blur(&small, nh as f32 / 45.0);
    for (p, b) in small.pixels_mut().zip(soft.pixels()) {
        for i in 0..3 {
            p[i] = (p[i] as f32 + local * (p[i] as f32 - b[i] as f32)).clamp(0.0, 255.0) as u8;
        }
    }
    let ox = (W as f32 * cx - nw as f32 / 2.0).max(0.0) as i64;
    let oy = (H as f32 * top) as i64;

    // Kéo giãn độ sáng theo phân vị 3% / 97% của phần người.
    let lum = |p: &Rgba<u8>| 0.3 * p[0] as f32 + 0.55 * p[1] as f32 + 0.15 * p[2] as f32;
    let mut ls: Vec<f32> = small.pixels().filter(|p| p[3] > 128).map(lum).collect();
    ls.sort_by(|a, b| a.total_cmp(b));
    let (lo, hi) = if ls.len() > 16 { (ls[ls.len() * 3 / 100], ls[ls.len() * 97 / 100]) } else { (0.0, 255.0) };
    let gain = 255.0 / (hi - lo).max(16.0);

    let mut out = RgbaImage::new(W, H);
    for (x, y, p) in small.enumerate_pixels() {
        let (tx, ty) = (ox + x as i64, oy + y as i64);
        if tx < 0 || ty < 0 || tx >= W as i64 || ty >= H as i64 {
            continue;
        }
        let c = [0, 1, 2].map(|i| ((p[i] as f32 - lo) * gain).clamp(0.0, 255.0) as u8);
        out.put_pixel(tx as u32, ty as u32, Rgba([c[0], c[1], c[2], p[3]]));
    }
    out
}

/// Ảnh đã xoá nền: đặt người to, lệch phải (mặt rơi đúng chỗ quầng sáng tự trôi của shader)
/// lên nền tối trơn có một dải sáng mờ bên trái, giống khung hình video gốc.
fn on_backdrop(src: &RgbaImage) -> RgbaImage {
    let person = place(src, 0.8, 0.57, 0.2, 0.6);
    let mut out = RgbaImage::new(W, H);
    for (x, y, p) in person.enumerate_pixels() {
        let (u, v) = (x as f32 / W as f32, y as f32 / H as f32);
        let back = 28.0 + 40.0 * (-(u - 0.22).powi(2) / 0.03).exp() * (1.0 - 0.5 * v) - 12.0 * v;
        let a = p[3] as f32 / 255.0;
        let c = [0, 1, 2].map(|i| (back * (1.0 - a) + p[i] as f32 * a) as u8);
        out.put_pixel(x, y, Rgba([c[0], c[1], c[2], 255]));
    }
    out
}

/// Cắt vừa khung (giữa ảnh, hơi lệch lên trên vì mặt người thường ở nửa trên), làm nhoè, chỉnh tông xanh đêm.
pub fn process(src: &RgbaImage) -> RgbaImage {
    // Ảnh PNG đã xoá nền: dựng lại kiểu khung hình video gốc, nhoè mạnh như video.
    if src.pixels().any(|p| p[3] < 250) {
        return tone(&imageops::fast_blur(&on_backdrop(src), 10.0));
    }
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
    let small = imageops::resize(&crop, W, H, imageops::FilterType::Lanczos3);
    // Nhoè nhẹ: đủ mềm cho hợp hiệu ứng mà vẫn nhận ra khuôn mặt.
    tone(&imageops::fast_blur(&small, 2.5))
}

fn tone(blurred: &RgbaImage) -> RgbaImage {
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
            c[i] = lerp(base, [r, g, b][i], 0.2);
        }
        // Mép trái sáng mờ, mép phải và đáy tối hơn (như ảnh gốc).
        let (u, v) = (x as f32 / W as f32, y as f32 / H as f32);
        let k = 1.0 + 0.12 * (-(u - 0.15) * (u - 0.15) / 0.05).exp() - 0.25 * u.powi(3) - 0.2 * v.powi(3);
        out.put_pixel(x, y, Rgba([(c[0] * k) as u8, (c[1] * k) as u8, (c[2] * k) as u8, 255]));
    }
    out
}

/// Ảnh mặc định: ảnh nhúng sẵn trong app (assets/default.jpg, đã xử lý đúng cỡ W×H).
pub fn default_photo() -> RgbaImage {
    let img = image::load_from_memory(include_bytes!("../assets/default.jpg"))
        .expect("assets/default.jpg hỏng")
        .to_rgba8();
    if img.dimensions() == (W, H) { img } else { imageops::resize(&img, W, H, imageops::FilterType::Triangle) }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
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

# walmig

Hình nền động cho Windows kiểu **ảnh nhiệt**: vệt sáng ánh kim chạy theo chuột, phủ các dải chữ ASCII `· : + * = 2`, loé lên khi gõ phím và nhún theo nhạc. Chạy trên card đồ hoạ (wgpu / DX12), theo đúng tần số quét của màn hình, tốn khoảng 1–2% CPU.

![walmig](docs/screenshot.png)

## Cài đặt

Tải **walmig-Setup.exe** ở [bản phát hành mới nhất](https://github.com/nameisminh/walmig/releases/latest) rồi chạy. Bộ cài:
- Cài cho tài khoản của bạn, không hỏi quyền admin.
- Cho chọn "Chạy walmig khi mở máy".

walmig tự kiểm tra bản mới lúc mở và mỗi 12 giờ. Có bản mới thì tự tải, cài im lặng rồi mở lại (tắt được bằng mục "Tự cập nhật" trong menu khay). Đang chơi game hay xem phim toàn màn hình thì nó đợi bạn thoát ra mới cài.

## Dùng

Bấm chuột phải vào icon walmig ở khay hệ thống:

| Mục | Làm gì |
|---|---|
| **Ảnh nền → Chọn ảnh…** | Dùng ảnh của bạn: walmig tự cắt vừa khung, làm nhoè và chỉnh sang tông xanh đêm. Ảnh gốc không bị đụng tới. |
| **Tương tác chuột** | Kiểu vệt (Tắt / Đơn giản / Ánh kim), độ dài, cỡ, chữ ASCII trên vệt, nhịp sáng khi bấm, ảnh nền lệch theo chuột |
| **Phản ứng khi gõ phím** | Mỗi phím bấm làm loé một tia sáng; gõ càng nhanh vệt sáng càng rực. Chỉ đếm số lần nhấn, không ghi lại phím nào, không dùng hook bàn phím. |
| **Tự dừng khi chơi game / toàn màn hình** | Ngừng vẽ khi có app toàn màn hình |
| **Chạy khi mở máy**, **Kiểm tra cập nhật**, **Tự cập nhật** | |

Chạy cùng các widget nổi như Dynamic Island ([mig](https://github.com/nameisminh/mig)), Mèo gõ phím, MingKey mà không làm chúng tưởng có app toàn màn hình.

Tuỳ chọn và ảnh nền đã chọn nằm ở `%APPDATA%\walmig`.

## Build

Cần Rust (bản stable) và Windows 10/11.

```powershell
cargo build --release
.\target\release\walmig.exe
```

Một vài lệnh để kiểm tra:

```powershell
walmig --snap out.png mouse            # vẽ một khung 1920x1080 ra ảnh (idle | mouse | keys)
walmig --set-bg C:\anh\cua\toi.jpg     # đặt ảnh nền
walmig --check-update                  # hỏi GitHub có bản mới không
```

## Phát hành bản mới

Cần [Inno Setup 6](https://jrsoftware.org/isinfo.php) và `gh` đã đăng nhập.

```powershell
.\scripts\release.ps1 -Version 0.2.0 -Notes "Có gì mới" -Publish
```

Script đổi phiên bản, build, đóng gói `walmig-Setup.exe`, gắn tag và tạo GitHub Release. Các máy đang chạy walmig sẽ tự nhận bản mới.

## Cấu trúc

| File | Nội dung |
|---|---|
| `src/main.rs` | Vòng lặp chính, menu khay, chuột, gõ phím |
| `src/shaders/wall.wgsl` | Toàn bộ hiệu ứng: vệt sáng, màu ánh kim, dải chữ ASCII |
| `src/desktop.rs` | Gắn cửa sổ vào lớp hình nền (sau icon desktop), nhận biết app toàn màn hình |
| `src/background.rs` | Ảnh nền mặc định (vẽ bằng code) và xử lý ảnh tự chọn |
| `src/update.rs`, `src/net.rs` | Tự cập nhật qua GitHub Releases (WinHTTP) |
| `src/audio.rs` | Nghe tiếng bass từ loa (WASAPI loopback) |
| `installer/setup.iss` | Bộ cài Inno Setup |

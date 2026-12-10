// Bản release không hiện cửa sổ console.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod autostart;
mod background;
mod desktop;
mod net;
mod settings;
mod update;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use settings::Settings;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use windows::Win32::Foundation::HWND;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::platform::windows::WindowAttributesExtWindows;
use winit::window::{Window, WindowId};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const FPS: f32 = 30.0;

/// Hộp thông báo của Windows. `ask`: hiện nút Có / Không, trả về true khi bấm Có.
fn message(text: &str, ask: bool) -> bool {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::*;
    let style = MB_TOPMOST | MB_SETFOREGROUND | if ask { MB_YESNO | MB_ICONQUESTION } else { MB_OK | MB_ICONINFORMATION };
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from("walmig"), style) == IDYES }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    res: [f32; 2],
    time: f32,
    bass: f32,
    focus: [f32; 4], // vùng màn hình chính (x, y, w, h) tính bằng pixel
}

/// Pipeline + bộ đệm + ảnh nền, dùng chung cho cửa sổ hình nền và chế độ chụp thử.
struct Renderer {
    pipeline: wgpu::RenderPipeline,
    ubuf: wgpu::Buffer,
    sampler: wgpu::Sampler,
    bind: wgpu::BindGroup,
}

impl Renderer {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat, photo: &image::RgbaImage) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/wall.wgsl"));
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("wall"),
            layout: None,
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let bind = Self::make_bind(device, queue, &pipeline, &ubuf, &sampler, photo);
        Self { pipeline, ubuf, sampler, bind }
    }

    /// Đổi ảnh nền (khi người dùng chọn ảnh khác).
    fn set_photo(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, photo: &image::RgbaImage) {
        self.bind = Self::make_bind(device, queue, &self.pipeline, &self.ubuf, &self.sampler, photo);
    }

    fn make_bind(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pipeline: &wgpu::RenderPipeline,
        ubuf: &wgpu::Buffer,
        sampler: &wgpu::Sampler,
        img: &image::RgbaImage,
    ) -> wgpu::BindGroup {
        let (w, h) = img.dimensions();
        let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("photo"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            tex.as_image_copy(),
            img,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: Some(h) },
            size,
        );
        let view = tex.create_view(&Default::default());
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        })
    }

    fn draw(&self, device: &wgpu::Device, queue: &wgpu::Queue, target: &wgpu::TextureView, u: &Uniforms) -> wgpu::CommandEncoder {
        queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(u));
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        enc
    }
}

struct Gpu {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
}

struct Tray {
    _icon: TrayIcon,
    pause: CheckMenuItem,
    game_pause: CheckMenuItem,
    quit: MenuItem,
    autostart: CheckMenuItem,
    pick_bg: MenuItem,
    default_bg: MenuItem,
    check_update: MenuItem,
    auto_update: CheckMenuItem,
}

struct App {
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    tray: Option<Tray>,
    audio: audio::Audio,
    start: Instant,
    last_frame: Instant,
    last_fs_check: Instant,
    paused: bool,
    fullscreen_blocked: bool,
    /// Cửa sổ hình nền đã gắn vào desktop (để định kỳ giữ đúng kiểu cửa sổ).
    wall_hwnd: Option<HWND>,
    /// Chưa gắn được vào desktop (ví dụ vừa mở máy, Explorer chưa sẵn sàng): thử lại mỗi giây, chưa hiện cửa sổ.
    attach_pending: Option<HWND>,
    /// Lúc trả lại bộ nhớ chỉ dùng khi khởi động / đổi ảnh (trình biên dịch shader của driver...).
    trim_at: Option<Instant>,
    opt: Settings,
    /// Bản mới đã ghi lên menu khay (để chỉ làm một lần).
    update_shown: Option<String>,
}

impl App {
    fn new() -> Self {
        Self {
            window: None,
            gpu: None,
            tray: None,
            audio: audio::Audio::start(),
            start: Instant::now(),
            last_frame: Instant::now(),
            last_fs_check: Instant::now(),
            paused: false,
            fullscreen_blocked: false,
            wall_hwnd: None,
            attach_pending: None,
            trim_at: None,
            opt: Settings::load(),
            update_shown: None,
        }
    }

    /// Có bản mới: ghi lên menu; bật "Tự cập nhật" và không đang chơi game thì cài luôn.
    fn poll_update(&mut self, event_loop: &ActiveEventLoop) {
        let Some(v) = update::available() else { return };
        if self.update_shown.as_deref() != Some(v.as_str()) {
            if let Some(tray) = &self.tray {
                tray.check_update.set_text(format!("Cập nhật lên v{v}"));
                let _ = tray._icon.set_tooltip(Some(format!("walmig v{VERSION} (có bản mới v{v})")));
            }
            self.update_shown = Some(v);
        }
        if self.opt.auto_update && !self.fullscreen_blocked && !self.paused && update::install() {
            event_loop.exit();
        }
    }

    /// Bấm "Kiểm tra cập nhật" / "Cập nhật lên vX".
    fn manual_update(&mut self, event_loop: &ActiveEventLoop) {
        let found = match update::available() {
            Some(v) => Some(v),
            None => match update::check() {
                update::Check::Newer(v) => Some(v),
                update::Check::Latest => {
                    message(&format!("Bạn đang dùng bản mới nhất (v{VERSION})."), false);
                    None
                }
                update::Check::Failed => {
                    message("Không kiểm tra được cập nhật. Kiểm tra kết nối mạng rồi thử lại.", false);
                    None
                }
            },
        };
        if let Some(v) = found {
            if message(&format!("Có walmig v{v} (bạn đang dùng v{VERSION}).\n\nCập nhật ngay? walmig sẽ tự mở lại sau khi cài."), true)
                && update::install()
            {
                event_loop.exit();
            }
        }
    }

    fn render(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().min(0.1);
        let time = self.start.elapsed().as_secs_f32();

        let (Some(gpu), Some(window)) = (&mut self.gpu, &self.window) else { return };
        self.last_frame = now;
        self.audio.update(dt);

        let u = Uniforms {
            res: [gpu.config.width as f32, gpu.config.height as f32],
            time,
            bass: self.audio.bass,
            focus: desktop::primary_in_virtual(),
        };

        let frame = match gpu.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) => f,
            wgpu::CurrentSurfaceTexture::Suboptimal(f) => {
                gpu.surface.configure(&gpu.device, &gpu.config);
                f
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                gpu.surface.configure(&gpu.device, &gpu.config);
                return;
            }
            _ => return, // Timeout / Occluded: bỏ qua khung hình này
        };
        let view = frame.texture.create_view(&Default::default());
        let enc = gpu.renderer.draw(&gpu.device, &gpu.queue, &view, &u);
        gpu.queue.submit([enc.finish()]);
        window.pre_present_notify();
        gpu.queue.present(frame);
    }

    /// Gắn cửa sổ vào lớp hình nền; thành công mới hiện ra.
    fn try_attach(&mut self) {
        let Some(hwnd) = self.attach_pending else { return };
        if desktop::attach_to_desktop(hwnd) {
            // Không dùng window.set_visible: winit sẽ đặt lại kiểu cửa sổ thường (có viền, lấy được focus).
            desktop::show_no_activate(hwnd);
            self.wall_hwnd = Some(hwnd);
            self.attach_pending = None;
        }
    }

    fn handle_menu(&mut self, event_loop: &ActiveEventLoop) {
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            let Some(tray) = &self.tray else { return };
            let before = self.opt;
            if ev.id == tray.quit.id() {
                event_loop.exit();
            } else if ev.id == tray.check_update.id() {
                self.manual_update(event_loop);
                continue;
            } else if ev.id == tray.auto_update.id() {
                self.opt.auto_update = tray.auto_update.is_checked();
            } else if ev.id == tray.pick_bg.id() || ev.id == tray.default_bg.id() {
                let photo = if ev.id == tray.pick_bg.id() {
                    let Some(path) = background::pick_file() else { continue };
                    match background::use_photo(&path) {
                        Ok(p) => p,
                        Err(e) => {
                            message(&e, false);
                            continue;
                        }
                    }
                } else {
                    background::reset()
                };
                if let Some(gpu) = &mut self.gpu {
                    gpu.renderer.set_photo(&gpu.device, &gpu.queue, &photo);
                    self.trim_at = Some(Instant::now() + Duration::from_secs(5));
                }
            } else if ev.id == tray.pause.id() {
                self.paused = tray.pause.is_checked();
            } else if ev.id == tray.game_pause.id() {
                self.opt.game_pause = tray.game_pause.is_checked();
            } else if ev.id == tray.autostart.id() {
                let want = tray.autostart.is_checked();
                if !autostart::set(want) {
                    tray.autostart.set_checked(!want);
                }
            }
            if self.opt != before {
                self.opt.save();
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let (vx, vy, vw, vh) = desktop::virtual_screen();
        let attrs = Window::default_attributes()
            .with_title("walmig")
            .with_decorations(false)
            .with_skip_taskbar(true)
            .with_visible(false)
            .with_position(PhysicalPosition::new(vx, vy))
            .with_inner_size(PhysicalSize::new(vw as u32, vh as u32));
        let window = Arc::new(event_loop.create_window(attrs).expect("tạo cửa sổ"));

        let RawWindowHandle::Win32(h) = window.window_handle().unwrap().as_raw() else { unreachable!() };
        let hwnd = HWND(h.hwnd.get() as *mut _);
        // Không hiện thành cửa sổ thường phủ kín màn hình nếu chưa gắn được: thử lại sau.
        self.attach_pending = Some(hwnd);
        self.try_attach();
        // Đã bật chạy khi mở máy: cập nhật đường dẫn exe phòng khi file đã đổi chỗ.
        if autostart::is_enabled() {
            autostart::set(true);
        }
        autostart::remove_old();
        update::spawn_auto_check();

        self.gpu = Some(pollster::block_on(init_gpu(window.clone(), vw as u32, vh as u32)));
        self.tray = Some(build_tray(&self.opt));
        self.trim_at = Some(Instant::now() + Duration::from_secs(5));
        self.window = Some(window);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.config.width = size.width;
                    gpu.config.height = size.height;
                    gpu.surface.configure(&gpu.device, &gpu.config);
                }
            }
            WindowEvent::RedrawRequested => self.render(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.handle_menu(event_loop);

        // Kiểm tra game/app toàn màn hình mỗi giây.
        if self.last_fs_check.elapsed() > Duration::from_secs(1) {
            self.last_fs_check = Instant::now();
            self.fullscreen_blocked = self.opt.game_pause && desktop::fullscreen_app_running();
            if let Some(h) = self.wall_hwnd {
                desktop::keep_wallpaper_style(h);
            }
            self.try_attach();
            self.poll_update(event_loop);
            if self.trim_at.is_some_and(|t| Instant::now() >= t) {
                self.trim_at = None;
                desktop::trim_memory();
            }
        }

        let now = Instant::now();
        if self.paused || self.fullscreen_blocked || self.attach_pending.is_some() {
            // Đứng yên, gần như không tốn tài nguyên.
            self.last_frame = now;
            event_loop.set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(250)));
            return;
        }

        // Hình nền trôi chậm nên 30 khung/giây là đủ mượt, đỡ tốn GPU hơn nhiều so với chạy theo tần số quét.
        let step = Duration::from_secs_f32(0.9 / FPS);
        let next = self.last_frame + step;
        if now >= next {
            if let Some(w) = &self.window {
                w.request_redraw();
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(now + step));
        } else {
            event_loop.set_control_flow(ControlFlow::WaitUntil(next));
        }
    }
}

fn instance() -> wgpu::Instance {
    // Chỉ dùng DX12 (có sẵn trên Windows 10/11), không nạp thêm Vulkan/OpenGL.
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
}

async fn init_gpu(window: Arc<Window>, w: u32, h: u32) -> Gpu {
    let instance = instance();
    let surface = instance.create_surface(window).expect("tạo surface");
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            ..Default::default()
        })
        .await
        .expect("không tìm thấy GPU");
    let (device, queue) = adapter.request_device(&Default::default()).await.expect("tạo device");

    let mut config = surface.get_default_config(&adapter, w, h).expect("surface không hỗ trợ");
    config.present_mode = wgpu::PresentMode::AutoVsync;
    config.desired_maximum_frame_latency = 1;
    surface.configure(&device, &config);
    let renderer = Renderer::new(&device, &queue, config.format, &background::load());
    Gpu { surface, device, queue, config, renderer }
}

fn build_tray(opt: &Settings) -> Tray {
    let pause = CheckMenuItem::new("Tạm dừng", true, false, None);
    let game_pause = CheckMenuItem::new("Tự dừng khi chơi game / toàn màn hình", true, opt.game_pause, None);
    let quit = MenuItem::new("Thoát", true, None);
    let autostart = CheckMenuItem::new("Chạy khi mở máy", true, autostart::is_enabled(), None);
    let pick_bg = MenuItem::new("Chọn ảnh…", true, None);
    let default_bg = MenuItem::new("Dùng ảnh mặc định", true, None);
    let check_update = MenuItem::new("Kiểm tra cập nhật", true, None);
    let auto_update = CheckMenuItem::new("Tự cập nhật", true, opt.auto_update, None);
    let version = MenuItem::new(format!("walmig v{VERSION}"), false, None);

    let bg_menu = Submenu::new("Ảnh nền", true);
    bg_menu.append(&pick_bg).unwrap();
    bg_menu.append(&default_bg).unwrap();

    let menu = Menu::new();
    menu.append(&version).unwrap();
    menu.append(&PredefinedMenuItem::separator()).unwrap();
    menu.append(&bg_menu).unwrap();
    menu.append(&PredefinedMenuItem::separator()).unwrap();
    menu.append(&pause).unwrap();
    menu.append(&game_pause).unwrap();
    menu.append(&autostart).unwrap();
    menu.append(&PredefinedMenuItem::separator()).unwrap();
    menu.append(&check_update).unwrap();
    menu.append(&auto_update).unwrap();
    menu.append(&PredefinedMenuItem::separator()).unwrap();
    menu.append(&quit).unwrap();

    let icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(format!("walmig v{VERSION}"))
        .with_icon(make_icon())
        .build()
        .expect("tạo icon khay");
    Tray {
        _icon: icon,
        pause,
        game_pause,
        quit,
        autostart,
        pick_bg,
        default_bg,
        check_update,
        auto_update,
    }
}

/// Icon 32x32 vẽ bằng code: vòng tròn chuyển màu xanh dương - xanh lá như vệt sáng.
fn make_icon() -> Icon {
    const S: u32 = 32;
    let mut px = Vec::with_capacity((S * S * 4) as usize);
    for y in 0..S {
        for x in 0..S {
            let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
            let r = (dx * dx + dy * dy).sqrt();
            let ring = (1.0 - ((r - 11.0).abs() - 2.5).max(0.0)).clamp(0.0, 1.0);
            let dot = (1.0 - (r - 4.0).max(0.0)).clamp(0.0, 1.0);
            let a = ring.max(dot);
            let t = y as f32 / S as f32;
            px.extend_from_slice(&[(40.0 + 160.0 * t) as u8, (110.0 + 130.0 * t) as u8, (255.0 - 200.0 * t) as u8, (a * 255.0) as u8]);
        }
    }
    Icon::from_rgba(px, S, S).unwrap()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--snap") {
        let photo = if args.iter().any(|a| a == "bg=default") { background::default_photo() } else { background::load() };
        snapshot(&args[2], &photo);
        return;
    }
    // `walmig --set-bg <ảnh>`: đặt ảnh nền (như mục "Chọn ảnh…"), có hiệu lực lần mở sau.
    if args.get(1).map(String::as_str) == Some("--set-bg") {
        match args.get(2).map(|p| background::use_photo(std::path::Path::new(p))) {
            Some(Ok(_)) => println!("Đã đặt ảnh nền."),
            Some(Err(e)) => eprintln!("{e}"),
            None => eprintln!("Cách dùng: walmig --set-bg <đường dẫn ảnh>"),
        }
        return;
    }
    // Kiểm tra: `walmig --check-update` in ra kết quả hỏi GitHub.
    if args.get(1).map(String::as_str) == Some("--check-update") {
        println!("v{VERSION}: {:?}", update::check());
        return;
    }
    let event_loop = EventLoop::new().unwrap();
    let mut app = App::new();
    event_loop.run_app(&mut app).unwrap();
    // Dọn dẹp: đóng cửa sổ rồi vẽ lại hình nền gốc.
    drop(app);
    desktop::restore_wallpaper();
}

/// Chế độ kiểm tra: `walmig --snap <file.png> [bg=default]`: vẽ một khung hình 1920x1080 ra file ảnh.
pub fn snapshot(out: &str, photo: &image::RgbaImage) {
    pollster::block_on(async {
        let (w, h) = (1920u32, 1080u32);
        let instance = instance();
        let adapter = instance.request_adapter(&Default::default()).await.unwrap();
        let (device, queue) = adapter.request_device(&Default::default()).await.unwrap();
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let renderer = Renderer::new(&device, &queue, format, photo);

        let u = Uniforms { res: [w as f32, h as f32], time: std::env::args().find_map(|a| a.strip_prefix("t=").and_then(|v| v.parse().ok())).unwrap_or(20.0), bass: 0.3, focus: [0.0, 0.0, w as f32, h as f32] };

        let row = (w * 4).div_ceil(256) * 256;
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let view = tex.create_view(&Default::default());
        let mut enc = renderer.draw(&device, &queue, &view, &u);
        enc.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        queue.submit([enc.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = buf.slice(..).get_mapped_range().unwrap();
        let mut img = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let start = (y * row) as usize;
            img.extend_from_slice(&data[start..start + (w * 4) as usize]);
        }
        image::save_buffer(out, &img, w, h, image::ExtendedColorType::Rgba8).unwrap();
    });
}

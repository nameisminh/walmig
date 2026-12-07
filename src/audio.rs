//! Thu âm thanh đang phát ra loa (WASAPI loopback) và tách thành các dải tần.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const BANDS: usize = 64;
const WINDOW: usize = 2048;

struct Shared {
    samples: Vec<f32>, // vòng đệm mono, WINDOW mẫu gần nhất
    pos: usize,
    sample_rate: f32,
    last_data: Instant,
}

pub struct Audio {
    shared: Arc<Mutex<Shared>>,
    window: Vec<f32>,
    scratch: Vec<f32>,
    smooth: [f32; BANDS],
    peak: f32,
    pub bands: [f32; BANDS],
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub level: f32,
    /// Dịu mắt: phản ứng chậm và mượt hơn.
    pub soft: bool,
}

impl Audio {
    pub fn start() -> Self {
        let shared = Arc::new(Mutex::new(Shared {
            samples: vec![0.0; WINDOW],
            pos: 0,
            sample_rate: 48000.0,
            last_data: Instant::now(),
        }));
        let s = shared.clone();
        std::thread::Builder::new().name("audio".into()).spawn(move || capture_loop(s)).unwrap();

        let window = (0..WINDOW).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / WINDOW as f32).cos()).collect();
        Self {
            shared,
            window,
            scratch: vec![0.0; WINDOW],
            smooth: [0.0; BANDS],
            peak: 0.05,
            bands: [0.0; BANDS],
            bass: 0.0,
            mid: 0.0,
            treble: 0.0,
            level: 0.0,
            soft: true,
        }
    }

    /// Tính lại phổ tần số, gọi mỗi khung hình.
    pub fn update(&mut self, dt: f32) {
        let (rate, fresh) = {
            let s = self.shared.lock().unwrap();
            for i in 0..WINDOW {
                self.scratch[i] = s.samples[(s.pos + i) % WINDOW] * self.window[i];
            }
            (s.sample_rate, s.last_data.elapsed() < Duration::from_millis(150))
        };
        if !fresh {
            // Không có âm thanh (WASAPI ngừng gửi dữ liệu khi im lặng).
            self.scratch.iter_mut().for_each(|v| *v = 0.0);
        }

        // Goertzel cho từng dải, chia theo thang log từ 35 Hz đến 16 kHz.
        let (lo, hi) = (35.0f32, 16000.0f32.min(rate * 0.45));
        let mut raw = [0.0f32; BANDS];
        let mut frame_max = 0.0f32;
        for (b, out) in raw.iter_mut().enumerate() {
            let freq = lo * (hi / lo).powf((b as f32 + 0.5) / BANDS as f32);
            let coeff = 2.0 * (2.0 * PI * freq / rate).cos();
            let (mut s1, mut s2) = (0.0f32, 0.0f32);
            for &x in &self.scratch {
                let s0 = x + coeff * s1 - s2;
                s2 = s1;
                s1 = s0;
            }
            let power = (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0);
            // Tần số cao vốn nhỏ hơn, bù thêm để nhìn đều hơn.
            let tilt = 1.0 + b as f32 / BANDS as f32 * 3.0;
            *out = (power.sqrt() * tilt / WINDOW as f32 * 40.0 + 1.0).ln();
            frame_max = frame_max.max(*out);
        }

        // Tự cân âm lượng: nhạc nhỏ vẫn nhảy rõ, nhạc to không bị cháy.
        self.peak = if frame_max > self.peak { frame_max } else { (self.peak - dt * 0.15).max(0.25) };

        let (a, d) = if self.soft { (8.0, 2.5) } else { (30.0, 6.0) };
        let attack = 1.0 - (-dt * a).exp();
        let decay = 1.0 - (-dt * d).exp();
        for b in 0..BANDS {
            let target = (raw[b] / self.peak).clamp(0.0, 1.0);
            let k = if target > self.smooth[b] { attack } else { decay };
            self.smooth[b] += (target - self.smooth[b]) * k;
        }
        self.bands = self.smooth;

        let avg = |r: std::ops::Range<usize>| r.clone().map(|i| self.smooth[i]).sum::<f32>() / r.len() as f32;
        self.bass = avg(0..10);
        self.mid = avg(10..36);
        self.treble = avg(36..BANDS);
        self.level = avg(0..BANDS);
    }
}

/// Luồng thu âm: tự kết nối lại khi đổi thiết bị phát (cắm tai nghe, đổi loa...).
fn capture_loop(shared: Arc<Mutex<Shared>>) {
    let host = cpal::default_host();
    loop {
        let Some(device) = host.default_output_device() else {
            std::thread::sleep(Duration::from_secs(2));
            continue;
        };
        let name = device.name().unwrap_or_default();
        let failed = Arc::new(AtomicBool::new(false));
        match build_stream(&device, shared.clone(), failed.clone()) {
            Ok(stream) => {
                let _ = stream.play();
                loop {
                    std::thread::sleep(Duration::from_secs(2));
                    let current = host.default_output_device().and_then(|d| d.name().ok()).unwrap_or_default();
                    if failed.load(Ordering::Relaxed) || current != name {
                        break;
                    }
                }
            }
            Err(e) => {
                eprintln!("Không mở được âm thanh: {e}");
                std::thread::sleep(Duration::from_secs(2));
            }
        }
    }
}

fn build_stream(
    device: &cpal::Device,
    shared: Arc<Mutex<Shared>>,
    failed: Arc<AtomicBool>,
) -> Result<cpal::Stream, Box<dyn std::error::Error>> {
    let config = device.default_output_config()?;
    let channels = config.channels() as usize;
    shared.lock().unwrap().sample_rate = config.sample_rate().0 as f32;

    let push = move |data: &[f32]| {
        let mut s = shared.lock().unwrap();
        for frame in data.chunks(channels) {
            let mono = frame.iter().sum::<f32>() / channels as f32;
            let p = s.pos;
            s.samples[p] = mono;
            s.pos = (p + 1) % WINDOW;
        }
        s.last_data = Instant::now();
    };
    let on_err = move |e| {
        eprintln!("Lỗi âm thanh: {e}");
        failed.store(true, Ordering::Relaxed);
    };

    // Trên Windows, mở luồng *thu* trên thiết bị *phát* = loopback.
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => device.build_input_stream(&config.into(), move |d: &[f32], _| push(d), on_err, None)?,
        cpal::SampleFormat::I16 => {
            let mut buf = Vec::new();
            device.build_input_stream(
                &config.into(),
                move |d: &[i16], _| {
                    buf.clear();
                    buf.extend(d.iter().map(|&v| v as f32 / 32768.0));
                    push(&buf)
                },
                on_err,
                None,
            )?
        }
        f => return Err(format!("định dạng âm thanh chưa hỗ trợ: {f:?}").into()),
    };
    Ok(stream)
}

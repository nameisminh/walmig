// walmig: ảnh nền nhoè tông xanh đêm, quầng "ảnh nhiệt" mềm trôi chậm trên mặt người
// (lõi vàng chanh -> cam -> đỏ -> tím ở rìa), một quầng xanh trắng ở vai,
// và lưới chữ số nhỏ màu trắng hiện trong vùng nóng.

struct U {
    res: vec2f,
    time: f32,
    bass: f32,
    focus: vec4f,             // vùng màn hình chính (x, y, w, h) tính bằng pixel
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var photo: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

const IMG: vec2f = vec2f(1282.0, 718.0);   // kích thước ảnh nền

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(p * 2.0 - 1.0, 0.0, 1.0);
}

fn hash21(p: vec2f) -> f32 {
    var p3 = fract(vec3f(p.x, p.y, p.x) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}
fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash21(i), hash21(i + vec2f(1.0, 0.0)), w.x),
               mix(hash21(i + vec2f(0.0, 1.0)), hash21(i + vec2f(1.0, 1.0)), w.x), w.y);
}
fn sd_seg(p: vec2f, a: vec2f, b: vec2f) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * h);
}

// Ảnh phủ kín màn hình chính (cắt bớt mép nếu khác tỉ lệ): tỉ lệ pixel ảnh -> pixel màn hình.
fn img_scale() -> f32 { return max(u.focus.z / IMG.x, u.focus.w / IMG.y); }
fn img_to_screen(q: vec2f) -> vec2f {
    return u.focus.xy + 0.5 * u.focus.zw + (q - 0.5 * IMG) * img_scale();
}
fn screen_to_img(pos: vec2f) -> vec2f {
    return (pos - u.focus.xy - 0.5 * u.focus.zw) / img_scale() + 0.5 * IMG;
}

fn blob(pos: vec2f, c: vec2f, r: vec2f) -> f32 {
    let d = (pos - c) / (r * img_scale());
    return exp(-dot(d, d));
}

// Đường đi ngẫu nhiên mượt (-1..1) theo thời gian, mỗi `seed` một đường khác nhau.
fn wander(t: f32, seed: f32) -> f32 {
    return (noise(vec2f(t * 0.11, seed)) * 0.65 + noise(vec2f(t * 0.27, seed + 17.0)) * 0.35) * 2.0 - 1.0;
}

// Trường liên tục theo pixel, không chia ô: tránh đường nối khi tính độ lệch
// và độ sáng ở hai phía biên ô. Các hướng và bước sóng khác nhau để mép loang tự nhiên.
fn flow(p: vec2f) -> f32 {
    return 0.5 + 0.21 * sin(dot(p, vec2f(2.13, 1.07)))
               + 0.17 * sin(dot(p, vec2f(-0.87, 2.53)) + 1.7)
               + 0.12 * sin(dot(p, vec2f(3.41, -1.93)) + 4.1);
}

// Nhiệt: x = vệt ấm che khoảng 1/3 khuôn mặt (ngang tầm mắt), y = đốm lạnh xanh trắng cạnh đó.
// Vệt lang thang ngẫu nhiên quanh mặt, mép loang như chất lỏng, nhún theo nhạc.
fn heat_at(pos0: vec2f, t: f32, bass: f32) -> vec2f {
    let q = screen_to_img(pos0) * 0.008;
    let wob = vec2f(flow(q + vec2f(t * 0.13, -t * 0.09)), flow(q + vec2f(5.2, 1.3) - t * 0.11)) - 0.5;
    let pos = pos0 + wob * 40.0 * img_scale();
    let pump = 0.9 + bass * 0.3;
    // Chỉ trôi trong vùng mặt (dưới chân tóc, trên cằm), không lên tóc.
    let face = img_to_screen(vec2f(745.0 + 40.0 * wander(t, 1.0), 304.0 + 10.0 * wander(t, 2.0)));
    let side = face + vec2f(-45.0 + 25.0 * wander(t, 3.0), 6.0 * wander(t, 4.0)) * img_scale();
    let rcool = face + vec2f(70.0 + 30.0 * wander(t, 5.0), 10.0 + 20.0 * wander(t, 6.0)) * img_scale();
    let h = blob(pos, face, vec2f(85.0, 30.0)) * 1.25 + blob(pos, side, vec2f(60.0, 24.0)) * 0.5;
    let c = blob(pos, rcool, vec2f(45.0, 38.0)) * 0.7;
    let n = 0.75 + 0.5 * flow(screen_to_img(pos0) * 0.014 + vec2f(t * 0.2, -t * 0.15));
    return vec2f(1.0 - exp(-h * n * pump * 1.3), 1.0 - exp(-c * n * pump * 1.1));
}

// Bảng màu như ảnh mẫu, dịu kiểu pastel: rìa tím nhạt -> hồng đào -> vàng kem -> lõi vàng chanh -> gần trắng.
fn thermal(h: f32) -> vec3f {
    var c = vec3f(0.48, 0.44, 0.70);
    c = mix(c, vec3f(0.78, 0.55, 0.66), smoothstep(0.08, 0.26, h));
    c = mix(c, vec3f(0.95, 0.72, 0.58), smoothstep(0.24, 0.42, h));
    c = mix(c, vec3f(0.93, 0.90, 0.55), smoothstep(0.40, 0.58, h));
    c = mix(c, vec3f(0.78, 0.96, 0.50), smoothstep(0.56, 0.78, h));
    return mix(c, vec3f(0.90, 1.00, 0.82), smoothstep(0.82, 1.0, h));
}

// Ký tự trong ô (toạ độ 0..1, y hướng xuống): khoảng cách tới nét.
fn glyph(id: u32, q: vec2f) -> f32 {
    switch id {
        case 0u: { return length(q - vec2f(0.5, 0.62)) - 0.05; }                                     // ·
        case 1u: { return min(length(q - vec2f(0.5, 0.36)), length(q - vec2f(0.5, 0.68))) - 0.045; } // :
        case 2u: { return min(sd_seg(q, vec2f(0.26, 0.52), vec2f(0.74, 0.52)),
                              sd_seg(q, vec2f(0.5, 0.28), vec2f(0.5, 0.76))); }                      // +
        case 3u: { return min(sd_seg(q, vec2f(0.26, 0.42), vec2f(0.74, 0.42)),
                              sd_seg(q, vec2f(0.26, 0.62), vec2f(0.74, 0.62))); }                    // =
        case 4u: {                                                                                   // *
            let c = vec2f(0.5, 0.5);
            var d = sd_seg(q, c + vec2f(0.0, -0.22), c + vec2f(0.0, 0.22));
            d = min(d, sd_seg(q, c + vec2f(-0.21, -0.11), c + vec2f(0.21, 0.11)));
            return min(d, sd_seg(q, c + vec2f(-0.21, 0.11), c + vec2f(0.21, -0.11)));
        }
        case 5u: { return min(sd_seg(q, vec2f(0.5, 0.2), vec2f(0.5, 0.8)),                          // 1
                              sd_seg(q, vec2f(0.34, 0.32), vec2f(0.5, 0.2))); }
        case 6u: {                                                                                   // 2
            var d = sd_seg(q, vec2f(0.29, 0.32), vec2f(0.40, 0.21));
            d = min(d, sd_seg(q, vec2f(0.40, 0.21), vec2f(0.60, 0.21)));
            d = min(d, sd_seg(q, vec2f(0.60, 0.21), vec2f(0.71, 0.33)));
            d = min(d, sd_seg(q, vec2f(0.71, 0.33), vec2f(0.29, 0.79)));
            return min(d, sd_seg(q, vec2f(0.29, 0.79), vec2f(0.73, 0.79)));
        }
        case 7u: { return min(sd_seg(q, vec2f(0.29, 0.21), vec2f(0.71, 0.21)),                      // 7
                              sd_seg(q, vec2f(0.71, 0.21), vec2f(0.43, 0.8))); }
        default: { return abs(length((q - vec2f(0.5, 0.5)) / vec2f(0.2, 0.29)) - 1.0) * 0.2; }     // 0
    }
}

// Ký tự ngẫu nhiên của ô trong "lượt" `slot`: chỉ số 1 2 7 0 (ký hiệu = + : * nhìn như vạch gạch).
fn cell_ink(id: vec2f, slot: f32, f: vec2f, cw: f32, px: f32) -> f32 {
    let r = hash21(id * 0.73 + slot * 3.7);
    let g = 5u + u32(fract(r * 7.13) * 4.0);                    // chỉ số 1 2 7 0
    let d = glyph(g, f) * cw;
    let w = px * 0.5;
    return smoothstep(w + 0.8, w - 0.3, d);
}

@fragment
fn fs(@builtin(position) fp: vec4f) -> @location(0) vec4f {
    let pos = fp.xy;
    let t = u.time;
    let s = img_scale();
    let v = (pos - u.focus.xy) / u.focus.zw;

    // --- Nền: ảnh nhoè tông xanh đêm, thở rất nhẹ ---
    let hh = heat_at(pos, t, u.bass);
    let zoom = 1.02 + 0.008 * sin(t * 0.12);
    // Ảnh dưới vệt bị kéo lệch nhẹ sang ngang, nhịp qua lại.
    let drag = hh.x * 20.0 * (0.6 + 0.4 * sin(t * 0.7 + screen_to_img(pos).y * 0.03));
    let q = (screen_to_img(pos) - 0.5 * IMG) / zoom + 0.5 * IMG - vec2f(drag, 0.0);
    var bg = textureSampleLevel(photo, samp, clamp(q / IMG, vec2f(0.0), vec2f(1.0)), 0.0).rgb;
    let quv = screen_to_img(pos) / IMG;
    let outside = max(max(-quv.x, quv.x - 1.0), max(-quv.y, quv.y - 1.0));
    bg = mix(bg, vec3f(0.002, 0.003, 0.010), smoothstep(0.0, 0.15, outside));

    // --- Quầng nhiệt: ánh sáng mềm hắt lên ảnh, trong như sương (vẫn thấy mặt phía sau) ---
    let h = hh.x;
    var tc = thermal(h);
    tc = tc * tc;                                         // sRGB -> tuyến tính
    let warm_a = pow(smoothstep(0.0, 0.9, h), 1.2) * 0.85;
    var col = bg * (1.0 - warm_a * 0.3) + tc * warm_a * 0.75 + bg * tc * warm_a * 2.2;
    // Quầng lạnh xanh trắng bên phải mặt.
    let cool = vec3f(0.70, 0.82, 1.0);
    let cool_a = pow(smoothstep(0.0, 0.9, hh.y), 1.3) * (1.0 - warm_a);
    col += cool * cool * cool_a * 0.3 + bg * cool_a * 1.2;

    // --- Chữ kiểu "robot mã hoá": lưới đứng yên; từng đợt quét ngang qua vệt làm chữ xáo trộn
    //     nhanh rồi khoá lại thành chữ mới; thỉnh thoảng vài ô tự xáo trộn ---
    let hot = max(h, hh.y);
    if (hot > 0.06) {
        let px = max(s / 1.5, 0.7);
        let cell = vec2f(11.0, 15.0) * s / 1.5;
        let p = pos - u.focus.xy;
        let id = floor(p / cell);
        let f = fract(p / cell);
        let cc = u.focus.xy + (id + 0.5) * cell;
        let hc2 = heat_at(cc, t, 0.3);
        let hc = max(hc2.x, hc2.y * 0.9);
        if (hc > 0.08) {
            // Mỗi ô có nhịp riêng (3–7 giây, lệch pha ngẫu nhiên): xáo trộn ~0.5 giây rồi khoá
            // thành số mới. Không có vạch quét chạy ngang.
            let per = 3.0 + 4.0 * hash21(id + 3.3);
            let ph = t / per + hash21(id + 7.7);
            let age = fract(ph) * per;                       // giây kể từ lúc ô bắt đầu xáo trộn
            let scramble = 1.0 - smoothstep(0.35, 0.55, age);
            let behind = exp(-age * 1.5) * (1.0 - scramble);
            var slot = floor(ph);
            if (scramble > 0.35) { slot = 100.0 + floor(t * 20.0 + hash21(id) * 5.0); }
            let ink = cell_ink(id, slot, f, cell.x, px);
            let k = smoothstep(0.08, 0.65, hc) * (0.45 + 0.55 * hash21(id + 9.1));
            let gc = mix(vec3f(0.85, 0.9, 1.0), vec3f(1.0, 1.0, 0.96), smoothstep(0.3, 0.8, hc));
            let hi = vec3f(0.75, 1.0, 0.85);                 // chữ đang xáo trộn ngả xanh bạc hà
            col += mix(gc, hi, scramble) * ink * k * (0.5 + 0.6 * scramble + 0.25 * behind);
        }
    }

    // Tối ở góc + hạt phim mịn.
    let vv = v - 0.5;
    col *= 1.0 - 0.35 * dot(vv, vv);
    col *= 1.0 + (hash21(floor(pos) + floor(t * 12.0) * 17.3) - 0.5) * 0.05;
    return vec4f(col, 1.0);
}

// Hình nền "ảnh nhiệt": ảnh nền nhoè, vệt sáng ánh kim chạy theo chuột,
// trên vệt sáng hiện các dải ký tự mảnh "· : + * = 2".

struct U {
    res: vec2f,
    time: f32,
    bass: f32,
    focus: vec4f,             // vùng màn hình chính (x, y, w, h) tính bằng pixel
    mouse: vec4f,             // x, y (pixel), độ hiện, tốc độ
    idle: vec4f,              // x: độ hiện của vệt sáng tự trôi (khi không dùng chuột)
    opts: vec4f,              // tuỳ chọn chuột: kiểu (0 tắt, 1 đơn giản, 2 ánh kim), thời gian vệt, cỡ, cờ bit
    clicks: array<vec4f, 6>,  // x, y, thời điểm, có dữ liệu
    trail: array<vec4f, 32>,  // vệt chuột: x, y, thời điểm, có dữ liệu
    sparks: array<vec4f, 8>,  // tia loé khi gõ phím: x, y (pixel ảnh nền), thời điểm, có dữ liệu
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var photo: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

const IMG: vec2f = vec2f(1282.0, 718.0);   // kích thước ảnh nền
// Tuỳ chọn chuột (từ menu khay).
fn mouse_style() -> u32 { return u32(u.opts.x + 0.5); }
fn trail_life() -> f32 { return u.opts.y; }
fn trail_size() -> f32 { return u.opts.z; }
fn flag(bit: u32) -> bool { return (u32(u.opts.w + 0.5) & bit) != 0u; }  // 1 click, 2 lệch nền, 4 chữ ASCII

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
fn fbm(p0: vec2f) -> f32 {
    var v = 0.0;
    var a = 0.5;
    var p = p0;
    for (var i = 0; i < 4; i++) {
        v += a * noise(p);
        p = p * 2.03 + vec2f(1.7, 9.2);
        a *= 0.5;
    }
    return v;
}
fn sd_seg(p: vec2f, a: vec2f, b: vec2f) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * h);
}

// Ảnh phủ kín màn hình chính (cắt bớt mép nếu khác tỉ lệ): tỉ lệ pixel ảnh -> pixel màn hình.
fn img_scale() -> f32 { return max(u.focus.z / IMG.x, u.focus.w / IMG.y); }
// Toạ độ trong ảnh nền (pixel ảnh) -> pixel màn hình.
fn img_to_screen(q: vec2f) -> vec2f {
    return u.focus.xy + 0.5 * u.focus.zw + (q - 0.5 * IMG) * img_scale();
}
fn screen_to_img(pos: vec2f) -> vec2f {
    return (pos - u.focus.xy - 0.5 * u.focus.zw) / img_scale() + 0.5 * IMG;
}

// Một đốm nhiệt hình elip, r tính theo pixel ảnh.
fn blob(pos: vec2f, c: vec2f, r: vec2f) -> f32 {
    let d = (pos - c) / (r * img_scale());
    return exp(-dot(d, d));
}

// Độ lệch "loang" cho viền vệt sáng: mép uốn lượn như chất lỏng, trôi chậm.
fn warp(pos: vec2f, t: f32) -> vec2f {
    let q = screen_to_img(pos) * 0.006;
    let a = noise(q + vec2f(t * 0.05, -t * 0.03)) * 0.65 + noise(q * 2.1 + vec2f(-t * 0.08, t * 0.06)) * 0.35;
    let b = noise(q + vec2f(5.2, 1.3) - vec2f(t * 0.04, t * 0.05)) * 0.65 + noise(q * 2.1 + vec2f(3.1, 7.7) + t * 0.07) * 0.35;
    return pos + (vec2f(a, b) - 0.5) * 110.0 * img_scale();
}

// Nhiệt tại một pixel: x = độ nóng, y = "tuổi" (0 = vừa chạm, 1 = vệt cũ sắp nguội).
// z = phần nhiệt do chuột gây ra (0..1), để tô màu đơn giản hơn ở đó.
fn heat_at(pos0: vec2f) -> vec3f {
    let t = u.time;
    let s = img_scale();
    let pos = warp(pos0, t);
    var h = 0.0;
    var aged = 0.0;
    var mh = 0.0;

    // Vệt chuột: nối các điểm liên tiếp thành một dải liền (như sao chổi),
    // đầu mảnh và nóng, đuôi phình to, nguội dần và ngả đỏ hồng.
    let style = mouse_style();
    let life = trail_life();
    let fancy = style == 2u;
    var tm = 0.0;
    var tk = 0.0;
    for (var i = 0u; i < 32u; i++) {
        if (style == 0u) { break; }
        let a = u.trail[i];
        let age_a = t - a.z;
        if (a.w <= 0.0 || age_a < 0.0 || age_a > life) { continue; }
        let b = u.trail[(i + 31u) % 32u];
        var pb = a.xy;
        var age_b = age_a;
        let gap = a.z - b.z;
        if (b.w > 0.0 && gap > 0.0 && gap < 0.2) { pb = b.xy; age_b = t - b.z; }
        let pa = pos - a.xy;
        let ba = pb - a.xy;
        let f = clamp(dot(pa, ba) / max(dot(ba, ba), 0.001), 0.0, 1.0);
        let d = length(pa - ba * f);
        let k = clamp(mix(age_a, age_b, f) / life, 0.0, 1.0);
        // Ánh kim: đuôi phình to hơn; đơn giản: dải mảnh đều.
        let r = select(48.0 * (0.8 + k * 0.5), 62.0 * (0.7 + k * 1.1), fancy) * s * trail_size();
        if (d > r * 3.0) { continue; }
        let w = exp(-d * d / (r * r)) * pow(1.0 - k, 1.15);
        if (w > tm) { tm = w; tk = k; }
    }
    let tw = tm * select(0.8, 0.95, fancy);
    h += tw;
    mh += tw;
    // Ánh kim: phần cũ của vệt ngả cam - đỏ - hồng.
    if (fancy) { aged += tw * (tk * 1.15 + 0.1); }

    // Ngay dưới con trỏ: lõi nóng nhất.
    let cur = blob(pos, u.mouse.xy, vec2f(72.0, 56.0) * trail_size()) * u.mouse.z * select(1.0, 0.0, style == 0u) * (0.75 + u.bass * 0.25);
    h += cur;
    mh += cur;
    aged += cur * 0.05;

    // Khi không dùng chuột: một vệt sáng giữa khung (chỗ mặt người nếu ảnh nền là chân dung) và một vệt ở góc dưới trái, trôi rất chậm.
    // Gõ phím càng nhanh (u.idle.y) vệt sáng càng rực.
    let idle = u.idle.x * (0.9 + u.bass * 0.3) * (1.0 + 0.6 * u.idle.y);
    let face = img_to_screen(vec2f(755.0 + 22.0 * sin(t * 0.23), 300.0 + 12.0 * sin(t * 0.31 + 1.0)));
    let tail = img_to_screen(vec2f(645.0 + 20.0 * sin(t * 0.17 + 2.0), 280.0 + 10.0 * sin(t * 0.27)));
    let low = img_to_screen(vec2f(560.0 + 30.0 * sin(t * 0.19 + 0.5), 620.0 + 15.0 * sin(t * 0.25)));
    let wf = blob(pos, face, vec2f(120.0, 75.0)) * idle * 1.3;
    let wt = blob(pos, tail, vec2f(115.0, 55.0)) * idle * 0.6;
    let wl = blob(pos, low, vec2f(105.0, 115.0)) * idle * 0.55;
    h += wf + wt + wl;
    aged += wf * 0.1 + wt * 0.95 + wl * 0.25;

    // Gõ phím: mỗi lần nhấn một tia loé nhỏ quanh vệt sáng, bùng nhanh rồi tắt.
    for (var i = 0u; i < 8u; i++) {
        let kp = u.sparks[i];
        let age = t - kp.z;
        if (kp.w <= 0.0 || age < 0.0 || age > 1.0) { continue; }
        let wgt = blob(pos, img_to_screen(kp.xy), vec2f(36.0, 28.0) * (1.0 + age * 0.9))
            * smoothstep(0.0, 0.05, age) * pow(1.0 - age, 1.6) * 0.9;
        h += wgt;
        aged += wgt * 0.05;
    }

    // Click: một nhịp sáng nhỏ rồi tắt.
    for (var i = 0u; i < 6u; i++) {
        let ck = u.clicks[i];
        let age = t - ck.z;
        if (style == 0u || !flag(1u)) { break; }
        if (ck.w <= 0.0 || age < 0.0 || age > 1.8) { continue; }
        let k = age / 1.8;
        let wgt = blob(pos, ck.xy, vec2f(45.0 + age * 40.0) * trail_size()) * pow(1.0 - k, 2.0) * 0.7;
        h += wgt;
        mh += wgt;
    }

    // Loang không đều cho tự nhiên.
    let n = noise(screen_to_img(pos0) * 0.012 + vec2f(t * 0.1, -t * 0.07));
    h *= 0.75 + 0.5 * n;
    // Nén lại: chồng nhiều vệt cũng không cháy trắng.
    let hc = 1.0 - exp(-h * 1.25);
    return vec3f(hc, clamp(aged / max(h, 0.0001), 0.0, 1.0), clamp(mh / max(h, 0.0001), 0.0, 1.0));
}

// Màu ánh kim: viền tím xanh -> xanh dương -> xanh ngọc -> xanh lá -> lõi vàng chanh gần trắng;
// phần cũ ngả cam - đỏ - hồng. Thêm dải ánh dầu loang chạy chậm cho óng ánh.
fn iridescent(h0: f32, age: f32, shimmer: f32) -> vec3f {
    let h = clamp(h0 + shimmer * 0.07, 0.0, 1.0);
    var c = mix(vec3f(0.30, 0.15, 0.95), vec3f(0.08, 0.40, 1.0), smoothstep(0.02, 0.14, h));
    c = mix(c, vec3f(0.05, 0.85, 0.95), smoothstep(0.14, 0.28, h));
    c = mix(c, vec3f(0.25, 0.95, 0.45), smoothstep(0.28, 0.45, h));
    c = mix(c, vec3f(0.82, 1.0, 0.22), smoothstep(0.45, 0.72, h));
    c = mix(c, vec3f(1.0, 1.0, 0.85), smoothstep(0.82, 1.0, h) * 0.75);
    let warm = mix(vec3f(1.0, 0.6, 0.12), vec3f(1.0, 0.18, 0.32), smoothstep(0.5, 0.9, age));
    let warm_e = mix(warm, vec3f(0.7, 0.2, 0.9), smoothstep(0.45, 0.1, h));
    return mix(c, warm_e, smoothstep(0.35, 0.8, age));
}

// Ký tự vẽ bằng nét mảnh trong ô (toạ độ 0..1, y hướng xuống). Trả về khoảng cách tới nét.
// Thang đậm nhạt từ rìa vào lõi: '·'  ':'  '+'  '*'  '='  '2'  (và 't' điểm xuyết).
fn glyph(id: u32, q: vec2f) -> f32 {
    var d = 1e3;
    switch id {
        case 0u: { // '·'
            d = length(q - vec2f(0.5, 0.56)) - 0.045;
        }
        case 1u: { // ':'
            d = min(length(q - vec2f(0.5, 0.38)), length(q - vec2f(0.5, 0.7))) - 0.04;
        }
        case 2u: { // '+'
            d = min(sd_seg(q, vec2f(0.26, 0.53), vec2f(0.74, 0.53)), sd_seg(q, vec2f(0.5, 0.3), vec2f(0.5, 0.76)));
        }
        case 3u: { // '*' (sao 6 cánh)
            let c = vec2f(0.5, 0.52);
            d = sd_seg(q, c + vec2f(0.0, -0.21), c + vec2f(0.0, 0.21));
            d = min(d, sd_seg(q, c + vec2f(-0.2, -0.105), c + vec2f(0.2, 0.105)));
            d = min(d, sd_seg(q, c + vec2f(-0.2, 0.105), c + vec2f(0.2, -0.105)));
        }
        case 4u: { // '='
            d = min(sd_seg(q, vec2f(0.23, 0.43), vec2f(0.77, 0.43)), sd_seg(q, vec2f(0.23, 0.63), vec2f(0.77, 0.63)));
        }
        case 5u: { // '2' (đầu tròn)
            let c = vec2f(0.5, 0.36);
            let a = atan2(q.y - c.y, q.x - c.x);       // cung trên: từ trái vòng qua phải
            let arc = abs(length((q - c) / vec2f(0.22, 0.15)) - 1.0) * 0.17;
            d = select(1e3, arc, a < 0.75 && a > -3.0);
            d = min(d, sd_seg(q, c + vec2f(0.22 * cos(0.75), 0.15 * sin(0.75)), vec2f(0.28, 0.78)));
            d = min(d, sd_seg(q, vec2f(0.28, 0.78), vec2f(0.74, 0.78)));
        }
        default: { // 't'
            d = sd_seg(q, vec2f(0.45, 0.2), vec2f(0.45, 0.68));
            d = min(d, sd_seg(q, vec2f(0.45, 0.68), vec2f(0.53, 0.77)));
            d = min(d, sd_seg(q, vec2f(0.53, 0.77), vec2f(0.7, 0.75)));
            d = min(d, sd_seg(q, vec2f(0.28, 0.37), vec2f(0.68, 0.37)));
        }
    }
    return d;
}

@fragment
fn fs(@builtin(position) fp: vec4f) -> @location(0) vec4f {
    let pos = fp.xy;
    let t = u.time;
    let s = img_scale();

    // --- Nền: ảnh nhoè, thở rất nhẹ và lệch theo chuột một chút cho có chiều sâu ---
    let center = u.focus.xy + 0.5 * u.focus.zw;
    let par = select(vec2f(0.0), (u.mouse.xy - center) / u.focus.zw, flag(2u));
    let zoom = 1.025 + 0.01 * sin(t * 0.15);
    let q = (screen_to_img(pos) - 0.5 * IMG) / zoom + 0.5 * IMG - par * 14.0;
    let uv = q / IMG;
    var bg = textureSampleLevel(photo, samp, clamp(uv, vec2f(0.0), vec2f(1.0)), 0.0).rgb;
    // Tăng tương phản nhẹ: tối sâu hơn, sáng trong hơn.
    bg = bg * (1.0 + 0.35 * smoothstep(0.02, 0.25, dot(bg, vec3f(0.3, 0.5, 0.2)))) * 0.95;
    // Ngoài màn hình chính (nhiều màn hình): tối dần về xanh đen.
    let quv = screen_to_img(pos) / IMG;
    let outside = max(max(-quv.x, quv.x - 1.0), max(-quv.y, quv.y - 1.0));
    bg = mix(bg, vec3f(0.002, 0.004, 0.015), smoothstep(0.0, 0.15, outside));
    // Hạt phim mịn.
    let g0 = hash21(floor(pos) + floor(t * 12.0) * 17.3) - 0.5;
    bg *= 1.0 + g0 * 0.1;

    // --- Vệt sáng ánh kim, trong suốt, lấm tấm hạt sáng ---
    let ha = heat_at(pos);
    let h = ha.x;
    let shimmer = sin(dot(screen_to_img(pos), vec2f(0.021, 0.013)) - t * 1.3 + noise(screen_to_img(pos) * 0.02) * 4.0);
    let glow = pow(smoothstep(0.0, 0.85, h + (hash21(pos * 0.37 + fract(t) * 91.0) - 0.5) * 0.1), 1.25);
    let grain = hash21(floor(pos / max(s * 0.9, 1.0)) + floor(t * 24.0) * 13.1);
    // Kiểu "đơn giản": chỗ do chuột tạo ra chỉ một tông xanh. Kiểu "ánh kim": giữ màu cầu vồng.
    let m = ha.z * select(0.0, 1.0, mouse_style() == 1u);
    var tint = mix(iridescent(h, ha.y, shimmer), simple_tint(h), m);
    tint = tint * tint;   // sRGB -> tuyến tính
    // Quầng sáng rộng hắt lên ảnh nền phía sau (như đèn chiếu).
    let halo = smoothstep(0.0, 0.45, h) * (1.0 - glow) * (1.0 - 0.7 * m);
    var col = bg * (1.0 - glow * 0.3) + bg * tint * halo * 2.5;
    col += tint * glow * (0.5 + 0.55 * grain) * 0.85;
    let speck = select(0.0, 1.0, grain > 0.972 - 0.02 * u.idle.y) * smoothstep(0.06, 0.4, h);
    col += vec3f(1.0, 0.97, 0.9) * speck * 0.55;

    // --- Dải ký tự: xếp theo đường đồng mức của vệt sáng (rìa thưa '·' ':', lõi dày '=' '2'),
    //     các dải gợn sóng chạy chậm từ lõi ra rìa, ký tự đổi chỗ thì mờ đi rồi hiện lại ---
    if (h > 0.06) {
        let px = max(s / 1.5, 0.7);
        let cell = vec2f(21.0, 27.0) * s / 1.5;
        let id = floor((pos - u.focus.xy) / cell);
        let cc = u.focus.xy + (id + 0.5) * cell;
        let hc = heat_at(cc).x;
        let edge_j = (hash21(id * 1.7 + 3.0) - 0.5) * 0.14;
        if (hc > 0.14 + edge_j) {
            let f = fract((pos - u.focus.xy) / cell);
            // Gợn đồng mức: dải ký tự trôi ra ngoài theo thời gian.
            let ripple = 0.055 * sin(hc * 24.0 - u.idle.w);   // gõ phím thì gợn nhanh hơn
            // Mỗi hàng chia thành "đoạn" vài ô (như "2222", "===="), mỗi đoạn đổi ký tự theo nhịp riêng.
            let run = floor(id.x / (2.0 + floor(hash21(vec2f(id.y, 2.0)) * 4.0)));
            let ph = u.idle.z + hash21(vec2f(run, id.y)) * 7.0;
            let slot = floor(ph);
            let fade = smoothstep(0.0, 0.18, fract(ph)) * smoothstep(1.0, 0.86, fract(ph)) * 0.45 + 0.55;
            let r = hash21(vec2f(run, id.y) + slot * 3.7);
            let lvl = clamp(hc + ripple + (r - 0.5) * 0.1, 0.0, 1.0);
            var g = 0u;                                             // '·'
            if (lvl > 0.66) { g = select(4u, 5u, r < 0.6); }        // lõi: '2' / '='
            else if (lvl > 0.53) { g = select(3u, 4u, r < 0.4); }   // '*' / '='
            else if (lvl > 0.40) { g = select(2u, 6u, r < 0.1); }   // '+' / 't'
            else if (lvl > 0.28) { g = 1u; }                        // ':'
            // Chừa vài ô trống ở dải giữa cho thoáng, lõi thì kín.
            let skip = hash21(id + slot * 1.3) > mix(0.8, 0.97, smoothstep(0.45, 0.7, lvl));
            if (!skip) {
                let d = glyph(g, f) * cell.x;                       // khoảng cách theo pixel
                let wpx = px * mix(0.7, 1.05, smoothstep(0.3, 0.8, lvl));  // lõi nét đậm hơn
                let ink = smoothstep(wpx + 0.9, wpx - 0.25, d);
                let bloom = exp(-max(d - wpx, 0.0) / (2.6 * px));
                // Tắt chữ ASCII trên vệt: ẩn chữ ở chỗ nhiệt do chuột tạo ra.
                let no_txt = select(ha.z, 0.0, flag(4u));
                let k = smoothstep(0.1 + edge_j, 0.55, hc) * fade * (1.0 - smoothstep(0.3, 0.7, no_txt));
                // Màu: rìa mang màu vệt sáng, càng vào lõi càng trắng sáng.
                let gc = mix(iridescent(hc + 0.25, ha.y * 0.6, shimmer), simple_tint(hc + 0.2), m);
                let c = mix(gc * gc * 1.8, vec3f(0.96, 0.98, 1.0), smoothstep(0.3, 0.75, lvl));
                let bright = mix(0.55, 0.95, smoothstep(0.25, 0.75, lvl));
                col += c * ink * k * bright + gc * gc * bloom * k * 0.16;
            }
        }
    }

    // Tối nhẹ ở các góc.
    let v = (pos - u.focus.xy) / u.focus.zw - 0.5;
    col *= 1.0 - 0.3 * dot(v, v);
    return vec4f(col, 1.0);
}

// Màu gọn cho vệt chuột: xanh dương đậm ở mép -> xanh ngọc -> lõi xanh lá nhạt.
fn simple_tint(h: f32) -> vec3f {
    var c = mix(vec3f(0.08, 0.30, 0.85), vec3f(0.15, 0.80, 0.70), smoothstep(0.08, 0.4, h));
    return mix(c, vec3f(0.75, 1.0, 0.70), smoothstep(0.45, 0.95, h));
}

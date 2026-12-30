// Splash intro: five green music notes and eight pink leaves orbit the centre,
// spiral into the logo, the logo pops, rings ripple out and particles burst.
// Everything is drawn by this one fragment shader over pure black. The waves of
// the logo come from a mask texture rasterised from the official mark; the
// disc, glow, rings, notes, leaves and particles are procedural.

struct Splash {
    res: vec2<f32>,
    time: f32,
    fade: f32,
};

@group(0) @binding(0) var<uniform> u: Splash;
@group(0) @binding(1) var mask_tex: texture_2d<f32>;
@group(0) @binding(2) var mask_sampler: sampler;

const GREEN = vec3<f32>(0.1176, 0.8431, 0.3765);
const PINK = vec3<f32>(1.0, 0.34, 0.56);
const TAU: f32 = 6.2831853;

// Timeline in seconds.
const T_MERGE_START: f32 = 0.95;
const T_MERGE_END: f32 = 1.50;
const T_LOGO_START: f32 = 1.06;
const T_LOGO_SETTLE: f32 = 1.80;
const T_RING_START: f32 = 1.84;
const T_BURST_START: f32 = 1.68;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    var p = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    return vec4<f32>(p[i], 0.0, 1.0);
}

fn rot(a: f32) -> mat2x2<f32> {
    let c = cos(a);
    let s = sin(a);
    return mat2x2<f32>(c, -s, s, c);
}

fn cover(d: f32) -> f32 {
    return clamp(0.5 - d, 0.0, 1.0);
}

fn sd_ellipse(p: vec2<f32>, ab: vec2<f32>) -> f32 {
    let k0 = length(p / ab);
    let k1 = length(p / (ab * ab));
    return k0 * (k0 - 1.0) / max(k1, 0.0001);
}

fn sd_box(p: vec2<f32>, b: vec2<f32>) -> f32 {
    let q = abs(p) - b;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0);
}

fn sd_seg(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 0.00001), 0.0, 1.0);
    return length(pa - ba * h);
}

// A pointer-eared pair of eighth notes, about one unit tall.
fn sd_note(p: vec2<f32>) -> f32 {
    let h1 = sd_ellipse(rot(-0.35) * (p - vec2<f32>(-0.46, 0.40)), vec2<f32>(0.27, 0.20));
    let h2 = sd_ellipse(rot(-0.35) * (p - vec2<f32>(0.24, 0.28)), vec2<f32>(0.27, 0.20));
    let s1 = sd_seg(p, vec2<f32>(-0.235, 0.36), vec2<f32>(-0.235, -0.50)) - 0.068;
    let s2 = sd_seg(p, vec2<f32>(0.465, 0.24), vec2<f32>(0.465, -0.64)) - 0.068;
    let beam = sd_box(rot(-0.197) * (p - vec2<f32>(0.115, -0.57)), vec2<f32>(0.40, 0.095)) - 0.025;
    return min(min(h1, h2), min(min(s1, s2), beam));
}

// A leaf with a short stem and a lighter midrib. Runs along x, about 0.84 half length.
fn sd_leaf(p: vec2<f32>) -> f32 {
    let c = 0.55;
    // Two circles of radius 1 centred at (0, +-c) intersect in a pointed lens.
    let d1 = length(p - vec2<f32>(0.0, c)) - 1.0;
    let d2 = length(p + vec2<f32>(0.0, c)) - 1.0;
    let body = max(d1, d2);
    let stem = sd_seg(p, vec2<f32>(0.68, 0.0), vec2<f32>(1.04, 0.14)) - 0.05;
    return min(body, stem);
}

fn note_pos(i: f32, t: f32, w: f32) -> vec3<f32> {
    // Returns centre (xy), eased merge amount (z).
    let dir = select(-1.0, 1.0, (i32(i) % 2) == 0);
    let base = i * TAU / 5.0 + 0.4;
    let ang = base + dir * (t * 0.82 + 0.32 * sin(t * 1.3 + i));
    let m = smoothstep(T_MERGE_START, T_MERGE_END, t);
    let e = m * m * (3.0 - 2.0 * m);
    let orbit = 0.33 * w + 0.018 * w * sin(t * 1.7 + i * 1.9);
    let rad = mix(orbit, 0.035 * w, e);
    let swirl = ang + dir * e * 1.6;
    return vec3<f32>(sin(swirl) * rad, -cos(swirl) * rad, e);
}

fn leaf_pos(i: f32, t: f32, w: f32) -> vec3<f32> {
    let dir = select(-1.0, 1.0, (i32(i) % 2) == 1);
    let base = i * TAU / 8.0 + 0.15;
    let ang = base - dir * (t * 0.62 + 0.26 * cos(t * 1.1 + i * 1.7));
    let m = smoothstep(T_MERGE_START + 0.04, T_MERGE_END + 0.06, t);
    let e = m * m * (3.0 - 2.0 * m);
    let orbit = 0.375 * w + 0.022 * w * cos(t * 1.5 + i * 2.3);
    let rad = mix(orbit, 0.03 * w, e);
    let swirl = ang + dir * e * 1.9;
    return vec3<f32>(sin(swirl) * rad, -cos(swirl) * rad, e);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @builtin(location(0)) vec4<f32> {
    let w = u.res.x;
    let h = u.res.y;
    let p = pos.xy - vec2<f32>(w * 0.5, h * 0.5);
    let t = u.time;
    let r_logo = 0.15 * w; // logo is 30% of the screen width
    let d0 = length(p);

    // Scene over opaque black.
    var acc = vec3<f32>(0.0);

    // Logo scale and presence.
    var logo_m = smoothstep(T_LOGO_START, T_LOGO_START + 0.16, t);
    var pop = 1.0;
    if (t < T_LOGO_SETTLE) {
        let k = clamp((t - T_LOGO_START) / (T_LOGO_SETTLE - T_LOGO_START), 0.0, 1.0);
        let c1 = 1.70158;
        let c3 = c1 + 1.0;
        let back = 1.0 + c3 * pow(k - 1.0, 3.0) + c1 * pow(k - 1.0, 2.0);
        pop = mix(0.52, 1.0, back);
    }
    let r_cur = r_logo * pop;
    let d_logo = d0 - r_cur;

    // Soft green halo behind everything that belongs to the logo.
    let halo_phase = 0.86 + 0.14 * sin((t - T_LOGO_SETTLE) * 2.1);
    let halo = exp(-max(d_logo, 0.0) / (0.19 * r_logo)) * 0.42 * logo_m * halo_phase;
    let wide = exp(-max(d_logo, 0.0) / (0.62 * r_logo)) * 0.13 * logo_m;
    acc += GREEN * (halo + wide);

    // Orbiting notes and leaves, up to their merge into the logo.
    if (t < T_MERGE_END + 0.08) {
        let fade_in = smoothstep(0.0, 0.32, t);
        let fade_out = 1.0 - smoothstep(T_MERGE_END - 0.30, T_MERGE_END + 0.02, t);

        // 5 green music notes.
        for (var i = 0; i < 5; i = i + 1) {
            let fi = f32(i);
            let np = note_pos(fi, t, w);
            let size = mix(0.050 * w, 0.020 * w, np.z) * (0.86 + 0.16 * sin(fi * 2.3 + 0.7));
            let q = p - np.xy;
            if (dot(q, q) > size * size * 3.4) {
                continue;
            }
            let dir = select(-1.0, 1.0, (i % 2) == 0);
            let qn = rot(dir * (t * 0.75 + fi * 0.6) + 0.15 * fi) * q / size;
            let dn = sd_note(qn) * size;
            let a = cover(dn) * fade_in * fade_out;
            if (a > 0.0) {
                let shade = mix(vec3<f32>(0.055, 0.55, 0.24), vec3<f32>(0.30, 1.0, 0.52), clamp(0.55 - qn.y * 0.35, 0.0, 1.0));
                acc = shade * a + acc * (1.0 - a);
                // bright rim and glow, liquid glass pill look
                let rim = smoothstep(2.2, 0.0, abs(dn)) * 0.55 * a;
                acc += vec3<f32>(0.82, 1.0, 0.86) * rim;
                let glow_n = exp(-max(dn, 0.0) / (size * 0.38)) * 0.32 * fade_in * fade_out;
                acc += GREEN * glow_n;
            }
        }

        // 8 pink leaves.
        for (var i = 0; i < 8; i = i + 1) {
            let fi = f32(i);
            let lp = leaf_pos(fi, t, w);
            let size = mix(0.030 * w, 0.014 * w, lp.z) * (0.88 + 0.20 * sin(fi * 1.9 + 1.3));
            let q = p - lp.xy;
            if (dot(q, q) > size * size * 2.6) {
                continue;
            }
            let dir = select(-1.0, 1.0, (i % 2) == 1);
            let tumble = 0.55 * sin(t * 1.9 + fi * 1.7) + dir * t * 0.5 + fi * 0.9;
            let ql = rot(tumble) * q / size;
            let dl = sd_leaf(ql) * size;
            let a = cover(dl) * fade_in * fade_out;
            if (a > 0.0) {
                let g = clamp(0.5 + 0.45 * ql.y, 0.0, 1.0);
                let shade = mix(vec3<f32>(0.86, 0.16, 0.38), vec3<f32>(1.0, 0.62, 0.78), g);
                acc = shade * a + acc * (1.0 - a);
                let vein = cover(sd_seg(ql, vec2<f32>(-0.5, 0.0), vec2<f32>(0.62, 0.0)) - 0.045) * a;
                acc = mix(acc, vec3<f32>(1.0, 0.80, 0.88), vein * 0.55);
                let rim = smoothstep(2.0, 0.0, abs(dl)) * 0.35 * a;
                acc += vec3<f32>(1.0, 0.84, 0.90) * rim;
                let glow_l = exp(-max(dl, 0.0) / (size * 0.42)) * 0.22 * fade_in * fade_out;
                acc += PINK * glow_l;
            }
        }
    }

    // Pop flash: a quick burst of light as the logo settles.
    if (t > T_LOGO_SETTLE - 0.10 && t < T_LOGO_SETTLE + 0.35) {
        let k = clamp((t - (T_LOGO_SETTLE - 0.10)) / 0.45, 0.0, 1.0);
        let fl = (1.0 - k) * (1.0 - k) * 0.50;
        acc += vec3<f32>(0.55, 1.0, 0.70) * fl * exp(-max(d_logo, 0.0) / (0.35 * r_logo)) * step(0.0, d_logo + 6.0);
    }

    // The logo: green disc with the black waves from the mask.
    if (logo_m > 0.0) {
        let disc = cover(d_logo) * logo_m;
        if (disc > 0.0) {
            let uv = p / (2.0 * r_cur) + vec2<f32>(0.5, 0.5);
            var wave = 0.0;
            if (uv.x > 0.0 && uv.x < 1.0 && uv.y > 0.0 && uv.y < 1.0) {
                wave = textureSampleLevel(mask_tex, mask_sampler, uv, 0.0).x;
            }
            wave = smoothstep(0.30, 0.70, wave);
            // Slight radial shading and a bright rim keep the disc glassy, not flat.
            let shade = 1.0 - 0.10 * clamp(d0 / max(r_cur, 1.0), 0.0, 1.0) + 0.06 * clamp(-p.y / max(r_cur, 1.0), 0.0, 1.0);
            let green = GREEN * shade;
            let wave_col = vec3<f32>(0.012, 0.016, 0.014);
            let logo_col = mix(green, wave_col, wave);
            acc = logo_col * disc + acc * (1.0 - disc);
            let rim = smoothstep(2.4, 0.0, abs(d_logo + 1.2)) * 0.30 * disc;
            acc += vec3<f32>(0.72, 1.0, 0.80) * rim;
            // A faint glossy arc across the top of the disc.
            let arc = smoothstep(0.11, 0.0, abs(d_logo + 0.075 * r_cur)) * clamp(-p.y / max(r_cur, 1.0), 0.0, 1.0);
            acc += vec3<f32>(1.0) * arc * 0.07 * disc * (1.0 - wave);
        }
    }

    // Rings: three fading ripples, then two faint permanent rings like the prototype.
    if (t > T_LOGO_SETTLE) {
        let settled = smoothstep(T_LOGO_SETTLE, T_LOGO_SETTLE + 0.45, t);
        let ring_w = max(1.6, 0.0016 * w);
        for (var j = 0; j < 2; j = j + 1) {
            let rr = r_logo * select(1.30, 1.72, j == 1);
            let dr = abs(d0 - rr) - ring_w * select(0.95, 0.6, j == 1);
            let cover_r = cover(dr) * settled * select(0.26, 0.16, j == 1) * logo_m;
            if (cover_r > 0.0) {
                acc = GREEN * cover_r + acc * (1.0 - cover_r);
            }
        }
        for (var j = 0; j < 3; j = j + 1) {
            let fj = f32(j);
            let st = T_RING_START + fj * 0.15;
            let k = clamp((t - st) / 0.85, 0.0, 1.0);
            if (k <= 0.0 || k >= 1.0) {
                continue;
            }
            let e = 1.0 - (1.0 - k) * (1.0 - k) * (1.0 - k);
            let rr = r_logo * (1.07 + 0.98 * e);
            let th = (0.009 * w) * (1.0 - 0.60 * k);
            let dr = abs(d0 - rr) - th * 0.5;
            if (dr > 1.0) {
                continue;
            }
            let a = (1.0 - smoothstep(0.0, 0.80, k)) * 0.62 * cover(dr);
            acc = GREEN * a + acc * (1.0 - a);
        }
    }

    // Particles bursting out from behind the logo.
    if (t > T_BURST_START && t < T_BURST_START + 1.25) {
        for (var i = 0; i < 24; i = i + 1) {
            let fi = f32(i);
            let start = T_BURST_START + (fi / 24.0) * 0.24;
            let k = clamp((t - start) / 0.84, 0.0, 1.0);
            if (k <= 0.0 || k >= 1.0) {
                continue;
            }
            let ang = fi * 2.399963 + 0.3;
            let reach = r_logo * (0.72 + 0.62 * (0.5 + 0.5 * sin(fi * 5.1 + 0.4)));
            let e = 1.0 - (1.0 - k) * (1.0 - k);
            let rad = r_logo * 0.94 + reach * e;
            let c = vec2<f32>(sin(ang), -cos(ang)) * rad;
            let jitter = fract(sin(fi * 12.9898) * 43758.5453);
            let sz = (0.0042 * w) * (0.45 + 0.85 * jitter) * (1.0 - 0.55 * k);
            let q = p - c;
            if (dot(q, q) > (sz + 2.0) * (sz + 2.0)) {
                continue;
            }
            let dd = length(q) - sz;
            let a = (1.0 - k) * (1.0 - k) * smoothstep(0.0, 0.10, k) * cover(dd);
            let pick = i % 4;
            var pc = GREEN;
            if (pick == 1) {
                pc = PINK;
            } else if (pick == 3) {
                pc = vec3<f32>(0.86, 1.0, 0.90);
            }
            acc = acc + pc * a * 0.95;
            let gl = exp(-max(dd, 0.0) / (sz * 1.4 + 1.0)) * 0.35 * (1.0 - k) * (1.0 - k);
            acc += pc * gl;
        }
    }

    let alpha = clamp(u.fade, 0.0, 1.0);
    return vec4<f32>(acc, alpha);
}

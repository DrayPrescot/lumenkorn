// Entwicklungspipeline auf der GPU – Stufe für Stufe dieselben Formeln wie
// pipeline.rs (CPU). Jede Änderung dort muss hier nachgezogen werden; der Test
// `gpu_matches_cpu` vergleicht beide Wege Pixel für Pixel.
//
// Die festen Zahlen der Formeln (SIG_WHITE, HSL_CENTERS, SHARPEN_GAIN …) sind
// hier nicht definiert: `gpu::shader_source` stellt sie aus pipeline.rs und
// color.rs als WGSL-Konstanten voran.
//
// Bilder liegen als array<vec4<f32>> (RGB + ungenutzt), Helligkeit, Masken und
// Karten als array<f32>. Jeder Durchlauf bekommt eigene Parameter über einen
// dynamischen Offset in den Uniform-Puffer.

struct U {
    w: u32, h: u32, mw: u32, mh: u32,
    dw: u32, dh: u32, radius: u32, flags: u32,
    wb_r: f32, wb_g: f32, wb_b: f32, gain: f32,
    denoise: f32, fx: f32, fy: f32, amount: f32,
    blacks: f32, whites: f32, shadows: f32, highlights: f32,
    contrast: f32, clarity: f32, sat: f32, vib: f32,
    out_w: u32, out_h: u32, rot: u32, flip: u32,
    ow: u32, oh: u32, crop_x: u32, crop_y: u32,
    // Neubelichtung (prep): vorhandenes Licht, Brennweite, Zahl der Lampen;
    // Größe der Oberflächenkarte in mw/mh, der Schattenfelder in dw/dh
    rl_amb: f32, rl_focal: f32, rl_n: u32, dehaze: f32,
    haze: f32, haze_lift: f32, curve_mode: u32, _p3: f32,
    // HSL je Farbbereich (−1…1): [0..2) Farbton, [2..4) Sättigung, [4..6) Luminanz
    hsl: array<vec4<f32>, 6>,
    // Color Grading (pipeline.rs: GradeVals): Tiefen, Mitten, Lichter, Global
    // je Tönung (xyz) und Helligkeit (w); grade_pw = Grenze, Übergangsbreite
    grade: array<vec4<f32>, 4>,
    grade_pw: vec4<f32>,
    // Geraderichten und Perspektive (geometry::Warp::m), je Zeile xyz
    warp: array<vec4<f32>, 3>,
    // Weißabgleich des ganzen Bildes (pipeline::global_white_balance), je Zeile xyz
    wbm: array<vec4<f32>, 3>,
};

const F_RAW: u32 = 1u;
const F_DENOISE: u32 = 2u;
const F_BASE: u32 = 4u;
const F_DETAIL: u32 = 8u;
const F_PACK: u32 = 16u;
const F_WARP: u32 = 32u;
const F_RELIGHT: u32 = 64u;

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read> ina: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> inb: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> outa: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> fa: array<f32>;
@group(0) @binding(5) var<storage, read> fb: array<f32>;
@group(0) @binding(6) var<storage, read> fc: array<f32>;
@group(0) @binding(7) var<storage, read_write> fo: array<f32>;
@group(0) @binding(8) var<storage, read_write> packed: array<u32>;

// --- Hilfsfunktionen (color.rs, pipeline.rs) ----------------------------------

fn luma(c: vec3<f32>) -> f32 {
    return LUMA.x * c.x + LUMA.y * c.y + LUMA.z * c.z;
}

fn srgb_to_linear(v: f32) -> f32 {
    if (v <= 0.04045) {
        return v / 12.92;
    }
    return pow((v + 0.055) / 1.055, 2.4);
}

fn linear_to_srgb(v: f32) -> f32 {
    if (v <= 0.0) {
        return 0.0;
    }
    if (v >= 1.0) {
        return 1.0;
    }
    if (v <= 0.0031308) {
        return v * 12.92;
    }
    return 1.055 * pow(v, 1.0 / 2.4) - 0.055;
}

fn enc3(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(linear_to_srgb(c.x), linear_to_srgb(c.y), linear_to_srgb(c.z));
}

fn sstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = clamp((x - e0) / (e1 - e0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

// Gewicht der Mitteltöne (pipeline.rs: mid_weight)
fn mid_weight(y: f32) -> f32 {
    let v = clamp(y, 0.0, 1.0);
    return MID_WEIGHT_K * v * (1.0 - v);
}

fn fit_gamut(c: vec3<f32>, y_in: f32) -> vec3<f32> {
    let y = clamp(y_in, 0.0, 1.0);
    let mx = max(c.x, max(c.y, c.z));
    let mn = min(c.x, min(c.y, c.z));
    var k = 1.0;
    if (mx > 1.0 && mx > y) {
        k = min(k, (1.0 - y) / (mx - y));
    }
    if (mn < 0.0 && mn < y) {
        k = min(k, y / (y - mn));
    }
    var o = c;
    if (k < 1.0) {
        o = vec3<f32>(y) + (c - vec3<f32>(y)) * k;
    }
    return clamp(o, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn apply_luma(c: vec3<f32>, y_old: f32, y_new: f32) -> vec3<f32> {
    var o: vec3<f32>;
    if (y_old > APPLY_LUMA_EPS) {
        o = c * (y_new / y_old);
    } else {
        o = c + vec3<f32>(y_new);
    }
    return fit_gamut(o, y_new);
}

fn s_curve(v: f32, amount: f32) -> f32 {
    if (amount == 0.0) {
        return v;
    }
    var tgt: f32;
    if (amount > 0.0) {
        tgt = v * v * (3.0 - 2.0 * v);
    } else {
        tgt = 0.5 - sin(asin(1.0 - 2.0 * v) / 3.0);
    }
    return v + (tgt - v) * min(abs(amount), 1.0) * CONTRAST_MIX;
}

// Tonwertabbildung für RAWs: sigmoid nach darktable (pipeline.rs: raw_tone,
// dt/sigmoid.rs) in Rec.2020, Ein- und Ausgabe lineares sRGB.
fn sig_curve(v: f32) -> f32 {
    let film = pow(SIG_FOG + max(v, 0.0), SIG_FILM_POWER);
    let paper = SIG_WHITE * pow(film / (SIG_PAPER_EXP + film), SIG_PAPER_POWER);
    if (paper != paper) {
        return SIG_WHITE;
    }
    return paper;
}

// Werte für die Kanäle o.x (min), o.y (mid), o.z (max) einsetzen. Ohne
// Schreiben mit dynamischem Index (`r[o.x] = …`) – das lehnt der ältere
// DirectX-Shadercompiler FXC ab („not natively addressable“).
fn by_order(o: vec3<u32>, vmin: f32, vmid: f32, vmax: f32) -> vec3<f32> {
    let k = vec3<u32>(0u, 1u, 2u);
    let mid_or_max = select(vec3<f32>(vmax), vec3<f32>(vmid), k == vec3<u32>(o.y));
    return select(mid_or_max, vec3<f32>(vmin), k == vec3<u32>(o.x));
}

fn raw_tone(c_in: vec3<f32>) -> vec3<f32> {
    var p = vec3<f32>(dot(TO2020_0, c_in), dot(TO2020_1, c_in), dot(TO2020_2, c_in));
    // Negative Werte entsättigen (_desaturate_negative_values)
    let avg = max((p.x + p.y + p.z) / 3.0, 0.0);
    let mn = min(p.x, min(p.y, p.z));
    var f = 1.0;
    if (mn < 0.0) {
        f = -avg / (mn - avg);
    }
    p = vec3<f32>(avg) + f * (p - vec3<f32>(avg));
    let pc = vec3<f32>(sig_curve(p.x), sig_curve(p.y), sig_curve(p.z));
    // Reihenfolge der Kanäle (_pixel_channel_order): min, mid, max
    var o = vec3<u32>(2u, 1u, 0u);
    if (p.x >= p.y) {
        if (p.y > p.z) {
            o = vec3<u32>(2u, 1u, 0u);
        } else if (p.z > p.x) {
            o = vec3<u32>(1u, 0u, 2u);
        } else if (p.z > p.y) {
            o = vec3<u32>(1u, 2u, 0u);
        }
    } else if (p.x >= p.z) {
        o = vec3<u32>(2u, 0u, 1u);
    } else if (p.z > p.y) {
        o = vec3<u32>(0u, 1u, 2u);
    } else {
        o = vec3<u32>(0u, 2u, 1u);
    }
    // Farbton und Energie erhalten (_preserve_hue_and_energy)
    let h = SIG_HUE;
    let chroma = p[o.z] - p[o.x];
    var midscale = 0.0;
    if (chroma != 0.0) {
        midscale = (p[o.y] - p[o.x]) / chroma;
    }
    let full_hue = pc[o.x] + (pc[o.z] - pc[o.x]) * midscale;
    let naive_mid = (1.0 - h) * pc[o.y] + h * full_hue;
    let energy = pc.x + pc.y + pc.z;
    let naive_energy = pc[o.x] + naive_mid + pc[o.z];
    let mm = p[o.x] + p[o.y];
    var blend = 0.0;
    if (mm != 0.0) {
        blend = 2.0 * p[o.x] / mm;
    }
    let etarget = blend * energy + (1.0 - blend) * naive_energy;
    var r: vec3<f32>;
    if (naive_mid <= pc[o.y]) {
        let cm = ((1.0 - h) * pc[o.y] + h * (midscale * pc[o.z] + (1.0 - midscale) * (etarget - pc[o.z])))
            / (1.0 + h * (1.0 - midscale));
        r = by_order(o, etarget - pc[o.z] - cm, cm, pc[o.z]);
    } else {
        let cm = ((1.0 - h) * pc[o.y] + h * (pc[o.x] * (1.0 - midscale) + midscale * (etarget - pc[o.x])))
            / (1.0 + h * midscale);
        r = by_order(o, pc[o.x], cm, etarget - pc[o.x] - cm);
    }
    return vec3<f32>(dot(TOSRGB_0, r), dot(TOSRGB_1, r), dot(TOSRGB_2, r));
}

fn soft_clip(v: f32) -> f32 {
    let k = SOFT_CLIP_KNEE;
    if (v <= k) {
        return max(v, 0.0);
    }
    return k + (1.0 - k) * (1.0 - exp(-(v - k) / (1.0 - k)));
}

// Bilineare Abtastung einer Helligkeitskarte (local.rs: LumaMap::sample).
fn sample_map(which: u32, mw: u32, mh: u32, x: u32, y: u32) -> f32 {
    let sx = f32(mw) / f32(u.w);
    let sy = f32(mh) / f32(u.h);
    let fx = clamp((f32(x) + 0.5) * sx - 0.5, 0.0, f32(mw - 1u));
    let fy = clamp((f32(y) + 0.5) * sy - 0.5, 0.0, f32(mh - 1u));
    let x0 = u32(fx);
    let y0 = u32(fy);
    let x1 = min(x0 + 1u, mw - 1u);
    let y1 = min(y0 + 1u, mh - 1u);
    let tx = fx - f32(x0);
    let ty = fy - f32(y0);
    var a: f32; var b: f32; var c: f32; var d: f32;
    if (which == 0u) {
        a = fb[y0 * mw + x0]; b = fb[y0 * mw + x1]; c = fb[y1 * mw + x0]; d = fb[y1 * mw + x1];
    } else {
        a = fc[y0 * mw + x0]; b = fc[y0 * mw + x1]; c = fc[y1 * mw + x0]; d = fc[y1 * mw + x1];
    }
    let top = a + (b - a) * tx;
    let bot = c + (d - c) * tx;
    return top + (bot - top) * ty;
}

// --- Durchläufe ---------------------------------------------------------------

// Entrauschen einmischen, Weißabgleich, Belichtung, Basiskurve, sRGB-Kodierung.
// ina = Quelle (linear), inb = entrauschte Fassung, outa = Arbeitsbild
// --- Neubelichtung (relight.rs) ------------------------------------------------
// fa = Oberflächenkarte (je Texel: Normale oktaedrisch xy, Entfernung, Ausgleich),
// fb = Lampen (je LIGHT_FLOATS: Lage xyz, Abstand² zum Ziel, Farbe rgb, Weichheit)

fn oct_decode(e: vec2<f32>) -> vec3<f32> {
    var v = vec3<f32>(e.x, e.y, 1.0 - abs(e.x) - abs(e.y));
    if (v.z < 0.0) {
        let x = v.x;
        let y = v.y;
        v.x = (1.0 - abs(y)) * select(-1.0, 1.0, x >= 0.0);
        v.y = (1.0 - abs(x)) * select(-1.0, 1.0, y >= 0.0);
    }
    let l = max(sqrt(v.x * v.x + v.y * v.y + v.z * v.z), 1e-12);
    return vec3<f32>(v.x / l, v.y / l, -v.z / l);
}

fn geo_texel(i: u32) -> vec4<f32> {
    let o = 4u * i;
    return vec4<f32>(fa[o], fa[o + 1u], fa[o + 2u], fa[o + 3u]);
}

fn geo_sample(su: f32, sv: f32) -> vec4<f32> {
    let w = u.mw;
    let h = u.mh;
    let fx = clamp(su * f32(w) - 0.5, 0.0, f32(w - 1u));
    let fy = clamp(sv * f32(h) - 0.5, 0.0, f32(h - 1u));
    let x0 = u32(fx);
    let y0 = u32(fy);
    let x1 = min(x0 + 1u, w - 1u);
    let y1 = min(y0 + 1u, h - 1u);
    let tx = fx - f32(x0);
    let ty = fy - f32(y0);
    let a = geo_texel(y0 * w + x0);
    let b = geo_texel(y0 * w + x1);
    let c = geo_texel(y1 * w + x0);
    let d = geo_texel(y1 * w + x1);
    let top = a + (b - a) * tx;
    let bottom = c + (d - c) * tx;
    return top + (bottom - top) * ty;
}

// Schattenfeld `slot` (fc, je dw×dh) bilinear wie relight::shadows::sample
fn shadow_sample(slot: u32, su: f32, sv: f32) -> f32 {
    let w = u.dw;
    let h = u.dh;
    let o = slot * w * h;
    let fx = clamp(su * f32(w) - 0.5, 0.0, f32(w - 1u));
    let fy = clamp(sv * f32(h) - 0.5, 0.0, f32(h - 1u));
    let x0 = u32(fx);
    let y0 = u32(fy);
    let x1 = min(x0 + 1u, w - 1u);
    let y1 = min(y0 + 1u, h - 1u);
    let tx = fx - f32(x0);
    let ty = fy - f32(y0);
    let a = fc[o + y0 * w + x0];
    let b = fc[o + y0 * w + x1];
    let c = fc[o + y1 * w + x0];
    let d = fc[o + y1 * w + x1];
    let top = a + (b - a) * tx;
    let bottom = c + (d - c) * tx;
    return top + (bottom - top) * ty;
}

fn relight_gain(x: u32, y: u32) -> vec3<f32> {
    let su = (f32(x) + 0.5) / f32(u.w);
    let sv = (f32(y) + 0.5) / f32(u.h);
    let t = geo_sample(su, sv);
    let n = oct_decode(t.xy);
    let long = f32(max(u.w, u.h));
    let p = vec3<f32>(
        (su - 0.5) * (f32(u.w) / long) / u.rl_focal * t.z,
        (sv - 0.5) * (f32(u.h) / long) / u.rl_focal * t.z,
        t.z,
    );
    var e = vec3<f32>(0.0);
    for (var k = 0u; k < u.rl_n; k++) {
        let o = k * LIGHT_FLOATS;
        let d = vec3<f32>(fb[o], fb[o + 1u], fb[o + 2u]) - p;
        let d2 = max(d.x * d.x + d.y * d.y + d.z * d.z, 1e-6);
        let ndl = (n.x * d.x + n.y * d.y + n.z * d.z) / sqrt(d2);
        let wrap = fb[o + 7u];
        var kk = clamp((ndl + wrap) / (1.0 + wrap), 0.0, 1.0) * min(fb[o + 3u] / d2, FALLOFF_MAX);
        let slot = fb[o + 8u];
        if (slot >= 0.0) {
            kk = kk * shadow_sample(u32(slot), su, sv);
        }
        e = e + vec3<f32>(fb[o + 4u], fb[o + 5u], fb[o + 6u]) * kk;
    }
    return vec3<f32>(u.rl_amb) + t.w * e;
}

@compute @workgroup_size(16, 16)
fn prep(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.w || id.y >= u.h) { return; }
    let i = id.y * u.w + id.x;
    var c = ina[i].xyz;
    if ((u.flags & F_DENOISE) != 0u) {
        c = c + (inb[i].xyz - c) * u.denoise;
    }
    c = vec3<f32>(dot(u.wbm[0].xyz, c), dot(u.wbm[1].xyz, c), dot(u.wbm[2].xyz, c)) * u.gain;
    if ((u.flags & F_RELIGHT) != 0u) {
        c = c * relight_gain(id.x, id.y);
    }
    if ((u.flags & F_RAW) != 0u) {
        c = raw_tone(c);
    } else {
        c = min(c, vec3<f32>(1.0));
    }
    outa[i] = vec4<f32>(enc3(c), 1.0);
}

// ina = Bild, fo = Helligkeit
@compute @workgroup_size(16, 16)
fn luma_pass(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.w || id.y >= u.h) { return; }
    let i = id.y * u.w + id.x;
    fo[i] = luma(ina[i].xyz);
}

// Flächenmittel der Helligkeit (fa, w×h) auf die Kartengröße (fo, mw×mh).
@compute @workgroup_size(16, 16)
fn map_down(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.mw || id.y >= u.mh) { return; }
    let x0 = u32(f32(id.x) * u.fx);
    let x1 = clamp(u32(f32(id.x + 1u) * u.fx), x0 + 1u, u.w);
    let y0 = u32(f32(id.y) * u.fy);
    let y1 = clamp(u32(f32(id.y + 1u) * u.fy), y0 + 1u, u.h);
    var s = 0.0;
    for (var y = y0; y < y1; y++) {
        var row = 0.0;
        for (var x = x0; x < x1; x++) {
            row += fa[y * u.w + x];
        }
        s += row;
    }
    fo[id.y * u.mw + id.x] = s / f32((x1 - x0) * (y1 - y0));
}

// Kastenfilter waagerecht: eine Zeile pro Thread (fa → fo, Größe mw×mh)
@compute @workgroup_size(64)
fn blur_h(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.mh) { return; }
    let row = id.x * u.mw;
    let r = i32(u.radius);
    let n = f32(2 * r + 1);
    let last = i32(u.mw) - 1;
    var acc = 0.0;
    for (var k = -r; k <= r; k++) {
        acc += fa[row + u32(clamp(k, 0, last))];
    }
    for (var x = 0; x <= last; x++) {
        fo[row + u32(x)] = acc / n;
        acc += fa[row + u32(clamp(x + r + 1, 0, last))] - fa[row + u32(clamp(x - r, 0, last))];
    }
}

// Kastenfilter senkrecht: eine Spalte pro Thread
@compute @workgroup_size(64)
fn blur_v(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.mw) { return; }
    let col = id.x;
    let r = i32(u.radius);
    let n = f32(2 * r + 1);
    let last = i32(u.mh) - 1;
    var acc = 0.0;
    for (var k = -r; k <= r; k++) {
        acc += fa[u32(clamp(k, 0, last)) * u.mw + col];
    }
    for (var y = 0; y <= last; y++) {
        fo[u32(y) * u.mw + col] = acc / n;
        acc += fa[u32(clamp(y + r + 1, 0, last)) * u.mw + col]
             - fa[u32(clamp(y - r, 0, last)) * u.mw + col];
    }
}

// Color Grading (pipeline.rs: grade_px), in place
@compute @workgroup_size(16, 16)
fn grade(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.w || id.y >= u.h) { return; }
    let i = id.y * u.w + id.x;
    let c = outa[i].xyz;
    let y = luma(c);
    let p = u.grade_pw.x;
    let wd = u.grade_pw.y;
    let ws = 1.0 - sstep(p - wd, p, y);
    let wh = sstep(p, p + wd, y);
    let wm = max(1.0 - ws - wh, 0.0);
    let ws4 = array<f32, 4>(ws, wm, wh, 1.0);
    var o = c;
    var yn = y;
    for (var k = 0u; k < 4u; k++) {
        let v = u.grade[k];
        o += ws4[k] * (v.xyz + vec3<f32>(v.w));
        yn += ws4[k] * v.w;
    }
    outa[i] = vec4<f32>(fit_gamut(o, yn), 1.0);
}

// Gradationskurve (curve.rs: curve_px), in place. fa = Tabelle: RGB, Rot,
// Grün, Blau je CURVE_LUT Werte; u.curve_mode = Modus der RGB-Kurve
fn curve_at(k: u32, v: f32) -> f32 {
    let t = clamp(v, 0.0, 1.0) * f32(CURVE_LUT - 1u);
    let i = min(u32(t), CURVE_LUT - 2u);
    let f = t - f32(i);
    let a = fa[k * CURVE_LUT + i];
    let b = fa[k * CURVE_LUT + i + 1u];
    return a + (b - a) * f;
}

@compute @workgroup_size(16, 16)
fn curve(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.w || id.y >= u.h) { return; }
    let i = id.y * u.w + id.x;
    var c = outa[i].xyz;
    if (u.curve_mode == CURVE_PRESERVE) {
        let y = luma(c);
        c = apply_luma(c, y, curve_at(0u, y));
    } else if (u.curve_mode == CURVE_EACH) {
        c = vec3<f32>(curve_at(0u, c.x), curve_at(0u, c.y), curve_at(0u, c.z));
    }
    outa[i] = vec4<f32>(curve_at(1u, c.x), curve_at(2u, c.y), curve_at(3u, c.z), outa[i].w);
}

// Schwarzweiß (pipeline.rs: monochrome), in place
@compute @workgroup_size(16, 16)
fn mono(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.w || id.y >= u.h) { return; }
    let i = id.y * u.w + id.x;
    let y = luma(outa[i].xyz);
    outa[i] = vec4<f32>(y, y, y, outa[i].w);
}

// Dunkelkanal (kleinster Farbanteil): ina = Bild, fo = Wert je Pixel
@compute @workgroup_size(16, 16)
fn dark_pass(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.w || id.y >= u.h) { return; }
    let i = id.y * u.w + id.x;
    let c = ina[i].xyz;
    fo[i] = min(c.x, min(c.y, c.z));
}

// Dehaze (pipeline.rs: dehaze/dehaze_px), in place: outa = Bild,
// fa = Dunkelkanal je Pixel, fb = weichgezeichneter Dunkelkanal (mw×mh)
@compute @workgroup_size(16, 16)
fn dehaze_pass(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.w || id.y >= u.h) { return; }
    let i = id.y * u.w + id.x;
    let c = outa[i].xyz;
    let a = u.haze;
    if (u.dehaze < 0.0) {
        outa[i] = vec4<f32>(c + (vec3<f32>(a) - c) * (-u.dehaze * HAZE_ADD), 1.0);
        return;
    }
    let d = min(fa[i], sample_map(0u, u.mw, u.mh, id.x, id.y));
    let t = max(1.0 - u.dehaze * DEHAZE_GAIN * d / a, DEHAZE_MIN_T);
    let y = luma(c);
    var yn = (y - a) / t + a;
    yn = yn + u.haze_lift * mid_weight(yn);
    let k = pow(t, -DEHAZE_CHROMA);
    outa[i] = vec4<f32>(fit_gamut(vec3<f32>(yn) + (c - vec3<f32>(y)) * k, yn), 1.0);
}

// Tonwerte: outa = Bild (in place), fa = Helligkeit, fb = grobe Karte (mw×mh),
// fc = feine Karte (dw×dh)
@compute @workgroup_size(16, 16)
fn tone(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.w || id.y >= u.h) { return; }
    let i = id.y * u.w + id.x;
    let y0 = fa[i];
    var v = y0;
    if ((u.flags & F_BASE) != 0u) {
        let b = sample_map(0u, u.mw, u.mh, id.x, id.y);
        if (u.shadows != 0.0) {
            let ws = 1.0 - sstep(SHADOW_RANGE.x, SHADOW_RANGE.y, b);
            v *= exp(u.shadows * SHADOW_HIGHLIGHT_GAIN * ws * max(1.0 - v, 0.0));
        }
        if (u.highlights != 0.0) {
            let wh = sstep(HIGHLIGHT_RANGE.x, HIGHLIGHT_RANGE.y, b);
            v = 1.0 - (1.0 - v) * exp(-u.highlights * SHADOW_HIGHLIGHT_GAIN * wh * max(v, 0.0));
        }
    }
    // Weiß und Schwarz (pipeline.rs: tone_ends); u.whites/u.blacks = Reglerwerte
    if (u.whites != 0.0) {
        let w = sstep(WHITES_RANGE.x, WHITES_RANGE.y, v);
        v += u.whites * WHITES_GAIN * w * w;
    }
    if (u.blacks != 0.0) {
        let s = 1.0 - sstep(BLACKS_RANGE.x, BLACKS_RANGE.y, v);
        v += u.blacks * BLACKS_GAIN * s * s;
    }
    v = s_curve(clamp(v, 0.0, 1.0), u.contrast);
    if ((u.flags & F_DETAIL) != 0u) {
        let d = sample_map(1u, u.dw, u.dh, id.x, id.y);
        let mid = MID_WEIGHT_K * v * (1.0 - v);
        v += u.clarity * CLARITY_GAIN * (y0 - d) * mid;
    }
    outa[i] = vec4<f32>(apply_luma(outa[i].xyz, y0, clamp(v, 0.0, 1.0)), 1.0);
}

// Dynamik und Sättigung, in place
@compute @workgroup_size(16, 16)
fn color(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.w || id.y >= u.h) { return; }
    let i = id.y * u.w + id.x;
    let p = outa[i].xyz;
    let y = luma(p);
    let chroma = max(p.x, max(p.y, p.z)) - min(p.x, min(p.y, p.z));
    let skin = 1.0 - SKIN_PROTECT * sstep(0.0, SKIN_EDGE, min(p.x - p.y, p.y - p.z));
    var vk = 1.0;
    if (u.vib > 0.0) {
        vk = skin;
    }
    let f = 1.0 + u.sat + u.vib * (1.0 - chroma) * (1.0 - chroma) * vk;
    outa[i] = vec4<f32>(fit_gamut(vec3<f32>(y) + (p - vec3<f32>(y)) * f, y), 1.0);
}

// --- HSL (color.rs: oklab, oklab_to_linear, hsl_weights, hsl_pixel) ---------

fn oklab(c: vec3<f32>) -> vec3<f32> {
    let r = max(c.x, 0.0);
    let g = max(c.y, 0.0);
    let b = max(c.z, 0.0);
    let l = pow(OKLAB_LIN_TO_LMS[0].x * r + OKLAB_LIN_TO_LMS[0].y * g + OKLAB_LIN_TO_LMS[0].z * b, 1.0 / 3.0);
    let m = pow(OKLAB_LIN_TO_LMS[1].x * r + OKLAB_LIN_TO_LMS[1].y * g + OKLAB_LIN_TO_LMS[1].z * b, 1.0 / 3.0);
    let s = pow(OKLAB_LIN_TO_LMS[2].x * r + OKLAB_LIN_TO_LMS[2].y * g + OKLAB_LIN_TO_LMS[2].z * b, 1.0 / 3.0);
    return vec3<f32>(
        OKLAB_LMS_TO_LAB[0].x * l + OKLAB_LMS_TO_LAB[0].y * m + OKLAB_LMS_TO_LAB[0].z * s,
        OKLAB_LMS_TO_LAB[1].x * l + OKLAB_LMS_TO_LAB[1].y * m + OKLAB_LMS_TO_LAB[1].z * s,
        OKLAB_LMS_TO_LAB[2].x * l + OKLAB_LMS_TO_LAB[2].y * m + OKLAB_LMS_TO_LAB[2].z * s,
    );
}

fn oklab_to_linear(c: vec3<f32>) -> vec3<f32> {
    let l0 = c.x + OKLAB_LAB_TO_LMS[0].x * c.y + OKLAB_LAB_TO_LMS[0].y * c.z;
    let m0 = c.x + OKLAB_LAB_TO_LMS[1].x * c.y + OKLAB_LAB_TO_LMS[1].y * c.z;
    let s0 = c.x + OKLAB_LAB_TO_LMS[2].x * c.y + OKLAB_LAB_TO_LMS[2].y * c.z;
    let l = l0 * l0 * l0;
    let m = m0 * m0 * m0;
    let s = s0 * s0 * s0;
    return vec3<f32>(
        OKLAB_LMS_TO_LIN[0].x * l + OKLAB_LMS_TO_LIN[0].y * m + OKLAB_LMS_TO_LIN[0].z * s,
        OKLAB_LMS_TO_LIN[1].x * l + OKLAB_LMS_TO_LIN[1].y * m + OKLAB_LMS_TO_LIN[1].z * s,
        OKLAB_LMS_TO_LIN[2].x * l + OKLAB_LMS_TO_LIN[2].y * m + OKLAB_LMS_TO_LIN[2].z * s,
    );
}

fn hsl_band(k: u32, i: u32) -> f32 {
    // k: 0 Farbton, 1 Sättigung, 2 Luminanz
    return u.hsl[k * 2u + i / 4u][i % 4u];
}

@compute @workgroup_size(16, 16)
fn hsl(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.w || id.y >= u.h) { return; }
    let idx = id.y * u.w + id.x;
    let p = clamp(outa[idx].xyz, vec3<f32>(0.0), vec3<f32>(1.0));
    let lab = oklab(vec3<f32>(srgb_to_linear(p.x), srgb_to_linear(p.y), srgb_to_linear(p.z)));
    let c = sqrt(lab.y * lab.y + lab.z * lab.z);
    if (c < HSL_MIN_CHROMA) { return; }
    let hue = degrees(atan2(lab.z, lab.y));
    var h = hue - floor(hue / 360.0) * 360.0;
    var dh = 0.0;
    var ds = 0.0;
    var dl = 0.0;
    for (var i = 0u; i < 8u; i = i + 1u) {
        let a = HSL_CENTERS[i];
        let j = (i + 1u) % 8u;
        var b = HSL_CENTERS[j];
        if (b <= a) { b = b + 360.0; }
        var x = h;
        if (x < a) { x = x + 360.0; }
        if (x >= a && x < b) {
            let t = (x - a) / (b - a);
            dh = (1.0 - t) * hsl_band(0u, i) + t * hsl_band(0u, j);
            ds = (1.0 - t) * hsl_band(1u, i) + t * hsl_band(1u, j);
            dl = (1.0 - t) * hsl_band(2u, i) + t * hsl_band(2u, j);
            break;
        }
    }
    let g = sstep(0.0, HSL_GRAY_EDGE, c);
    let h2 = radians(hue + dh * HSL_HUE_RANGE * g);
    let c2 = c * max(1.0 + ds, 0.0);
    let l2 = lab.x * (1.0 + dl * HSL_LUM_RANGE * g);
    let o = clamp(oklab_to_linear(vec3<f32>(l2, c2 * cos(h2), c2 * sin(h2))), vec3<f32>(0.0), vec3<f32>(1.0));
    outa[idx] = vec4<f32>(enc3(o), 1.0);
}

// Belichtung/Weißabgleich einer Maskenebene (auf sRGB-kodiertem Bild), in place
@compute @workgroup_size(16, 16)
fn local_wb(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.w || id.y >= u.h) { return; }
    let i = id.y * u.w + id.x;
    let p = outa[i].xyz;
    let wb = vec3<f32>(u.wb_r, u.wb_g, u.wb_b);
    let lin = vec3<f32>(
        soft_clip(srgb_to_linear(p.x) * wb.x * u.gain),
        soft_clip(srgb_to_linear(p.y) * wb.y * u.gain),
        soft_clip(srgb_to_linear(p.z) * wb.z * u.gain),
    );
    outa[i] = vec4<f32>(fit_gamut(enc3(lin), linear_to_srgb(luma(lin))), 1.0);
}

// Maskenebene einblenden: outa = Bild, ina = Ebene, fa = Deckkraft
@compute @workgroup_size(16, 16)
fn blend(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.w || id.y >= u.h) { return; }
    let i = id.y * u.w + id.x;
    let a = fa[i];
    if (a > 0.0) {
        let o = outa[i].xyz;
        outa[i] = vec4<f32>(o + (ina[i].xyz - o) * a, 1.0);
    }
}

// Unscharf maskieren: ina = Bild, fa = Helligkeit, outa = Ergebnis
@compute @workgroup_size(16, 16)
fn sharpen(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.w || id.y >= u.h) { return; }
    let x = i32(id.x);
    let y = i32(id.y);
    let mx = i32(u.w) - 1;
    let my = i32(u.h) - 1;
    let xm = clamp(x - 1, 0, mx);
    let xp = clamp(x + 1, 0, mx);
    let ym = clamp(y - 1, 0, my);
    let yp = clamp(y + 1, 0, my);
    let w = u32(u.w);
    let c = fa[u32(y) * w + u32(x)];
    let blur = (4.0 * c
        + 2.0 * (fa[u32(y) * w + u32(xm)] + fa[u32(y) * w + u32(xp)]
               + fa[u32(ym) * w + u32(x)] + fa[u32(yp) * w + u32(x)])
        + fa[u32(ym) * w + u32(xm)] + fa[u32(ym) * w + u32(xp)]
        + fa[u32(yp) * w + u32(xm)] + fa[u32(yp) * w + u32(xp)]) / 16.0;
    var d = c - blur;
    if (abs(d) < SHARPEN_THRESHOLD) {
        d = 0.0;
    }
    let delta = u.amount * SHARPEN_GAIN * d;
    let i = id.y * u.w + id.x;
    outa[i] = vec4<f32>(fit_gamut(ina[i].xyz + vec3<f32>(delta), c + delta), 1.0);
}

// Maske rot überlagern: outa = Bild, fa = Deckkraft
@compute @workgroup_size(16, 16)
fn overlay(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.w || id.y >= u.h) { return; }
    let i = id.y * u.w + id.x;
    let k = fa[i] * OVERLAY_OPACITY;
    let p = outa[i].xyz;
    outa[i] = vec4<f32>(p + (OVERLAY_COLOR - p) * k, 1.0);
}

// Pixel des gedrehten und gespiegelten Bildes (Größe ow×oh) aus dem
// Arbeitsbild (w×h) holen – wie rotate_quarters und danach flip_h.
fn oriented(xo_in: u32, yo: u32) -> vec3<f32> {
    var xo = xo_in;
    if (u.flip != 0u) {
        xo = u.ow - 1u - xo;
    }
    var sx = xo;
    var sy = yo;
    switch (u.rot) {
        case 1u: { sx = yo; sy = u.h - 1u - xo; }
        case 2u: { sx = u.w - 1u - xo; sy = u.h - 1u - yo; }
        case 3u: { sx = u.w - 1u - yo; sy = xo; }
        default: {}
    }
    return ina[sy * u.w + sx].xyz;
}

// Catmull-Rom-Gewichte (geometry::cubic_weights) für die Nachbarn −1, 0, 1, 2
fn cubic_w(t: f32) -> vec4<f32> {
    return vec4<f32>(
        ((-0.5 * t + 1.0) * t - 0.5) * t,
        (1.5 * t - 2.5) * t * t + 1.0,
        ((-1.5 * t + 2.0) * t + 0.5) * t,
        (0.5 * t - 0.5) * t * t,
    );
}

fn clampi(v: i32, hi: u32) -> u32 {
    return u32(clamp(v, 0, i32(hi) - 1));
}

// Bikubisch abtasten im gedrehten Bild (ow×oh), begrenzt auf die vier nächsten
// Pixel – wie geometry::bicubic
fn bicubic(sx: f32, sy: f32) -> vec3<f32> {
    let x0 = i32(sx);
    let y0 = i32(sy);
    let wx = cubic_w(sx - f32(x0));
    let wy = cubic_w(sy - f32(y0));
    var out = vec3<f32>(0.0);
    for (var j = 0; j < 4; j = j + 1) {
        var row = vec3<f32>(0.0);
        let yy = clampi(y0 + j - 1, u.oh);
        for (var i = 0; i < 4; i = i + 1) {
            row = row + wx[i] * oriented(clampi(x0 + i - 1, u.ow), yy);
        }
        out = out + wy[j] * row;
    }
    let a = oriented(clampi(x0, u.ow), clampi(y0, u.oh));
    let b = oriented(clampi(x0 + 1, u.ow), clampi(y0, u.oh));
    let c = oriented(clampi(x0, u.ow), clampi(y0 + 1, u.oh));
    let d = oriented(clampi(x0 + 1, u.ow), clampi(y0 + 1, u.oh));
    return clamp(out, min(min(a, b), min(c, d)), max(max(a, b), max(c, d)));
}

// Geometrie: drehen, spiegeln, gerade richten, Perspektive, zuschneiden. ina = Bild,
// Ausgabe nach outa (Float) oder packed (RGBA8).
@compute @workgroup_size(16, 16)
fn geom(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= u.out_w || id.y >= u.out_h) { return; }
    let px = id.x + u.crop_x;
    let py = id.y + u.crop_y;
    var c: vec3<f32>;
    if ((u.flags & F_WARP) != 0u) {
        // wie geometry::warp
        let qx = f32(px) + 0.5;
        let qy = f32(py) + 0.5;
        let m0 = u.warp[0];
        let m1 = u.warp[1];
        let m2 = u.warp[2];
        let z = m2.x * qx + m2.y * qy + m2.z;
        let sx = clamp((m0.x * qx + m0.y * qy + m0.z) / z - 0.5, 0.0, f32(u.ow - 1u));
        let sy = clamp((m1.x * qx + m1.y * qy + m1.z) / z - 0.5, 0.0, f32(u.oh - 1u));
        c = bicubic(sx, sy);
    } else {
        c = oriented(px, py);
    }
    let o = id.y * u.out_w + id.x;
    if ((u.flags & F_PACK) != 0u) {
        let q = vec3<u32>(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)) * 255.0 + vec3<f32>(0.5));
        packed[o] = q.x | (q.y << 8u) | (q.z << 16u) | (255u << 24u);
    } else {
        outa[o] = vec4<f32>(c, 1.0);
    }
}

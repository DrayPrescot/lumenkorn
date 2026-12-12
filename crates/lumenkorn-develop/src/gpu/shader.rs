//! WGSL-Shader-Quelltext und geteilte Flag-Konstanten für die GPU-Pipeline.
//!
//! Alle Zahlenkonstanten aus `pipeline.rs`, `color.rs`, `curve.rs`,
//! `relight` und den Bitflags (`F_*`) werden hier einmalig als WGSL-Kopf
//! vor `pipeline.wgsl` gestellt, damit CPU und GPU nicht auseinanderlaufen.

pub(super) const F_RAW: u32 = 1;
pub(super) const F_DENOISE: u32 = 2;
pub(super) const F_BASE: u32 = 4;
pub(super) const F_DETAIL: u32 = 8;
pub(super) const F_PACK: u32 = 16;
pub(super) const F_WARP: u32 = 32;
pub(super) const F_RELIGHT: u32 = 64;

/// Konstanten der RAW-Tonwertabbildung (sigmoid nach darktable, Umrechnung
/// sRGB ↔ Rec.2020) für den Shader – Zeilen der Matrizen als vec3.
fn raw_tone_consts() -> String {
    let t = crate::pipeline::raw_tone_setup();
    let s = &t.sigmoid;
    let row = |name: &str, r: [f32; 3]| {
        format!(
            "const {name}: vec3<f32> = vec3<f32>({:?}, {:?}, {:?});\n",
            r[0], r[1], r[2]
        )
    };
    let mut out = String::new();
    for (name, m) in [("TO2020", &t.to_rec2020), ("TOSRGB", &t.to_srgb)] {
        for (i, r) in m.iter().enumerate() {
            out += &row(&format!("{name}_{i}"), *r);
        }
    }
    for (name, v) in [
        ("SIG_WHITE", s.white_target),
        ("SIG_PAPER_EXP", s.paper_exposure),
        ("SIG_FOG", s.film_fog),
        ("SIG_FILM_POWER", s.film_power),
        ("SIG_PAPER_POWER", s.paper_power),
        ("SIG_HUE", s.hue_preservation),
    ] {
        out += &format!("const {name}: f32 = {v:?};\n");
    }
    out
}

/// Shader-Quelltext mit den Konstanten aus pipeline.rs/color.rs und den
/// Flag-Bits als Kopf – so stehen die Zahlen nur einmal im Code. `{:?}`
/// schreibt f32 immer mit Dezimalpunkt und exakt umkehrbar, der Shader
/// rechnet also mit denselben Werten.
pub(super) fn shader_source() -> String {
    use crate::color::{
        HSL_GRAY_EDGE, HSL_HUE_RANGE, HSL_LUM_RANGE, HSL_MIN_CHROMA, LUMA, OKLAB_LAB_TO_LMS,
        OKLAB_LIN_TO_LMS, OKLAB_LMS_TO_LAB, OKLAB_LMS_TO_LIN,
    };
    use crate::pipeline::{
        APPLY_LUMA_EPS, BLACKS_GAIN, BLACKS_RANGE, CLARITY_GAIN, CONTRAST_MIX, DEHAZE_CHROMA,
        DEHAZE_GAIN, DEHAZE_MIN_T, HAZE_ADD, HIGHLIGHT_RANGE, MID_WEIGHT_K, OVERLAY_COLOR,
        OVERLAY_OPACITY, SHADOW_HIGHLIGHT_GAIN, SHADOW_RANGE, SHARPEN_GAIN, SHARPEN_THRESHOLD,
        SKIN_EDGE, SKIN_PROTECT, SOFT_CLIP_KNEE, WHITES_GAIN, WHITES_RANGE,
    };
    let f = |name: &str, v: f32| format!("const {name}: f32 = {v:?};\n");
    let u = |name: &str, v: u32| format!("const {name}: u32 = {v}u;\n");
    let list = |v: &[f32]| {
        v.iter()
            .map(|x| format!("{x:?}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let c = crate::color::HSL_CENTERS;
    let v2 =
        |name: &str, v: (f32, f32)| format!("const {name} = vec2<f32>({:?}, {:?});\n", v.0, v.1);
    let rows3 = |name: &str, m: &[[f32; 3]; 3]| {
        let r: Vec<String> = m
            .iter()
            .map(|r| format!("vec3<f32>({})", list(r)))
            .collect();
        format!("const {name} = array<vec3<f32>, 3>({});\n", r.join(", "))
    };
    let rows2 = |name: &str, m: &[[f32; 2]; 3]| {
        let r: Vec<String> = m
            .iter()
            .map(|r| format!("vec2<f32>({})", list(r)))
            .collect();
        format!("const {name} = array<vec2<f32>, 3>({});\n", r.join(", "))
    };
    [
        u("F_RAW", F_RAW),
        u("F_DENOISE", F_DENOISE),
        u("F_BASE", F_BASE),
        u("F_DETAIL", F_DETAIL),
        u("F_PACK", F_PACK),
        u("F_WARP", F_WARP),
        u("F_RELIGHT", F_RELIGHT),
        v2("SHADOW_RANGE", SHADOW_RANGE),
        v2("HIGHLIGHT_RANGE", HIGHLIGHT_RANGE),
        v2("WHITES_RANGE", WHITES_RANGE),
        v2("BLACKS_RANGE", BLACKS_RANGE),
        f("MID_WEIGHT_K", MID_WEIGHT_K),
        f("APPLY_LUMA_EPS", APPLY_LUMA_EPS),
        f("HSL_MIN_CHROMA", HSL_MIN_CHROMA),
        format!("const LUMA = vec3<f32>({});\n", list(&LUMA)),
        f("SKIN_PROTECT", SKIN_PROTECT),
        f("HSL_GRAY_EDGE", HSL_GRAY_EDGE),
        f("HSL_HUE_RANGE", HSL_HUE_RANGE),
        f("HSL_LUM_RANGE", HSL_LUM_RANGE),
        rows3("OKLAB_LIN_TO_LMS", &OKLAB_LIN_TO_LMS),
        rows3("OKLAB_LMS_TO_LAB", &OKLAB_LMS_TO_LAB),
        rows2("OKLAB_LAB_TO_LMS", &OKLAB_LAB_TO_LMS),
        rows3("OKLAB_LMS_TO_LIN", &OKLAB_LMS_TO_LIN),
        raw_tone_consts(),
        f("SKIN_EDGE", SKIN_EDGE),
        f("SOFT_CLIP_KNEE", SOFT_CLIP_KNEE),
        f("SHADOW_HIGHLIGHT_GAIN", SHADOW_HIGHLIGHT_GAIN),
        f("WHITES_GAIN", WHITES_GAIN),
        f("BLACKS_GAIN", BLACKS_GAIN),
        f("CLARITY_GAIN", CLARITY_GAIN),
        f("CONTRAST_MIX", CONTRAST_MIX),
        f("DEHAZE_GAIN", DEHAZE_GAIN),
        f("DEHAZE_CHROMA", DEHAZE_CHROMA),
        f("DEHAZE_MIN_T", DEHAZE_MIN_T),
        f("HAZE_ADD", HAZE_ADD),
        f("SHARPEN_GAIN", SHARPEN_GAIN),
        f("SHARPEN_THRESHOLD", SHARPEN_THRESHOLD),
        f("OVERLAY_OPACITY", OVERLAY_OPACITY),
        f("FALLOFF_MAX", crate::relight::FALLOFF_MAX),
        u("LIGHT_FLOATS", crate::relight::LIGHT_FLOATS as u32),
        u("CURVE_LUT", crate::curve::CURVE_LUT as u32),
        u("CURVE_EACH", crate::curve::MODE_EACH),
        u("CURVE_PRESERVE", crate::curve::MODE_PRESERVE),
        format!(
            "const OVERLAY_COLOR = vec3<f32>({});\n",
            list(&OVERLAY_COLOR)
        ),
        format!(
            "const HSL_CENTERS = array<f32, {}>({});\n",
            c.len(),
            list(&c)
        ),
        include_str!("pipeline.wgsl").to_string(),
    ]
    .concat()
}

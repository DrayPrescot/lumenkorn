#![allow(clippy::needless_range_loop)] // Kanäle und Pixel: Index über feste Felder ist hier klarer
//! Modelle für die Neubelichtung ausprobieren:
//!
//!     LUMENKORN_TEST_ORT=/pfad/onnxruntime.dll cargo run --release -p lumenkorn-ai \
//!         --example relight -- info <modell.onnx>…
//!     … --example relight -- compare <moge.onnx> <dav2.onnx> <ausgabe> <foto[:ausrichtung]>…
//!
//!     … --example relight -- app <moge.onnx> <ausgabe> <foto[:ausrichtung]@zx,zy@lx,ly[@gx,gy]>…
//!
//! `compare` legt je Foto ein Blatt an: Foto | Oberfläche MoGe-2 | Oberfläche
//! aus der Tiefe von Depth Anything V2 | Licht von links oben mit MoGe-2 | mit DA V2.
//! `app` rechnet wie die App (`surface::Surface`, Karte als PNG und zurück,
//! Pipeline auf der CPU): Foto | Lampe l auf Ziel z | dazu Gegenlicht g | warm und weich;
//! mit `RL_DEBUG=1` dazu Tiefe und Verstärkung der warmen Lampe, Werte an einigen Punkten.
//!
//!     … --example relight -- shadow <moge.onnx> <ausgabe> <foto[:ausrichtung]@zx,zy@lx,ly[@abstand]>…
//!
//! `shadow` (Schlagschatten wie in der App): eine Lampe, oben Foto | ohne Schatten |
//! mit Schatten | Sichtbarkeit der Lampe, unten dieselben um das Ziel vergrößert.
//! Stellschrauben `RL_EV`, `RL_AMB`, `RL_SOFT`, `RL_DIST` (Standard für den
//! Abstand), `RL_CROP` (Ausschnitt).

use image::{Rgb, RgbImage};
use lumenkorn_ai::runtime;
use lumenkorn_develop::guided::guided;
use lumenkorn_develop::relight::GeoMap;
use lumenkorn_develop::{
    DevelopParams, GrayMask, ImageF32, Light, MaskSource, Relight, RenderOptions, Source, render,
    render_with,
};
use ort::value::Tensor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const EDGE: u32 = 1024;

fn env_f(k: &str, d: f32) -> f32 {
    std::env::var(k)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(d)
}

fn load(arg: &str) -> (String, ImageF32) {
    let (name, src) = load_source(arg, EDGE as usize);
    let img = render(
        &src,
        &DevelopParams {
            lens_correction: false,
            ..Default::default()
        },
    );
    (name, img)
}

/// Foto laden (`pfad[:ausrichtung]`), objektivkorrigiert, auf `edge` verkleinert
fn load_source(arg: &str, edge: usize) -> (String, Source) {
    let (path, o) = match arg.rsplit_once(':') {
        Some((p, o)) if o.len() == 1 => (PathBuf::from(p), o.parse::<u16>().ok()),
        _ => (PathBuf::from(arg), None),
    };
    let name = path.file_stem().unwrap().to_string_lossy().to_string();
    let raw = path.extension().is_some_and(|e| {
        !["jpg", "jpeg", "png", "tif", "tiff"]
            .contains(&e.to_string_lossy().to_ascii_lowercase().as_str())
    });
    let mut src = Source::load(&path, raw, o, None).unwrap();
    if let Some(l) = src.lens.take() {
        src.image = l.apply(&src.image);
    }
    (name, src.downscaled(edge))
}

/// Liefert der Pipeline die Oberflächenkarte unter der ID „karte“
struct AppGeo(Arc<GeoMap>);

impl MaskSource for AppGeo {
    fn get(&self, _: &str) -> Option<Arc<GrayMask>> {
        None
    }
    fn geometry(&self, id: &str) -> Option<Arc<GeoMap>> {
        (id == "karte").then(|| self.0.clone())
    }
}

/// Bilinear abtasten (Mitte der Pixel), `v` hat `c` Kanäle je Pixel.
fn sample(v: &[f32], w: usize, h: usize, c: usize, x: f32, y: f32, out: &mut [f32]) {
    let fx = (x - 0.5).clamp(0.0, (w - 1) as f32);
    let fy = (y - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (fx as usize, fy as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    for k in 0..c {
        let a = v[(y0 * w + x0) * c + k];
        let b = v[(y0 * w + x1) * c + k];
        let cc = v[(y1 * w + x0) * c + k];
        let d = v[(y1 * w + x1) * c + k];
        out[k] = (a * (1.0 - tx) + b * tx) * (1.0 - ty) + (cc * (1.0 - tx) + d * tx) * ty;
    }
}

/// MoGe-2: Normalen (Kamera, x rechts, y unten, z vom Betrachter weg) je Pixel.
fn moge(model: &lumenkorn_ai::accel::Model, img: &ImageF32) -> Vec<[f32; 3]> {
    let (w, h) = (img.width, img.height);
    let n = w * h;
    let mut x = vec![0f32; 3 * n];
    for (i, p) in img.data.iter().enumerate() {
        for c in 0..3 {
            x[c * n + i] = p[c];
        }
    }
    let tokens = env_f("RL_TOKENS", 2500.0) as i64;
    let image = Tensor::from_array(([1usize, 3, h, w], x)).unwrap();
    let nt = Tensor::from_array((Vec::<usize>::new(), vec![tokens])).unwrap();
    let mut s = model.lock();
    let t = std::time::Instant::now();
    let out = s
        .run(vec![
            ("image", image.into_dyn()),
            ("num_tokens", nt.into_dyn()),
        ])
        .unwrap();
    let (shape, v) = out["normal"].try_extract_tensor::<f32>().unwrap();
    eprintln!("  MoGe-2 {:?} in {:.2} s", shape, t.elapsed().as_secs_f32());
    let (_, sc) = out["scale"].try_extract_tensor::<f32>().unwrap();
    eprintln!("  Maßstab {:?}", sc);
    (0..n)
        .map(|i| [v[3 * i], v[3 * i + 1], v[3 * i + 2]])
        .collect()
}

/// Depth Anything V2: relative Tiefe (Disparität), daraus Normalen über die
/// Steigung, auf die Größe von `img` gebracht.
fn dav2(model: &lumenkorn_ai::accel::Model, img: &ImageF32) -> Vec<[f32; 3]> {
    let (w, h) = (img.width, img.height);
    let short = w.min(h) as f32;
    let k = 518.0 / short;
    let mw = ((w as f32 * k / 14.0).round() as usize) * 14;
    let mh = ((h as f32 * k / 14.0).round() as usize) * 14;
    let rgb = lumenkorn_develop::output::to_rgb8(img);
    let small = image::imageops::resize(&rgb, mw as u32, mh as u32, image::imageops::CatmullRom);
    let m = mw * mh;
    let mean = [0.485, 0.456, 0.406];
    let std = [0.229, 0.224, 0.225];
    let mut x = vec![0f32; 3 * m];
    for (i, p) in small.pixels().enumerate() {
        for c in 0..3 {
            x[c * m + i] = (p[c] as f32 / 255.0 - mean[c]) / std[c];
        }
    }
    let input = Tensor::from_array(([1usize, 3, mh, mw], x)).unwrap();
    let mut s = model.lock();
    let t = std::time::Instant::now();
    let out = s.run(vec![("pixel_values", input.into_dyn())]).unwrap();
    let (shape, v) = out[0].try_extract_tensor::<f32>().unwrap();
    eprintln!("  DA V2 {:?} in {:.2} s", shape, t.elapsed().as_secs_f32());
    let (lo, hi) = v
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), &d| (a.min(d), b.max(d)));
    let d: Vec<f32> = v.iter().map(|&d| (d - lo) / (hi - lo).max(1e-6)).collect();
    // Höhe in Pixeln des Modells: Disparität 0…1 über ein Drittel der Breite
    let relief = env_f("RL_RELIEF", 0.3) * mw as f32;
    let mut nrm = vec![0f32; 3 * m];
    for y in 0..mh {
        for xx in 0..mw {
            let at = |x: usize, y: usize| d[y * mw + x];
            let gx = (at((xx + 1).min(mw - 1), y) - at(xx.saturating_sub(1), y)) * 0.5 * relief;
            let gy = (at(xx, (y + 1).min(mh - 1)) - at(xx, y.saturating_sub(1))) * 0.5 * relief;
            // Disparität wächst zum Betrachter hin: Normale zeigt zur Kamera (−z)
            let nn = [gx, gy, -1.0];
            let l = (nn[0] * nn[0] + nn[1] * nn[1] + 1.0).sqrt();
            let i = (y * mw + xx) * 3;
            nrm[i] = nn[0] / l;
            nrm[i + 1] = nn[1] / l;
            nrm[i + 2] = nn[2] / l;
        }
    }
    let mut out = Vec::with_capacity(w * h);
    let mut px = [0f32; 3];
    for y in 0..h {
        for xx in 0..w {
            sample(
                &nrm,
                mw,
                mh,
                3,
                (xx as f32 + 0.5) * mw as f32 / w as f32,
                (y as f32 + 0.5) * mh as f32 / h as f32,
                &mut px,
            );
            let l = (px[0] * px[0] + px[1] * px[1] + px[2] * px[2])
                .sqrt()
                .max(1e-6);
            out.push([px[0] / l, px[1] / l, px[2] / l]);
        }
    }
    out
}

fn normal_rgb(n: &[[f32; 3]], w: usize, h: usize) -> RgbImage {
    RgbImage::from_fn(w as u32, h as u32, |x, y| {
        let v = n[y as usize * w + x as usize];
        // Darstellung wie üblich: rot = nach rechts, grün = nach oben, blau = zur Kamera
        let c = [v[0], -v[1], -v[2]].map(|c| ((c * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0) as u8);
        Rgb(c)
    })
}

fn lit(img: &ImageF32, n: &[[f32; 3]]) -> RgbImage {
    // Licht von links oben vorn (Richtung zur Lichtquelle, Kamerakoordinaten)
    let l = [-0.75f32, -0.35, -0.55];
    let ll = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
    let l = l.map(|c| c / ll);
    let ambient = env_f("RL_AMBIENT", 0.35);
    let power = env_f("RL_POWER", 1.6);
    RgbImage::from_fn(img.width as u32, img.height as u32, |x, y| {
        let i = y as usize * img.width + x as usize;
        let v = n[i];
        let d = (v[0] * l[0] + v[1] * l[1] + v[2] * l[2]).max(0.0);
        let g = ambient + power * d;
        let p = img.data[i];
        Rgb(p.map(|c| {
            let lin = lumenkorn_develop::color::srgb_to_linear(c) * g;
            (lumenkorn_develop::color::linear_to_srgb(lin.min(1.0)) * 255.0).round() as u8
        }))
    })
}

/// Geometrie aus MoGe-2: Normalen, Tiefe (m, ungültig = weit weg) und
/// Brennweite (in Einheiten der langen Kante).
#[derive(Clone)]
struct Geo {
    w: usize,
    h: usize,
    normal: Vec<[f32; 3]>,
    depth: Vec<f32>,
    focal: f32,
}

const FAR: f32 = 1.0e4;

fn moge_geo(model: &lumenkorn_ai::accel::Model, img: &ImageF32) -> Geo {
    let (w, h) = (img.width, img.height);
    let n = w * h;
    let mut x = vec![0f32; 3 * n];
    for (i, p) in img.data.iter().enumerate() {
        for c in 0..3 {
            x[c * n + i] = p[c];
        }
    }
    let tokens = env_f("RL_TOKENS", 2500.0) as i64;
    let image = Tensor::from_array(([1usize, 3, h, w], x)).unwrap();
    let nt = Tensor::from_array((Vec::<usize>::new(), vec![tokens])).unwrap();
    let mut s = model.lock();
    let out = s
        .run(vec![
            ("image", image.into_dyn()),
            ("num_tokens", nt.into_dyn()),
        ])
        .unwrap();
    let (_, nv) = out["normal"].try_extract_tensor::<f32>().unwrap();
    let (_, pv) = out["points"].try_extract_tensor::<f32>().unwrap();
    let (_, mv) = out["mask"].try_extract_tensor::<f32>().unwrap();
    let (_, sv) = out["scale"].try_extract_tensor::<f32>().unwrap();
    let scale = sv[0];
    // Brennweite und Verschiebung wie MoGe (`recover_focal_shift`) auf 64×64
    let l = w.max(h) as f32;
    let mut samples = Vec::new();
    for gy in 0..64 {
        for gx in 0..64 {
            let px = ((gx as f32 + 0.5) * w as f32 / 64.0) as usize;
            let py = ((gy as f32 + 0.5) * h as f32 / 64.0) as usize;
            let i = py * w + px;
            if mv[i] > 0.5 {
                let u = (px as f32 + 0.5 - w as f32 / 2.0) / l;
                let v = (py as f32 + 0.5 - h as f32 / 2.0) / l;
                samples.push(([u, v], [pv[3 * i], pv[3 * i + 1], pv[3 * i + 2]]));
            }
        }
    }
    let zmin = samples.iter().map(|s| s.1[2]).fold(f32::MAX, f32::min);
    let zmed = {
        let mut z: Vec<f32> = samples.iter().map(|s| s.1[2]).collect();
        z.sort_by(f32::total_cmp);
        z[z.len() / 2]
    };
    let cost = |shift: f32| -> (f64, f32) {
        let mut num = 0f64;
        let mut den = 0f64;
        for (uv, p) in &samples {
            let z = (p[2] + shift) as f64;
            let (a, b) = (p[0] as f64 / z, p[1] as f64 / z);
            num += a * uv[0] as f64 + b * uv[1] as f64;
            den += a * a + b * b;
        }
        let f = num / den.max(1e-12);
        let mut e = 0f64;
        for (uv, p) in &samples {
            let z = (p[2] + shift) as f64;
            let (a, b) = (p[0] as f64 / z, p[1] as f64 / z);
            e += (f * a - uv[0] as f64).powi(2) + (f * b - uv[1] as f64).powi(2);
        }
        (e, f as f32)
    };
    // Grob absuchen, dann Goldener Schnitt
    let lo0 = -zmin + 1e-3 * zmed.abs().max(1e-3);
    let hi0 = lo0 + 20.0 * zmed.abs().max(1e-3);
    let mut best = (f64::MAX, lo0);
    for k in 0..=200 {
        let s = lo0 + (hi0 - lo0) * k as f32 / 200.0;
        let e = cost(s).0;
        if e < best.0 {
            best = (e, s);
        }
    }
    let step = (hi0 - lo0) / 200.0;
    let (mut a, mut b) = ((best.1 - step).max(lo0), best.1 + step);
    let g = 0.618_034f32;
    for _ in 0..60 {
        let c = b - g * (b - a);
        let d = a + g * (b - a);
        if cost(c).0 < cost(d).0 {
            b = d;
        } else {
            a = c;
        }
    }
    let shift = 0.5 * (a + b);
    let focal = cost(shift).1;
    eprintln!("  Brennweite {focal:.3} (lange Kante), Verschiebung {shift:.3}, Maßstab {scale:.2}");
    let normal = (0..n)
        .map(|i| [nv[3 * i], nv[3 * i + 1], nv[3 * i + 2]])
        .collect();
    let depth = (0..n)
        .map(|i| {
            let z = (pv[3 * i + 2] + shift) * scale;
            if mv[i] > 0.5 && z > 0.0 { z } else { FAR }
        })
        .collect::<Vec<f32>>();
    let mut zs: Vec<f32> = depth.iter().copied().filter(|&z| z < FAR).collect();
    zs.sort_by(f32::total_cmp);
    if !zs.is_empty() {
        eprintln!(
            "  Tiefe 5 % {:.2} m, Median {:.2} m, 95 % {:.2} m",
            zs[zs.len() / 20],
            zs[zs.len() / 2],
            zs[zs.len() * 19 / 20]
        );
    }
    Geo {
        w,
        h,
        normal,
        depth,
        focal,
    }
}

impl Geo {
    fn point(&self, x: f32, y: f32, z: f32) -> [f32; 3] {
        let l = self.w.max(self.h) as f32;
        let u = (x - self.w as f32 / 2.0) / l;
        let v = (y - self.h as f32 / 2.0) / l;
        [u / self.focal * z, v / self.focal * z, z]
    }
}

struct Lamp {
    /// Ziel (beleuchteter Punkt) und Lampe im Bild (0…1)
    target: [f32; 2],
    at: [f32; 2],
    /// Lampe so weit vor der Ebene des Ziels (m), negativ = dahinter
    dist: f32,
    ev: f32,
    kelvin: f32,
    wrap: f32,
}

/// Helligkeit der Umgebung (linear) grob geglättet, für den Schattenausgleich
fn shade_comp(img: &ImageF32) -> Vec<f32> {
    let (w, h) = (img.width, img.height);
    let y: Vec<f32> = img
        .data
        .iter()
        .map(|p| {
            let l = p.map(lumenkorn_develop::color::srgb_to_linear);
            (0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2])
                .max(1e-4)
                .ln()
        })
        .collect();
    let s = env_f("RL_SIGMA", 0.02) * w.max(h) as f32;
    let blurred = blur(&y, w, h, s);
    let mut sorted = blurred.clone();
    sorted.sort_by(f32::total_cmp);
    let reference = sorted[sorted.len() * 3 / 4];
    blurred
        .iter()
        .map(|b| (reference - b).exp().clamp(0.25, 4.0))
        .collect()
}

fn blur(v: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let r = (3.0 * sigma).ceil() as isize;
    let k: Vec<f32> = (-r..=r)
        .map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp())
        .collect();
    let mut tmp = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let (mut s, mut ws) = (0f32, 0f32);
            for (j, kk) in k.iter().enumerate() {
                let xx = x as isize + j as isize - r;
                if xx >= 0 && (xx as usize) < w {
                    s += v[y * w + xx as usize] * kk;
                    ws += kk;
                }
            }
            tmp[y * w + x] = s / ws;
        }
    }
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let (mut s, mut ws) = (0f32, 0f32);
            for (j, kk) in k.iter().enumerate() {
                let yy = y as isize + j as isize - r;
                if yy >= 0 && (yy as usize) < h {
                    s += tmp[yy as usize * w + x] * kk;
                    ws += kk;
                }
            }
            out[y * w + x] = s / ws;
        }
    }
    out
}

fn refine(g: &mut Geo, img: &ImageF32) {
    let r = env_f("RL_GF_R", 8.0) as usize;
    if r == 0 {
        return;
    }
    let eps = env_f("RL_GF_EPS", 1e-3);
    let n = g.w * g.h;
    let mut f = vec![
        g.depth.iter().map(|z| 1.0 / z).collect::<Vec<f32>>(),
        (0..n).map(|i| g.normal[i][0]).collect(),
        (0..n).map(|i| g.normal[i][1]).collect(),
        (0..n).map(|i| g.normal[i][2]).collect(),
    ];
    guided(img, &mut f, r, eps);
    for i in 0..n {
        g.depth[i] = 1.0 / f[0][i].max(1.0 / FAR);
        let v = [f[1][i], f[2][i], f[3][i]];
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
        g.normal[i] = v.map(|c| c / l);
    }
}

fn relit(
    img: &ImageF32,
    g: &Geo,
    lamps: &[Lamp],
    ambient_ev: f32,
    comp: Option<&[f32]>,
) -> RgbImage {
    let (w, h) = (g.w, g.h);
    let ambient = 2f32.powf(ambient_ev);
    struct L {
        pos: [f32; 3],
        refd2: f32,
        col: [f32; 3],
        wrap: f32,
    }
    let ls: Vec<L> = lamps
        .iter()
        .map(|l| {
            let (tx, ty) = (l.target[0] * w as f32, l.target[1] * h as f32);
            let i = (ty as usize).min(h - 1) * w + (tx as usize).min(w - 1);
            let zt = g.depth[i].min(50.0);
            let pt = g.point(tx, ty, zt);
            let pos = g.point(l.at[0] * w as f32, l.at[1] * h as f32, zt - l.dist);
            let d = [0, 1, 2].map(|k| pos[k] - pt[k]);
            let refd2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
            let m = lumenkorn_develop::wb::kelvin_multipliers(5500.0, l.kelvin);
            let c = m.map(|v| 1.0 / v);
            let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            let p = 2f32.powf(l.ev);
            L {
                pos,
                refd2,
                col: c.map(|v| v / y * p),
                wrap: l.wrap,
            }
        })
        .collect();
    RgbImage::from_fn(w as u32, h as u32, |x, y| {
        let i = y as usize * w + x as usize;
        let p = g.point(x as f32 + 0.5, y as f32 + 0.5, g.depth[i]);
        let n = g.normal[i];
        let mut e = [0f32; 3];
        for l in &ls {
            let d = [0, 1, 2].map(|k| l.pos[k] - p[k]);
            let d2 = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).max(1e-6);
            let inv = 1.0 / d2.sqrt();
            let ndl = (n[0] * d[0] + n[1] * d[1] + n[2] * d[2]) * inv;
            let diff = ((ndl + l.wrap) / (1.0 + l.wrap)).clamp(0.0, 1.0);
            let k = diff * (l.refd2 / d2).min(4.0);
            for c in 0..3 {
                e[c] += l.col[c] * k;
            }
        }
        let f = comp.map_or(1.0, |c| c[i]);
        let src = img.data[i];
        Rgb([0, 1, 2].map(|c| {
            let lin = lumenkorn_develop::color::srgb_to_linear(src[c]);
            let v = lin * (ambient + f * e[c]);
            (lumenkorn_develop::color::linear_to_srgb(v.min(1.0)) * 255.0).round() as u8
        }))
    })
}

/// Ausschnitt um (cx, cy) (normiert), halbe Kante `r` relativ zur langen Bildkante
fn crop_at(img: &RgbImage, cx: f32, cy: f32, r: f32) -> RgbImage {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let half = r * w.max(h);
    let x0 = (cx * w - half).clamp(0.0, (w - 2.0 * half).max(0.0));
    let y0 = (cy * h - half).clamp(0.0, (h - 2.0 * half).max(0.0));
    let side = (2.0 * half).min(w).min(h);
    image::imageops::crop_imm(img, x0 as u32, y0 as u32, side as u32, side as u32).to_image()
}

/// Bilder untereinander
fn stack(rows: &[RgbImage]) -> RgbImage {
    let w = rows.iter().map(|r| r.width()).max().unwrap_or(1);
    let h: u32 = rows.iter().map(|r| r.height() + 4).sum();
    let mut out = RgbImage::from_pixel(w, h, Rgb([30, 30, 30]));
    let mut y = 0;
    for r in rows {
        image::imageops::replace(&mut out, r, 0, y as i64);
        y += r.height() + 4;
    }
    out
}

fn sheet(parts: &[RgbImage], height: u32) -> RgbImage {
    let scaled: Vec<RgbImage> = parts
        .iter()
        .map(|p| {
            let w = (p.width() as f32 * height as f32 / p.height() as f32).round() as u32;
            image::imageops::resize(p, w, height, image::imageops::Triangle)
        })
        .collect();
    let total: u32 = scaled.iter().map(|s| s.width() + 4).sum();
    let mut out = RgbImage::from_pixel(total, height, Rgb([30, 30, 30]));
    let mut x = 0;
    for s in &scaled {
        image::imageops::replace(&mut out, s, x as i64, 0);
        x += s.width() + 4;
    }
    out
}

fn main() {
    let ort = std::env::var("LUMENKORN_TEST_ORT").expect("LUMENKORN_TEST_ORT");
    runtime::init(&PathBuf::from(ort)).expect("Laufzeit");
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("info") => {
            for m in &args[1..] {
                let mut s = lumenkorn_ai::accel::open_model(&PathBuf::from(m)).expect("Modell");
                let s = s.inspect();
                println!("== {m}");
                for i in s.inputs() {
                    println!("  in  {} {}", i.name(), i.dtype());
                }
                for o in s.outputs() {
                    println!("  out {} {}", o.name(), o.dtype());
                }
            }
        }
        Some("compare") => {
            let mg = lumenkorn_ai::accel::open_model(Path::new(&args[1])).expect("MoGe");
            let da = lumenkorn_ai::accel::open_model(Path::new(&args[2])).expect("DA V2");
            let out = PathBuf::from(&args[3]);
            std::fs::create_dir_all(&out).unwrap();
            for a in &args[4..] {
                let (name, img) = load(a);
                eprintln!("{name}: {}×{}", img.width, img.height);
                let nm = moge(&mg, &img);
                let nd = dav2(&da, &img);
                let (w, h) = (img.width, img.height);
                let photo = lumenkorn_develop::output::to_rgb8(&img);
                let s = sheet(
                    &[
                        photo,
                        normal_rgb(&nm, w, h),
                        normal_rgb(&nd, w, h),
                        lit(&img, &nm),
                        lit(&img, &nd),
                    ],
                    600,
                );
                s.save(out.join(format!("{name}.jpg"))).unwrap();
            }
        }
        Some("app") => {
            let sf = lumenkorn_ai::surface::Surface::load(Path::new(&args[1])).expect("MoGe");
            let out = PathBuf::from(&args[2]);
            std::fs::create_dir_all(&out).unwrap();
            for a in &args[3..] {
                let mut parts = a.split('@');
                let photo = parts.next().unwrap();
                let pt = |s: &str| {
                    let (x, y) = s.split_once(',').unwrap();
                    [x.parse::<f32>().unwrap(), y.parse::<f32>().unwrap()]
                };
                let target = pt(parts.next().expect("@x,y Ziel"));
                let key = pt(parts.next().expect("@x,y Lampe"));
                let back = parts.next().map(pt);
                let (name, src) = load_source(photo, 2048);
                let plain = render(
                    &src,
                    &DevelopParams {
                        lens_correction: false,
                        ..Default::default()
                    },
                );
                let t = std::time::Instant::now();
                let est = sf.estimate(&plain).expect("Oberfläche");
                eprintln!(
                    "{name}: Oberfläche in {:.2} s, Brennweite {:.2}",
                    t.elapsed().as_secs_f32(),
                    est.focal
                );
                // Wie die Ablage: als PNG kodieren und wieder lesen
                let map = GeoMap::decode(&est.map.encode()).expect("Karte");
                let geo = AppGeo(Arc::new(map));
                let opts = RenderOptions {
                    masks: &geo,
                    ..Default::default()
                };
                let light = |at: [f32; 2], distance, power, kelvin, softness| Light {
                    target_x: target[0],
                    target_y: target[1],
                    x: at[0],
                    y: at[1],
                    distance,
                    power,
                    kelvin,
                    softness,
                    ..Default::default()
                };
                let lit = |ambient, lights| {
                    let p = DevelopParams {
                        lens_correction: false,
                        relight: Relight {
                            map: Some("karte".into()),
                            focal: est.focal,
                            ambient,
                            lights,
                        },
                        ..Default::default()
                    };
                    lumenkorn_develop::output::to_rgb8(&render_with(&src, &p, &opts))
                };
                let mut v = vec![
                    lumenkorn_develop::output::to_rgb8(&plain),
                    lit(-1.0, vec![light(key, 1.0, 0.5, 5500.0, 30.0)]),
                ];
                if let Some(b) = back {
                    v.push(lit(
                        -1.5,
                        vec![
                            light(key, 1.0, 0.0, 5500.0, 30.0),
                            light(b, -0.8, 2.0, 7500.0, 0.0),
                        ],
                    ));
                }
                v.push(lit(-1.0, vec![light(key, 1.0, 0.5, 3000.0, 70.0)]));
                if std::env::var("RL_DEBUG").is_ok() {
                    // Tiefe (log, hell = nah) und Verstärkung der warmen Lampe ohne Grundlicht
                    let m = &geo.0;
                    let (w, h) = (m.width as u32, m.height as u32);
                    let z = RgbImage::from_fn(w, h, |x, y| {
                        let t = m.texels[(y * w + x) as usize];
                        let g = (1.0 - (t[2].max(0.1).ln() / 100f32.ln())).clamp(0.0, 1.0);
                        let g = (g * 255.0) as u8;
                        Rgb([g, g, g])
                    });
                    let r = Relight {
                        map: Some("karte".into()),
                        focal: est.focal,
                        ambient: -10.0,
                        lights: vec![light(key, 1.0, 0.5, 3000.0, 70.0)],
                    };
                    let st = lumenkorn_develop::relight::setup(&r, m, w as usize, h as usize)
                        .expect("Lampen");
                    let gimg = RgbImage::from_fn(w, h, |x, y| {
                        let g = lumenkorn_develop::relight::gain(
                            &st, m, x as usize, y as usize, w as usize, h as usize,
                        );
                        let l = (lumenkorn_develop::color::luma(g) / 2.0)
                            .clamp(0.0, 1.0)
                            .sqrt();
                        let l = (l * 255.0) as u8;
                        Rgb([l, l, l])
                    });
                    for (k, (px, py)) in [
                        (0.5f32, 0.05f32),
                        (0.85, 0.3),
                        (0.85, 0.6),
                        (target[0], target[1]),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let (x, y) = ((px * w as f32) as usize, (py * h as f32) as usize);
                        let t = m.texels[y * w as usize + x];
                        let g =
                            lumenkorn_develop::relight::gain(&st, m, x, y, w as usize, h as usize);
                        eprintln!(
                            "  Punkt {k} ({px:.2},{py:.2}): Tiefe {:.2} m, Ausgleich {:.2}, Verstärkung {:.3}",
                            t[2],
                            t[3],
                            lumenkorn_develop::color::luma(g)
                        );
                    }
                    v.push(z);
                    v.push(gimg);
                }
                sheet(&v, 600)
                    .save(out.join(format!("{name}.jpg")))
                    .unwrap();
            }
        }
        Some("shadow") => {
            let sf = lumenkorn_ai::surface::Surface::load(Path::new(&args[1])).expect("MoGe");
            let out = PathBuf::from(&args[2]);
            std::fs::create_dir_all(&out).unwrap();
            for a in &args[3..] {
                let mut parts = a.split('@');
                let photo = parts.next().unwrap();
                let pt = |s: &str| {
                    let (x, y) = s.split_once(',').unwrap();
                    [x.parse::<f32>().unwrap(), y.parse::<f32>().unwrap()]
                };
                let target = pt(parts.next().expect("@x,y Ziel"));
                let key = pt(parts.next().expect("@x,y Lampe"));
                let dist = parts
                    .next()
                    .map(|d| d.parse::<f32>().unwrap())
                    .unwrap_or(env_f("RL_DIST", 0.3));
                let (name, src) = load_source(photo, 2048);
                let plain = render(
                    &src,
                    &DevelopParams {
                        lens_correction: false,
                        ..Default::default()
                    },
                );
                let est = sf.estimate(&plain).expect("Oberfläche");
                let map = Arc::new(GeoMap::decode(&est.map.encode()).expect("Karte"));
                let geo = AppGeo(map.clone());
                let r = |shadows: bool| Relight {
                    map: Some("karte".into()),
                    focal: est.focal,
                    ambient: env_f("RL_AMB", -2.0),
                    lights: vec![Light {
                        target_x: target[0],
                        target_y: target[1],
                        x: key[0],
                        y: key[1],
                        distance: dist,
                        power: env_f("RL_EV", 1.0),
                        softness: env_f("RL_SOFT", 30.0),
                        shadows,
                        ..Default::default()
                    }],
                };
                let t = std::time::Instant::now();
                let st = lumenkorn_develop::relight::setup(&r(true), &map, map.width, map.height)
                    .expect("Lampe");
                eprintln!(
                    "{name}: Karte {}×{}, Schatten in {:.2} s",
                    map.width,
                    map.height,
                    t.elapsed().as_secs_f32()
                );
                let with = |shadows: bool| {
                    let opts = RenderOptions {
                        masks: &geo,
                        ..Default::default()
                    };
                    let p = DevelopParams {
                        lens_correction: false,
                        relight: r(shadows),
                        ..Default::default()
                    };
                    lumenkorn_develop::output::to_rgb8(&render_with(&src, &p, &opts))
                };
                let [sw, sh] = st.shadow_size.map(|v| v as u32);
                let vis = &st.shadows[0];
                let mask = RgbImage::from_fn(sw, sh, |x, y| {
                    let g = (vis[(y * sw + x) as usize] * 255.0) as u8;
                    Rgb([g, g, g])
                });
                let cr = env_f("RL_CROP", 0.1);
                let c = |i: &RgbImage| crop_at(i, target[0], target[1], cr);
                let (none, lit) = (with(false), with(true));
                let photo_rgb = lumenkorn_develop::output::to_rgb8(&plain);
                let top = sheet(&[photo_rgb, none.clone(), lit.clone(), mask.clone()], 600);
                let bottom = sheet(&[c(&none), c(&lit), c(&mask)], 600);
                stack(&[top, bottom])
                    .save(out.join(format!("{name}.jpg")))
                    .unwrap();
            }
        }
        Some("light") => {
            // light <moge.onnx> <ausgabe> <foto[:ausrichtung]@x,y[@x2,y2]>…
            // x,y: Hauptlicht; x2,y2: Gegenlicht (hinter dem Motiv)
            let mg = lumenkorn_ai::accel::open_model(Path::new(&args[1])).expect("MoGe");
            let out = PathBuf::from(&args[2]);
            std::fs::create_dir_all(&out).unwrap();
            let dist = env_f("RL_DIST", 1.0);
            let amb = env_f("RL_AMB", -1.0);
            let ev = env_f("RL_EV", 0.5);
            let wrap = env_f("RL_WRAP", 0.3);
            for a in &args[3..] {
                let mut parts = a.split('@');
                let photo = parts.next().unwrap();
                let pt = |s: &str| {
                    let (x, y) = s.split_once(',').unwrap();
                    [x.parse::<f32>().unwrap(), y.parse::<f32>().unwrap()]
                };
                let target = pt(parts.next().expect("@x,y Ziel"));
                let key = pt(parts.next().expect("@x,y Lampe"));
                let back = parts.next().map(pt);
                let (name, img) = load(photo);
                eprintln!("{name}: {}×{}", img.width, img.height);
                let g = moge_geo(&mg, &img);
                let mut gr = g.clone();
                let t = std::time::Instant::now();
                refine(&mut gr, &img);
                eprintln!("  verfeinert in {:.2} s", t.elapsed().as_secs_f32());
                let k = env_f("RL_COMP_K", 0.5);
                let comp: Vec<f32> = shade_comp(&img).iter().map(|f| f.powf(k)).collect();
                let lamp = |at, dist, ev, kelvin, wrap| Lamp {
                    target,
                    at,
                    dist,
                    ev,
                    kelvin,
                    wrap,
                };
                let photo_rgb = lumenkorn_develop::output::to_rgb8(&img);
                let key_l = [lamp(key, dist, ev, 5500.0, wrap)];
                let mut v = vec![
                    photo_rgb,
                    relit(&img, &g, &key_l, amb, Some(&comp)),
                    relit(&img, &gr, &key_l, amb, Some(&comp)),
                ];
                if let Some(b) = back {
                    v.push(relit(
                        &img,
                        &gr,
                        &[
                            lamp(key, dist, ev - 0.5, 5500.0, wrap),
                            lamp(b, -0.8, ev + 1.5, 7500.0, 0.0),
                        ],
                        amb - 0.5,
                        Some(&comp),
                    ));
                }
                v.push(normal_rgb(&gr.normal, gr.w, gr.h));
                sheet(&v, 600)
                    .save(out.join(format!("{name}.jpg")))
                    .unwrap();
            }
        }
        _ => eprintln!("relight info|compare|light …"),
    }
}

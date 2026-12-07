#![allow(clippy::needless_range_loop)] // Kanäle und Matrixeinträge: Index über feste Felder ist hier klarer
//! Oberflächenkarte für die Neubelichtung mit MoGe-2 (Microsoft Research, MIT;
//! Bildteil DINOv2 von Meta, Apache 2.0) in der kleinen Fassung mit Normalen
//! (ViT-S, ONNX-Export des Autors).
//!
//! Das Modell liefert je Pixel eine Punktwolke (bis auf Maßstab und
//! Verschiebung in der Tiefe), die Richtung der Fläche, eine Maske gültiger
//! Stellen (ohne Himmel) und den Maßstab in Metern. Daraus entsteht eine
//! [`GeoMap`]: Brennweite und Verschiebung wie in MoGe
//! (`recover_focal_shift`) geschätzt, dann mit dem Foto als Führung an
//! dessen Kanten ausgerichtet (geführter Filter, He et al.) – sonst
//! leuchtet der Hintergrund dicht neben einer Person mit.

use crate::accel::Model;
use crate::error::{Error, Result};
use lumenkorn_develop::ImageF32;
use lumenkorn_develop::relight::{FAR, GeoMap, oct_encode};
use lumenkorn_develop::tr;
use ort::value::Tensor;
use std::path::Path;

pub const MODEL_FILE: &str = "moge2-vits-normal.onnx";
/// Längste Kante der Karte (und der Eingabe des Modells)
pub const MAP_EDGE: u32 = 1024;
/// Bildstücke, in die das Modell das Foto zerlegt (MoGe-2: 1200…3600; mehr
/// brachte an Porträts keine saubereren Kanten)
const TOKENS: i64 = 2500;
/// Geführter Filter bei 1024 px: Fensterradius und Glättung
const GUIDE_RADIUS: f32 = 8.0;
const GUIDE_EPS: f32 = 1e-3;
/// Ausgleich dunkler Stellen: Unschärfe (Anteil der langen Kante), Exponent
/// und Grenzen (siehe `lumenkorn_develop::relight`)
const COMP_SIGMA: f32 = 0.02;
const COMP_POWER: f32 = 0.5;
const COMP_MAX: f32 = 4.0;

pub struct Surface {
    session: Model,
}

/// Ergebnis: Karte und Brennweite (lange Kante = 1)
pub struct Estimate {
    pub map: GeoMap,
    pub focal: f32,
}

impl Surface {
    pub fn load(path: &Path) -> Result<Self> {
        Ok(Self {
            session: crate::accel::open_model(path)?,
        })
    }

    /// Schätzt die Oberfläche. `img`: das Foto sRGB-kodiert (0…1), wie es
    /// angezeigt wird; größere Bilder werden auf [`MAP_EDGE`] verkleinert.
    pub fn estimate(&self, img: &ImageF32) -> Result<Estimate> {
        let img = fit(img);
        let (w, h) = (img.width, img.height);
        let n = w * h;
        let mut x = vec![0f32; 3 * n];
        for (i, p) in img.data.iter().enumerate() {
            for c in 0..3 {
                x[c * n + i] = p[c].clamp(0.0, 1.0);
            }
        }
        let image = Tensor::from_array(([1usize, 3, h, w], x))?;
        let tokens = Tensor::from_array((Vec::<usize>::new(), vec![TOKENS]))?;
        let (normal, points, mask, scale) = {
            let mut s = self.session.lock();
            let out = s.run(vec![
                ("image", image.into_dyn()),
                ("num_tokens", tokens.into_dyn()),
            ])?;
            let get = |name: &str, per: usize| -> Result<Vec<f32>> {
                let v = out
                    .get(name)
                    .ok_or_else(|| missing(name))?
                    .try_extract_tensor::<f32>()?
                    .1
                    .to_vec();
                if v.len() != per * n {
                    return Err(Error::ModelFormat(tr!(
                        "MoGe-2 liefert {} Werte für {name} statt {}",
                        "MoGe-2 returns {} values for {name} instead of {}",
                        v.len(),
                        per * n
                    )));
                }
                Ok(v)
            };
            let normal = get("normal", 3)?;
            let points = get("points", 3)?;
            let mask = get("mask", 1)?;
            let scale = out
                .get("scale")
                .ok_or_else(|| missing("scale"))?
                .try_extract_tensor::<f32>()?
                .1
                .first()
                .copied()
                .filter(|s| s.is_finite() && *s > 0.0)
                .unwrap_or(1.0);
            (normal, points, mask, scale)
        };
        let (focal, shift) = focal_shift(&points, &mask, w, h);
        let mut depth: Vec<f32> = (0..n)
            .map(|i| {
                let z = (points[3 * i + 2] + shift) * scale;
                if mask[i] > 0.5 && z.is_finite() && z > 0.0 {
                    z
                } else {
                    FAR
                }
            })
            .collect();
        let mut fields = vec![
            // In 1/z filtern: Himmel (weit weg) ist dann einfach 0
            depth.iter().map(|z| 1.0 / z).collect::<Vec<f32>>(),
            (0..n).map(|i| normal[3 * i]).collect(),
            (0..n).map(|i| normal[3 * i + 1]).collect(),
            (0..n).map(|i| normal[3 * i + 2]).collect(),
        ];
        let r = (GUIDE_RADIUS * w.max(h) as f32 / MAP_EDGE as f32)
            .round()
            .max(1.0) as usize;
        guided(&img, &mut fields, r, GUIDE_EPS);
        let comp = compensation(&img);
        let texels = (0..n)
            .map(|i| {
                depth[i] = 1.0 / fields[0][i].max(1.0 / FAR);
                let v = [fields[1][i], fields[2][i], fields[3][i]];
                let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                let nn = if l > 1e-6 {
                    v.map(|c| c / l)
                } else {
                    [0.0, 0.0, -1.0]
                };
                let e = oct_encode(nn);
                [e[0], e[1], depth[i], comp[i]]
            })
            .collect();
        Ok(Estimate {
            map: GeoMap {
                width: w,
                height: h,
                texels,
            },
            focal,
        })
    }
}

fn missing(name: &str) -> Error {
    Error::ModelFormat(tr!(
        "MoGe-2 liefert keine Ausgabe {name}",
        "MoGe-2 returns no output {name}"
    ))
}

/// Auf höchstens [`MAP_EDGE`] verkleinern (Flächenmittel).
fn fit(img: &ImageF32) -> ImageF32 {
    let long = img.width.max(img.height);
    if long <= MAP_EDGE as usize {
        return img.clone();
    }
    let k = MAP_EDGE as f32 / long as f32;
    let w = ((img.width as f32 * k).round() as usize).max(1);
    let h = ((img.height as f32 * k).round() as usize).max(1);
    let (fx, fy) = (img.width as f32 / w as f32, img.height as f32 / h as f32);
    ImageF32::from_fn(w, h, |x, y| {
        let (x0, x1) = ((x as f32 * fx) as usize, ((x + 1) as f32 * fx) as usize);
        let (y0, y1) = ((y as f32 * fy) as usize, ((y + 1) as f32 * fy) as usize);
        let (x1, y1) = (x1.clamp(x0 + 1, img.width), y1.clamp(y0 + 1, img.height));
        let mut s = [0f32; 3];
        for yy in y0..y1 {
            for xx in x0..x1 {
                let p = img.get(xx, yy);
                for c in 0..3 {
                    s[c] += p[c];
                }
            }
        }
        let a = ((x1 - x0) * (y1 - y0)) as f32;
        s.map(|v| v / a)
    })
}

/// Brennweite (lange Kante = 1) und Verschiebung der Tiefe, bei denen die
/// Punktwolke am besten auf die Bildstellen fällt – wie MoGe
/// (`solve_optimal_focal_shift`) auf 64×64 Stichproben, hier mit
/// Rastersuche und Goldenem Schnitt statt Levenberg-Marquardt.
fn focal_shift(points: &[f32], mask: &[f32], w: usize, h: usize) -> (f32, f32) {
    let long = w.max(h) as f32;
    let mut samples = Vec::with_capacity(64 * 64);
    for gy in 0..64 {
        for gx in 0..64 {
            let px = (((gx as f32 + 0.5) * w as f32 / 64.0) as usize).min(w - 1);
            let py = (((gy as f32 + 0.5) * h as f32 / 64.0) as usize).min(h - 1);
            let i = py * w + px;
            let p = [points[3 * i], points[3 * i + 1], points[3 * i + 2]];
            if mask[i] > 0.5 && p.iter().all(|v| v.is_finite()) {
                let u = (px as f32 + 0.5 - w as f32 / 2.0) / long;
                let v = (py as f32 + 0.5 - h as f32 / 2.0) / long;
                samples.push(([u as f64, v as f64], p.map(|c| c as f64)));
            }
        }
    }
    if samples.len() < 16 {
        // Fast nur Himmel: übliches Normalobjektiv, keine Verschiebung
        return (1.0, 0.0);
    }
    let zmin = samples.iter().map(|s| s.1[2]).fold(f64::MAX, f64::min);
    let mut zs: Vec<f64> = samples.iter().map(|s| s.1[2]).collect();
    zs.sort_by(f64::total_cmp);
    let zmed = zs[zs.len() / 2].abs().max(1e-3);
    // Fehler und beste Brennweite bei Verschiebung `t`
    let cost = |t: f64| -> (f64, f64) {
        let (mut num, mut den) = (0f64, 0f64);
        for (uv, p) in &samples {
            let z = p[2] + t;
            let (a, b) = (p[0] / z, p[1] / z);
            num += a * uv[0] + b * uv[1];
            den += a * a + b * b;
        }
        let f = num / den.max(1e-12);
        let e = samples
            .iter()
            .map(|(uv, p)| {
                let z = p[2] + t;
                (f * p[0] / z - uv[0]).powi(2) + (f * p[1] / z - uv[1]).powi(2)
            })
            .sum();
        (e, f)
    };
    let lo = -zmin + 1e-3 * zmed;
    let hi = lo + 20.0 * zmed;
    let steps = 200;
    let mut best = (f64::MAX, lo);
    for k in 0..=steps {
        let t = lo + (hi - lo) * k as f64 / steps as f64;
        let e = cost(t).0;
        if e < best.0 {
            best = (e, t);
        }
    }
    let step = (hi - lo) / steps as f64;
    let (mut a, mut b) = ((best.1 - step).max(lo), best.1 + step);
    let g = 0.618_033_988_7;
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
    if !(focal.is_finite() && focal > 0.05) {
        return (1.0, 0.0);
    }
    (focal.min(20.0) as f32, shift as f32)
}

/// Mittelwert über ein Fenster (2r+1)² mit Summentabelle, am Rand verkleinert.
fn box_mean(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut s = vec![0f64; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0f64;
        for x in 0..w {
            row += v[y * w + x] as f64;
            s[(y + 1) * (w + 1) + x + 1] = s[y * (w + 1) + x + 1] + row;
        }
    }
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(h));
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(w));
            let sum = s[y1 * (w + 1) + x1] - s[y0 * (w + 1) + x1] - s[y1 * (w + 1) + x0]
                + s[y0 * (w + 1) + x0];
            out[y * w + x] = (sum / ((y1 - y0) * (x1 - x0)) as f64) as f32;
        }
    }
    out
}

/// Geführter Filter mit dem Farbbild als Führung: richtet die Felder an den
/// Kanten des Fotos aus.
fn guided(guide: &ImageF32, fields: &mut [Vec<f32>], r: usize, eps: f32) {
    let (w, h) = (guide.width, guide.height);
    let n = w * h;
    let ch: Vec<Vec<f32>> = (0..3)
        .map(|c| guide.data.iter().map(|p| p[c]).collect())
        .collect();
    let mean: Vec<Vec<f32>> = ch.iter().map(|c| box_mean(c, w, h, r)).collect();
    let prod = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).collect::<Vec<f32>>();
    let mut var = Vec::with_capacity(6);
    for (i, j) in [(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)] {
        let m = box_mean(&prod(&ch[i], &ch[j]), w, h, r);
        var.push(
            (0..n)
                .map(|k| m[k] - mean[i][k] * mean[j][k] + if i == j { eps } else { 0.0 })
                .collect::<Vec<f32>>(),
        );
    }
    // Inverse der 3×3-Kovarianz je Pixel (symmetrisch: 6 Werte)
    let inv: Vec<[f32; 6]> = (0..n)
        .map(|k| {
            let (a, b, c, d, e, f) = (
                var[0][k], var[1][k], var[2][k], var[3][k], var[4][k], var[5][k],
            );
            let i00 = d * f - e * e;
            let i01 = c * e - b * f;
            let i02 = b * e - c * d;
            let i11 = a * f - c * c;
            let i12 = b * c - a * e;
            let i22 = a * d - b * b;
            let det = a * i00 + b * i01 + c * i02;
            [i00, i01, i02, i11, i12, i22].map(|v| v / det)
        })
        .collect();
    for p in fields.iter_mut() {
        let mp = box_mean(p, w, h, r);
        let cov: Vec<Vec<f32>> = (0..3)
            .map(|c| {
                let m = box_mean(&prod(&ch[c], p), w, h, r);
                (0..n).map(|k| m[k] - mean[c][k] * mp[k]).collect()
            })
            .collect();
        let mut a = vec![vec![0f32; n]; 3];
        let mut b = vec![0f32; n];
        for k in 0..n {
            let m = inv[k];
            let cv = [cov[0][k], cov[1][k], cov[2][k]];
            let av = [
                m[0] * cv[0] + m[1] * cv[1] + m[2] * cv[2],
                m[1] * cv[0] + m[3] * cv[1] + m[4] * cv[2],
                m[2] * cv[0] + m[4] * cv[1] + m[5] * cv[2],
            ];
            for c in 0..3 {
                a[c][k] = av[c];
            }
            b[k] = mp[k] - av[0] * mean[0][k] - av[1] * mean[1][k] - av[2] * mean[2][k];
        }
        let ma: Vec<Vec<f32>> = a.iter().map(|x| box_mean(x, w, h, r)).collect();
        let mb = box_mean(&b, w, h, r);
        for k in 0..n {
            p[k] = ma[0][k] * ch[0][k] + ma[1][k] * ch[1][k] + ma[2][k] * ch[2][k] + mb[k];
        }
    }
}

/// Ausgleich dunkler Stellen: Wie viel heller ein typisch beleuchteter Teil
/// des Bildes ist als die Umgebung dieses Pixels (stark geglättet), gedämpft.
fn compensation(img: &ImageF32) -> Vec<f32> {
    let (w, h) = (img.width, img.height);
    let y: Vec<f32> = img
        .data
        .iter()
        .map(|p| {
            let l = p.map(lumenkorn_develop::color::srgb_to_linear);
            lumenkorn_develop::color::luma(l).max(1e-4).ln()
        })
        .collect();
    let sigma = COMP_SIGMA * w.max(h) as f32;
    // Gauß über dreimal Kastenfilter (r ≈ σ)
    let r = (sigma.round() as usize).max(1);
    let mut blurred = y;
    for _ in 0..3 {
        blurred = box_mean(&blurred, w, h, r);
    }
    let mut sorted = blurred.clone();
    sorted.sort_by(f32::total_cmp);
    let reference = sorted[sorted.len() * 3 / 4];
    blurred
        .iter()
        .map(|b| {
            (reference - b)
                .exp()
                .clamp(1.0 / COMP_MAX, COMP_MAX)
                .powf(COMP_POWER)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focal_and_shift_are_recovered() {
        // Ebene schräg im Raum, gesehen mit Brennweite 1,3 (lange Kante),
        // dann wie MoGe um 0,7 in der Tiefe verschoben
        let (w, h) = (96, 64);
        let (f, shift) = (1.3f32, 0.7f32);
        let long = w.max(h) as f32;
        let mut points = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let u = (x as f32 + 0.5 - w as f32 / 2.0) / long;
                let v = (y as f32 + 0.5 - h as f32 / 2.0) / long;
                let z = 3.0 + 0.8 * u + 0.3 * v;
                points.extend_from_slice(&[u / f * z, v / f * z, z - shift]);
            }
        }
        let mask = vec![1.0; w * h];
        let (fe, se) = focal_shift(&points, &mask, w, h);
        assert!((fe - f).abs() < 0.02, "Brennweite {fe}");
        assert!((se - shift).abs() < 0.02, "Verschiebung {se}");
    }

    #[test]
    fn guided_filter_follows_the_edges_of_the_guide() {
        // Führung: links dunkel, rechts hell; Feld: weiche Stufe daneben
        let (w, h) = (40, 20);
        let guide = ImageF32::from_fn(w, h, |x, _| if x < 20 { [0.1; 3] } else { [0.9; 3] });
        let mut f = vec![
            (0..w * h)
                .map(|i| ((i % w) as f32 - 14.0).clamp(0.0, 12.0) / 12.0)
                .collect::<Vec<f32>>(),
        ];
        guided(&guide, &mut f, 4, 1e-3);
        let at = |x: usize| f[0][10 * w + x];
        // Die Stufe sitzt danach an der Kante der Führung
        assert!(at(17) < 0.3 && at(22) > 0.7, "{} {}", at(17), at(22));
    }

    #[test]
    fn dark_surroundings_get_more_light_within_limits() {
        let img = ImageF32::from_fn(100, 50, |x, _| if x < 50 { [0.05; 3] } else { [0.6; 3] });
        let c = compensation(&img);
        assert!(c[25 * 100 + 10] > 1.5 && c[25 * 100 + 10] <= 2.0 + 1e-5);
        assert!((c[25 * 100 + 90] - 1.0).abs() < 0.05);
    }

    #[test]
    fn large_inputs_are_scaled_to_the_map_size() {
        let img = ImageF32::from_fn(3000, 2000, |x, _| [x as f32 / 3000.0; 3]);
        let s = fit(&img);
        assert_eq!((s.width, s.height), (1024, 683));
        assert!((s.get(512, 300)[0] - 0.5).abs() < 0.01);
    }
}

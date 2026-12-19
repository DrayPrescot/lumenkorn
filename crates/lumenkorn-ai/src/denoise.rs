//! KI-Rauschreduzierung mit DRUNet (Zhang et al., „Plug-and-Play Image
//! Restoration with Deep Denoiser Prior“, KAIR, MIT-Lizenz).
//!
//! - Das Modell wird aus den offiziellen PyTorch-Gewichten lokal als ONNX gebaut
//!   ([`build_drunet_onnx`]), es ist also kein inoffiziell gehostetes Modell nötig.
//! - DRUNet erwartet ein sRGB-kodiertes Bild und eine Rauschkarte σ. Lumenkorn
//!   schätzt σ abhängig von der Helligkeit aus dem Bild selbst – Kamerarauschen
//!   ist in dunklen Bereichen stärker.
//! - Große Bilder werden in überlappenden Kacheln verarbeitet.

use crate::accel::Model;
use crate::error::{Error, Result};
use crate::onnx_writer::{Attr, Dim, Graph, Initializer, Io, Node};
use crate::torch_legacy::{self, Tensor as TorchTensor};
use lumenkorn_develop::color::{self, luma};
use lumenkorn_develop::tr;
use ort::value::Tensor;
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Höchstbedarf an Arbeitsspeicher je Pixel neben dem Eingabebild: kodiertes
/// Bild (12 B), Halbauflösung (3 B), Ergebnis (12 B), dazu Zwischenpuffer.
const BYTES_PER_PIXEL: u64 = 32;

/// Prüft vorab, ob der freie Arbeitsspeicher für ein Bild dieser Größe reicht –
/// besser eine klare Meldung als ein Abbruch durch Speichermangel mitten im Lauf.
/// Ist der freie Speicher nicht zu ermitteln, wird nicht geprüft.
fn check_memory(w: usize, h: usize) -> Result<()> {
    let Some(free) = available_bytes() else {
        return Ok(());
    };
    let need = (w as u64)
        .saturating_mul(h as u64)
        .saturating_mul(BYTES_PER_PIXEL);
    if need > free {
        let (need_mb, free_mb) = (need >> 20, free >> 20);
        return Err(Error::OutOfMemory(tr!(
            "Das Bild ({w}×{h}) braucht etwa {need_mb} MB, frei sind {free_mb} MB. Bitte andere Programme schließen oder die Rauschreduzierung auf einem kleineren Ausschnitt anwenden.",
            "The image ({w}×{h}) needs about {need_mb} MB, {free_mb} MB are free. Close other programs or denoise a smaller crop."
        )));
    }
    Ok(())
}

/// Freier Arbeitsspeicher in Bytes (`None`: unbekannt, dann keine Prüfung).
fn available_bytes() -> Option<u64> {
    lumenkorn_develop::merge::available_bytes().map(|b| b as u64)
}

/// Kachelgröße auf der CPU (große Kacheln = wenig doppelt gerechneter Rand).
const TILE_CPU: usize = 1024;
/// Auf der GPU: 512 + Rand = 576² × 64 Kanäle × 4 Byte ≈ 85 MB pro Zwischenergebnis.
/// Das bleibt unter der Puffergrenze von 128 MB, die WebGPU auf jeder Karte
/// garantiert; größere Kacheln scheitern dort beim Anlegen der Shader.
const TILE_GPU: usize = 512;
const MARGIN: usize = 32;

// --- Modell bauen -------------------------------------------------------------

/// Baut DRUNet (UNetRes, 4 Stufen, je 4 Residualblöcke) als ONNX.
/// Eingänge: `image` [1,3,H,W] und `sigma` [1,1,H,W]; H, W Vielfache von 8.
pub fn build_drunet_onnx(pth: &[u8]) -> Result<Vec<u8>> {
    let sd: HashMap<String, TorchTensor> =
        torch_legacy::load_state_dict(pth)?.into_iter().collect();
    let mut g = Graph {
        nodes: vec![],
        initializers: vec![],
        inputs: vec![],
        outputs: vec![],
    };
    let mut n = 0usize;
    let mut name = |p: &str| {
        n += 1;
        format!("{p}{n}")
    };

    let weight = |g: &mut Graph, key: &str| -> Result<String> {
        let t = sd.get(key).ok_or_else(|| {
            Error::ModelFormat(tr!("Gewicht {key} fehlt", "Weight {key} missing"))
        })?;
        g.initializers.push(Initializer {
            name: key.to_string(),
            dims: t.shape.iter().map(|d| *d as i64).collect(),
            data: t.data.clone(),
        });
        Ok(key.to_string())
    };
    macro_rules! node {
        ($op:expr, [$($i:expr),*], $attrs:expr) => {{
            let out = name($op);
            g.nodes.push(Node { op: $op, inputs: vec![$($i.to_string()),*], output: out.clone(), attrs: $attrs });
            out
        }};
    }
    let conv_attrs = |stride: i64, pad: i64, k: i64| {
        vec![
            ("kernel_shape", Attr::Ints(vec![k, k])),
            ("strides", Attr::Ints(vec![stride, stride])),
            ("pads", Attr::Ints(vec![pad, pad, pad, pad])),
        ]
    };

    let x0 = node!("Concat", ["image", "sigma"], vec![("axis", Attr::Int(1))]);
    let w = weight(&mut g, "m_head.weight")?;
    let x1 = node!("Conv", [x0, w], conv_attrs(1, 1, 3));

    // Residualblock: x + conv(relu(conv(x)))
    let mut res = |g: &mut Graph, x: String, p: &str| -> Result<String> {
        let w0 = weight(g, &format!("{p}.res.0.weight"))?;
        let w2 = weight(g, &format!("{p}.res.2.weight"))?;
        let a = name("Conv");
        g.nodes.push(Node {
            op: "Conv",
            inputs: vec![x.clone(), w0],
            output: a.clone(),
            attrs: conv_attrs(1, 1, 3),
        });
        let r = name("Relu");
        g.nodes.push(Node {
            op: "Relu",
            inputs: vec![a],
            output: r.clone(),
            attrs: vec![],
        });
        let b = name("Conv");
        g.nodes.push(Node {
            op: "Conv",
            inputs: vec![r, w2],
            output: b.clone(),
            attrs: conv_attrs(1, 1, 3),
        });
        let s = name("Add");
        g.nodes.push(Node {
            op: "Add",
            inputs: vec![x, b],
            output: s.clone(),
            attrs: vec![],
        });
        Ok(s)
    };

    let mut down = |g: &mut Graph, mut x: String, p: &str| -> Result<String> {
        for i in 0..4 {
            x = res(g, x, &format!("{p}.{i}"))?;
        }
        let w = weight(g, &format!("{p}.4.weight"))?;
        let o = format!("{p}_down");
        g.nodes.push(Node {
            op: "Conv",
            inputs: vec![x, w],
            output: o.clone(),
            attrs: conv_attrs(2, 0, 2),
        });
        Ok(o)
    };
    let x2 = down(&mut g, x1.clone(), "m_down1")?;
    let x3 = down(&mut g, x2.clone(), "m_down2")?;
    let x4 = down(&mut g, x3.clone(), "m_down3")?;
    let mut x = x4.clone();
    for i in 0..4 {
        x = res(&mut g, x, &format!("m_body.{i}"))?;
    }

    let mut up = |g: &mut Graph, x: String, skip: &str, p: &str| -> Result<String> {
        let s = format!("{p}_in");
        g.nodes.push(Node {
            op: "Add",
            inputs: vec![x, skip.to_string()],
            output: s.clone(),
            attrs: vec![],
        });
        let w = weight(g, &format!("{p}.0.weight"))?;
        let mut y = format!("{p}_up");
        g.nodes.push(Node {
            op: "ConvTranspose",
            inputs: vec![s, w],
            output: y.clone(),
            attrs: vec![
                ("kernel_shape", Attr::Ints(vec![2, 2])),
                ("strides", Attr::Ints(vec![2, 2])),
            ],
        });
        for i in 1..5 {
            y = res(g, y, &format!("{p}.{i}"))?;
        }
        Ok(y)
    };
    x = up(&mut g, x, &x4, "m_up3")?;
    x = up(&mut g, x, &x3, "m_up2")?;
    x = up(&mut g, x, &x2, "m_up1")?;
    let s = node!("Add", [x, x1], vec![]);
    let w = weight(&mut g, "m_tail.weight")?;
    let out = node!("Conv", [s, w], conv_attrs(1, 1, 3));
    g.nodes.push(Node {
        op: "Identity",
        inputs: vec![out],
        output: "denoised".into(),
        attrs: vec![],
    });

    g.inputs = vec![
        Io {
            name: "image".into(),
            dims: vec![
                Dim::Fixed(1),
                Dim::Fixed(3),
                Dim::Named("d2"),
                Dim::Named("d3"),
            ],
        },
        Io {
            name: "sigma".into(),
            dims: vec![
                Dim::Fixed(1),
                Dim::Fixed(1),
                Dim::Named("d2"),
                Dim::Named("d3"),
            ],
        },
    ];
    g.outputs = vec![Io {
        name: "denoised".into(),
        dims: vec![
            Dim::Fixed(1),
            Dim::Fixed(3),
            Dim::Named("d2"),
            Dim::Named("d3"),
        ],
    }];
    Ok(crate::onnx_writer::encode(&g))
}

// --- Inferenz -----------------------------------------------------------------

pub struct Denoiser {
    session: Model,
}

/// Lineares RGB-Bild (szenenbezogen, Werte ≥ 0).
pub struct Rgb<'a> {
    pub width: usize,
    pub height: usize,
    pub data: &'a [[f32; 3]],
}

impl Denoiser {
    pub fn load(path: &Path) -> Result<Self> {
        Ok(Self {
            session: crate::accel::open_model(path)?,
        })
    }

    /// Ein Durchlauf auf sRGB-kodierten Daten (CHW) mit Rauschkarte; H, W Vielfache von 8.
    fn run(&self, image: Vec<f32>, sigma: Vec<f32>, h: usize, w: usize) -> Result<Vec<f32>> {
        let img = Tensor::from_array(([1usize, 3, h, w], image))?;
        let sig = Tensor::from_array(([1usize, 1, h, w], sigma))?;
        let mut s = self.session.lock();
        let out = s.run(vec![("image", img.into_dyn()), ("sigma", sig.into_dyn())])?;
        let (_, v) = out["denoised"].try_extract_tensor::<f32>()?;
        Ok(v.to_vec())
    }

    /// Rechnet das Modell auf der GPU?
    pub fn on_gpu(&self) -> bool {
        self.session.on_gpu()
    }

    /// Kachelgröße (ohne Rand) für ein Bild `w`×`h`: an kleine Bilder
    /// angepasst, Vielfache von 8 fürs Netz.
    fn tile_dims(&self, w: usize, h: usize) -> (usize, usize) {
        // Speicher-Sparmodus: kleinere Kacheln auch auf der CPU – je Kachel
        // ein Viertel der Zwischenergebnisse, dafür etwas mehr Rand
        let tile = if self.session.on_gpu() || lumenkorn_develop::low_memory() {
            TILE_GPU
        } else {
            TILE_CPU
        };
        (tile.min(w.div_ceil(8) * 8), tile.min(h.div_ceil(8) * 8))
    }

    /// Entrauscht ein lineares Bild. `strength` skaliert die geschätzte
    /// Rauschstärke (1,0 = geschätzt). Fortschritt als (fertig, gesamt).
    pub fn denoise(
        &self,
        img: &Rgb,
        strength: f32,
        progress: &dyn Fn(usize, usize),
        cancel: &AtomicBool,
    ) -> Result<Vec<[f32; 3]>> {
        let (w, h) = (img.width, img.height);
        check_memory(w, h)?;
        let gain = encoding_gain(img.data);
        let enc: Vec<[f32; 3]> = img
            .data
            .par_iter()
            .map(|p| p.map(|v| encode(v * gain)))
            .collect();

        // Rauschen echter Kameras ist durch das Demosaicing räumlich korreliert:
        // Die Schätzung in voller Auflösung sieht nur den feinen Anteil. Auf
        // halber Auflösung gemessen (×2 = gleichwertig in voller Auflösung)
        // kommt der gröbere Anteil hinzu – maßgeblich ist der größere Wert.
        let (hw, hh) = (w.div_ceil(2), h.div_ceil(2));
        let half = downsample2(&enc, w, h);
        let fine = estimate_noise(&enc, w, h);
        let coarse = estimate_noise(&half, hw, hh);
        let curve: [f32; BINS] = std::array::from_fn(|i| fine[i].max(2.0 * coarse[i]));
        log::info!(
            "Rauschschätzung (σ×255 je Helligkeitsstufe): fein {:?}, grob×2 {:?}",
            fine.map(|s| (s * 2550.0).round() / 10.0),
            coarse.map(|s| (s * 5100.0).round() / 10.0),
        );

        // Zwei Durchgänge: volle Auflösung für Helligkeit und Details, halbe
        // Auflösung für Farbrauschen (bunte Flecken sind grob und brauchen
        // mehr Kraft; dort kostet der Durchgang nur ein Viertel).
        let tiles = |w: usize, h: usize| {
            let (tw, th) = self.tile_dims(w, h);
            w.div_ceil(tw) * h.div_ceil(th)
        };
        let total = tiles(w, h) + tiles(hw, hh);
        let done = std::cell::Cell::new(0usize);
        let step = || {
            done.set(done.get() + 1);
            progress(done.get(), total);
        };
        progress(0, total);
        let mut full = self.run_tiled(
            &enc,
            w,
            h,
            &|y| sigma_at(&curve, y) * strength,
            &step,
            cancel,
        )?;
        // Speicher: `enc` (12 B/px) wird nicht mehr gebraucht – die Prüfung auf
        // den Kodierbereich unten rechnet aus dem Original nach.
        drop(enc);
        let chroma_sigma =
            |y: f32| (sigma_at(&coarse, y) * strength * CHROMA_BOOST).min(75.0 / 255.0);
        let half_out = self.run_tiled(&half, hw, hh, &chroma_sigma, &step, cancel)?;
        drop(half);

        // Zusammensetzen: Helligkeit aus der vollen Auflösung, Farbe aus der
        // halben (hochskaliert) plus deren feine Farbdetails aus der vollen.
        // Die hochskalierten Bilder werden nicht als Vollbild angelegt (je
        // 12 B/px), sondern pro Pixel bilinear aus der halben Auflösung gelesen;
        // das Ergebnis landet direkt in `full`.
        let full_half = downsample2(&full, w, h);
        let c = |p: [f32; 3]| [p[0] - luma(p), p[2] - luma(p)];
        full.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            let vy = UpAxis::new(y, hh);
            for (x, o) in row.iter_mut().enumerate() {
                let vx = UpAxis::new(x, hw);
                let i = y * w + x;
                let f = *o;
                let yl = luma(f);
                let (cf, cl, ch2) = (
                    c(f),
                    c(sample_up(&full_half, hw, vx, vy)),
                    c(sample_up(&half_out, hw, vx, vy)),
                );
                // Feine Farbdetails nur gedämpft übernehmen (dort steckt Restrauschen)
                let cr = ch2[0] + 0.5 * (cf[0] - cl[0]);
                let cb = ch2[1] + 0.5 * (cf[1] - cl[1]);
                let rgb = from_ycc(yl, cr, cb);
                let orig = img.data[i];
                for k in 0..3 {
                    o[k] = if encode(orig[k] * gain) >= 0.999 {
                        // Über dem Kodierbereich: Original behalten
                        orig[k]
                    } else {
                        srgb_decode(rgb[k].clamp(0.0, 1.0)) / gain
                    };
                }
            }
        });
        Ok(full)
    }

    /// Ein Durchgang des Netzes über ein kodiertes Bild, in Kacheln mit
    /// gespiegeltem Rand. `sigma_of(helligkeit)` liefert die Rauschstärke.
    fn run_tiled(
        &self,
        enc: &[[f32; 3]],
        w: usize,
        h: usize,
        sigma_of: &(dyn Fn(f32) -> f32 + Sync),
        step: &dyn Fn(),
        cancel: &AtomicBool,
    ) -> Result<Vec<[f32; 3]>> {
        let reflect = |i: isize, n: usize| -> usize {
            let n = n as isize;
            let mut i = i;
            if i < 0 {
                i = -i - 1;
            }
            if i >= n {
                i = 2 * n - i - 1;
            }
            i.clamp(0, n - 1) as usize
        };
        let (tile_w, tile_h) = self.tile_dims(w, h);
        let (tw, th) = (tile_w + 2 * MARGIN, tile_h + 2 * MARGIN);
        let n = tw * th;
        let mut out = vec![[0f32; 3]; w * h];
        for ty in 0..h.div_ceil(tile_h) {
            for tx in 0..w.div_ceil(tile_w) {
                if cancel.load(Ordering::Relaxed) {
                    return Err(Error::Cancelled);
                }
                let (x0, y0) = (tx * tile_w, ty * tile_h);
                let mut image = vec![0f32; 3 * n];
                let mut sigma = vec![0f32; n];
                let (r_slice, rest) = image.split_at_mut(n);
                let (g_slice, b_slice) = rest.split_at_mut(n);
                r_slice
                    .par_chunks_mut(tw)
                    .zip(g_slice.par_chunks_mut(tw))
                    .zip(b_slice.par_chunks_mut(tw))
                    .zip(sigma.par_chunks_mut(tw))
                    .enumerate()
                    .for_each(|(yy, (((rr, gg), bb), ss))| {
                        let sy = reflect(y0 as isize + yy as isize - MARGIN as isize, h);
                        for xx in 0..tw {
                            let sx = reflect(x0 as isize + xx as isize - MARGIN as isize, w);
                            let p = enc[sy * w + sx];
                            rr[xx] = p[0];
                            gg[xx] = p[1];
                            bb[xx] = p[2];
                            ss[xx] = sigma_of(luma(p));
                        }
                    });
                let res = self.run(image, sigma, th, tw)?;
                let copy_h = tile_h.min(h - y0);
                let copy_w = tile_w.min(w - x0);
                out[y0 * w..(y0 + copy_h) * w]
                    .par_chunks_mut(w)
                    .enumerate()
                    .for_each(|(yy, line)| {
                        for xx in 0..copy_w {
                            let i = (yy + MARGIN) * tw + xx + MARGIN;
                            line[x0 + xx] = [res[i], res[n + i], res[2 * n + i]];
                        }
                    });
                step();
            }
        }
        Ok(out)
    }
}

/// Wie viel kräftiger das Farbrauschen behandelt wird als die Helligkeit.
const CHROMA_BOOST: f32 = 2.0;

/// Aus Helligkeit und den Differenzen R−Y, B−Y zurück nach RGB.
#[inline]
fn from_ycc(y: f32, cr: f32, cb: f32) -> [f32; 3] {
    let r = y + cr;
    let b = y + cb;
    let g = (y - 0.2126 * r - 0.0722 * b) / 0.7152;
    [r, g, b]
}

/// 2×2-Mittel (halbe Auflösung, aufgerundet), zeilenweise parallel.
fn downsample2(img: &[[f32; 3]], w: usize, h: usize) -> Vec<[f32; 3]> {
    let (hw, hh) = (w.div_ceil(2), h.div_ceil(2));
    let mut out = vec![[0f32; 3]; hw * hh];
    out.par_chunks_mut(hw).enumerate().for_each(|(y, row)| {
        for (x, o) in row.iter_mut().enumerate() {
            let mut s = [0f32; 3];
            let mut n = 0.0;
            for dy in 0..2 {
                for dx in 0..2 {
                    let (sx, sy) = (2 * x + dx, 2 * y + dy);
                    if sx < w && sy < h {
                        let p = img[sy * w + sx];
                        for c in 0..3 {
                            s[c] += p[c];
                        }
                        n += 1.0;
                    }
                }
            }
            *o = s.map(|v| v / n);
        }
    });
    debug_assert_eq!(out.len(), hw * hh);
    out
}

/// Position einer vollen Koordinate im halb aufgelösten Bild
/// (Pixelmitten übereinander): Nachbarn `i0`, `i1` und Gewicht `t`.
#[derive(Clone, Copy)]
struct UpAxis {
    i0: usize,
    i1: usize,
    t: f32,
}

impl UpAxis {
    #[inline]
    fn new(v: usize, half_len: usize) -> Self {
        let f = ((v as f32 + 0.5) / 2.0 - 0.5).clamp(0.0, (half_len - 1) as f32);
        let i0 = f as usize;
        Self {
            i0,
            i1: (i0 + 1).min(half_len - 1),
            t: f - i0 as f32,
        }
    }
}

/// Bilinear hochskalierter Wert an einer vollen Position – rechnet genau wie
/// ein vorab hochskaliertes Vollbild, ohne es anzulegen.
#[inline]
fn sample_up(img: &[[f32; 3]], hw: usize, x: UpAxis, y: UpAxis) -> [f32; 3] {
    let (a, b) = (img[y.i0 * hw + x.i0], img[y.i0 * hw + x.i1]);
    let (c, d) = (img[y.i1 * hw + x.i0], img[y.i1 * hw + x.i1]);
    [0, 1, 2].map(|k| {
        let top = a[k] + (b[k] - a[k]) * x.t;
        let bot = c[k] + (d[k] - c[k]) * x.t;
        top + (bot - top) * y.t
    })
}

/// Reglerwert „Stärke“ (0–100) → Faktor auf die geschätzte Rauschstärke:
/// 0 → 0,75×, 50 → 1,5×, 100 → 3× (logarithmisch).
pub fn strength_factor(slider: f32) -> f32 {
    0.75 * 4f32.powf(slider.clamp(0.0, 100.0) / 100.0)
}

/// Verstärkung, damit fast alle Werte in 0…1 liegen (RAWs haben Reserven über 1).
fn encoding_gain(data: &[[f32; 3]]) -> f32 {
    let step = (data.len() / 200_000).max(1);
    let mut m: Vec<f32> = data
        .iter()
        .step_by(step)
        .map(|p| p[0].max(p[1]).max(p[2]))
        .collect();
    if m.is_empty() {
        return 1.0;
    }
    let k = (((m.len() as f32) * 0.999) as usize).min(m.len() - 1);
    let v = *m.select_nth_unstable_by(k, |a, b| a.total_cmp(b)).1;
    1.0 / v.max(1.0)
}

/// sRGB-Kodierung über die Tabelle aus `lumenkorn_develop::color`
/// (≈ 30× schneller als `powf`, Abweichung < 3e-4 – weit unter einer
/// 8-Bit-Stufe, auf die das Netz trainiert ist).
#[inline]
fn encode(v: f32) -> f32 {
    color::linear_to_srgb(v)
}

/// sRGB-Dekodierung (0…1) per linearer Interpolation in der 16-Bit-Tabelle
/// aus `lumenkorn_develop::color`. Bei 65 536 Stützstellen liegt der
/// Interpolationsfehler unter 1e-9 – praktisch exakt, aber ohne `powf`.
#[inline]
pub(crate) fn srgb_decode(v: f32) -> f32 {
    let lut = color::srgb_decode_lut_u16();
    let f = v.clamp(0.0, 1.0) * 65535.0;
    let i = (f as usize).min(65534);
    let t = f - i as f32;
    lut[i] + (lut[i + 1] - lut[i]) * t
}

const BINS: usize = 8;

/// Rauschstärke je Helligkeitsstufe (σ in 0…1), robust über den Median des
/// Laplace-Filters (Immerkær). Kanten verfälschen den Median kaum.
pub fn estimate_noise(enc: &[[f32; 3]], w: usize, h: usize) -> [f32; BINS] {
    let mut samples: Vec<Vec<f32>> = vec![Vec::new(); BINS];
    let step = ((w * h) / 400_000).max(1);
    let mut k = 0;
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            k += 1;
            if k % step != 0 {
                continue;
            }
            let at = |dx: isize, dy: isize, c: usize| {
                enc[(y as isize + dy) as usize * w + (x as isize + dx) as usize][c]
            };
            let mut laps = [0f32; 3];
            // Helligkeit aus dem 3×3-Mittel: der verrauschte Einzelwert würde
            // dunkle Pixel mit positivem Rauschen in hellere Stufen schieben.
            let mut mean = 0f32;
            for (c, lap) in laps.iter_mut().enumerate() {
                let l = at(-1, -1, c) - 2.0 * at(0, -1, c) + at(1, -1, c) - 2.0 * at(-1, 0, c)
                    + 4.0 * at(0, 0, c)
                    - 2.0 * at(1, 0, c)
                    + at(-1, 1, c)
                    - 2.0 * at(0, 1, c)
                    + at(1, 1, c);
                *lap = l.abs();
                let mut box3 = 0.0;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        box3 += at(dx, dy, c);
                    }
                }
                mean += box3 / 27.0;
            }
            let b = ((mean * BINS as f32) as usize).min(BINS - 1);
            samples[b].extend(laps);
        }
    }
    // Median |L| → σ: L hat bei Gaußrauschen die Standardabweichung 6σ;
    // Faktor 1,4826 rechnet den Median des Betrags in eine Standardabweichung um.
    let mut curve = [f32::NAN; BINS];
    for (i, s) in samples.iter_mut().enumerate() {
        if s.len() >= 600 {
            let mid = s.len() / 2;
            let (_, m, _) = s.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
            curve[i] = 1.4826 * *m / 6.0;
        }
    }
    // Lücken auffüllen
    let known: Vec<(usize, f32)> = curve
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, v)| v.is_finite())
        .collect();
    if known.is_empty() {
        return [5.0 / 255.0; BINS];
    }
    for (i, slot) in curve.iter_mut().enumerate() {
        if !slot.is_finite() {
            *slot = known
                .iter()
                .min_by_key(|(j, _)| (*j as isize - i as isize).unsigned_abs())
                .unwrap()
                .1;
        }
    }
    curve.map(|v| v.clamp(0.0, 75.0 / 255.0))
}

#[inline]
fn sigma_at(curve: &[f32; BINS], y: f32) -> f32 {
    let f = (y * BINS as f32 - 0.5).clamp(0.0, (BINS - 1) as f32);
    let i = f as usize;
    let j = (i + 1).min(BINS - 1);
    curve[i] + (curve[j] - curve[i]) * (f - i as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_estimate_matches_known_sigma() {
        // Glatter Verlauf plus bekanntes Gaußrauschen
        let (w, h) = (400, 300);
        let mut seed = 12345u64;
        let mut gauss = || {
            // Box-Muller
            let mut u = || {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((seed >> 11) as f32 / (1u64 << 53) as f32).max(1e-7)
            };
            let (a, b) = (u(), u());
            (-2.0 * a.ln()).sqrt() * (2.0 * std::f32::consts::PI * b).cos()
        };
        let sigma = 10.0 / 255.0;
        let data: Vec<[f32; 3]> = (0..w * h)
            .map(|i| {
                let base = 0.2 + 0.6 * (i % w) as f32 / w as f32;
                [
                    base + sigma * gauss(),
                    base + sigma * gauss(),
                    base + sigma * gauss(),
                ]
            })
            .collect();
        let curve = estimate_noise(&data, w, h);
        let mid = curve[4];
        assert!(
            (mid - sigma).abs() < sigma * 0.35,
            "geschätzt {} statt {}",
            mid * 255.0,
            sigma * 255.0
        );
    }

    #[test]
    fn follows_brightness_dependent_noise() {
        // Wie bei hoher ISO: Rauschen in den Schatten doppelt so stark
        let (w, h) = (600, 400);
        let mut seed = 99u64;
        let mut gauss = || {
            let mut u = || {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((seed >> 11) as f32 / (1u64 << 53) as f32).max(1e-7)
            };
            let (a, b) = (u(), u());
            (-2.0 * a.ln()).sqrt() * (2.0 * std::f32::consts::PI * b).cos()
        };
        let sig = |v: f32| (6.0 + 12.0 * (1.0 - v)) / 255.0;
        let data: Vec<[f32; 3]> = (0..w * h)
            .map(|i| {
                let base = 0.15 + 0.7 * (i % w) as f32 / w as f32;
                [0, 1, 2].map(|_| base + sig(base) * gauss())
            })
            .collect();
        let curve = estimate_noise(&data, w, h);
        for (bin, v) in [(2usize, 0.3f32), (6, 0.8)] {
            let truth = sig(v);
            assert!(
                (curve[bin] - truth).abs() < truth * 0.25,
                "Stufe {bin}: {} statt {}",
                curve[bin] * 255.0,
                truth * 255.0
            );
        }
    }

    /// Frühere Variante: hochskaliertes Vollbild (Referenz für `sample_up`).
    fn upsample2_reference(
        img: &[[f32; 3]],
        hw: usize,
        hh: usize,
        w: usize,
        h: usize,
    ) -> Vec<[f32; 3]> {
        let mut out = vec![[0f32; 3]; w * h];
        for y in 0..h {
            let fy = ((y as f32 + 0.5) / 2.0 - 0.5).clamp(0.0, (hh - 1) as f32);
            let y0 = fy as usize;
            let y1 = (y0 + 1).min(hh - 1);
            let ty = fy - y0 as f32;
            for x in 0..w {
                let fx = ((x as f32 + 0.5) / 2.0 - 0.5).clamp(0.0, (hw - 1) as f32);
                let x0 = fx as usize;
                let x1 = (x0 + 1).min(hw - 1);
                let tx = fx - x0 as f32;
                let (a, b) = (img[y0 * hw + x0], img[y0 * hw + x1]);
                let (c, d) = (img[y1 * hw + x0], img[y1 * hw + x1]);
                out[y * w + x] = [0, 1, 2].map(|k| {
                    let top = a[k] + (b[k] - a[k]) * tx;
                    let bot = c[k] + (d[k] - c[k]) * tx;
                    top + (bot - top) * ty
                });
            }
        }
        out
    }

    #[test]
    fn sample_up_matches_full_upsample() {
        // ungerade und gerade Größen, inkl. 1 Pixel breit/hoch
        let mut s = 5u64;
        for (w, h) in [(7usize, 5usize), (8, 6), (1, 9), (9, 1), (33, 17)] {
            let (hw, hh) = (w.div_ceil(2), h.div_ceil(2));
            let half: Vec<[f32; 3]> = (0..hw * hh)
                .map(|_| {
                    [0, 1, 2].map(|_| {
                        s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
                        (s >> 40) as f32 / 16_777_216.0
                    })
                })
                .collect();
            let reference = upsample2_reference(&half, hw, hh, w, h);
            for y in 0..h {
                for x in 0..w {
                    let v = sample_up(&half, hw, UpAxis::new(x, hw), UpAxis::new(y, hh));
                    assert_eq!(v, reference[y * w + x], "{w}×{h} bei ({x},{y})");
                }
            }
        }
    }

    #[test]
    fn transfer_matches_powf() {
        // Tabellen statt powf: Abweichung weit unter einer 8-Bit-Stufe
        let enc = |v: f32| {
            if v <= 0.0031308 {
                v * 12.92
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            }
        };
        let dec = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        for i in 0..=100_000 {
            let v = i as f32 / 100_000.0;
            assert!((encode(v) - enc(v)).abs() < 3e-4, "encode {v}");
            assert!((srgb_decode(v) - dec(v)).abs() < 1e-6, "decode {v}");
        }
    }

    #[test]
    fn transfer_roundtrip() {
        for i in 0..=100 {
            let v = i as f32 / 100.0;
            assert!((srgb_decode(encode(v)) - v).abs() < 1e-4);
        }
    }
}

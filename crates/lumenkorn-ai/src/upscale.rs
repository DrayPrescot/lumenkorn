//! Super-Auflösung mit 2xNomosUni_compact_multijpg_ldl (Philip Hofmann, CC BY
//! 4.0), einem SRVGGNetCompact aus Real-ESRGAN (Xintao Wang et al., BSD-3).
//!
//! - Das Modell wird aus den Original-Gewichten (safetensors) lokal als ONNX
//!   gebaut ([`build_compact_onnx`]): 17 Faltungen 3×3 mit PReLU, eine
//!   Schlussfaltung auf 3·s² Kanäle, Pixel-Shuffle (`DepthToSpace`), dazu das
//!   auf nächste Nachbarn vergrößerte Eingangsbild. Dieses Vergrößern steckt als
//!   1×1-Faltung vor dem Pixel-Shuffle (beides linear): Der Graph braucht nur
//!   Conv, Relu, Sub, Mul, Add und DepthToSpace.
//! - PReLU steht nicht als `PRelu` im Graphen: Das kann die WebGPU-Laufzeit
//!   nicht, und das ganze Modell lief deshalb auf der CPU (1.2.14/1.2.15).
//!   Modelle aus diesen Fassungen baut [`rebuild_onnx`] aus ihren eigenen
//!   Gewichten neu.
//! - Kacheln, Kodierung und Rückprojektion: `lumenkorn_develop::superres`.

use crate::accel::Model;
use crate::error::{Error, Result};
use crate::onnx_writer::{Attr, Dim, Graph, Initializer, Io, Node};
use lumenkorn_develop::tr;
use ort::value::Tensor;
use std::collections::HashMap;
use std::path::Path;

/// Größter safetensors-Kopf (echte haben wenige KB)
const MAX_HEADER: u64 = 1 << 20;
/// Größter einzelner Tensor (Werte)
const MAX_TENSOR: usize = 1 << 24;

/// Ein Tensor aus einer safetensors-Datei
struct Weight {
    shape: Vec<usize>,
    data: Vec<f32>,
}

fn format_err(what: &str) -> Error {
    Error::ModelFormat(tr!(
        "Gewichte unlesbar: {what}",
        "Weights not readable: {what}"
    ))
}

/// safetensors lesen (nur F32): 8 Byte Kopflänge, JSON-Kopf, Daten. Jede
/// Angabe des Kopfes wird gegen die Dateigröße geprüft.
fn read_safetensors(b: &[u8]) -> Result<HashMap<String, Weight>> {
    let n = u64::from_le_bytes(
        b.get(..8)
            .ok_or_else(|| format_err("Kopf"))?
            .try_into()
            .unwrap(),
    );
    if n > MAX_HEADER || 8 + n > b.len() as u64 {
        return Err(format_err("Kopf"));
    }
    let head: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(&b[8..8 + n as usize]).map_err(|e| format_err(&e.to_string()))?;
    let data = &b[8 + n as usize..];
    let mut out = HashMap::new();
    for (name, v) in head {
        if name == "__metadata__" {
            continue;
        }
        let dtype = v.get("dtype").and_then(|d| d.as_str());
        let numbers = |key: &str| -> Option<Vec<usize>> {
            v.get(key)?
                .as_array()?
                .iter()
                .map(|x| x.as_u64().map(|x| x as usize))
                .collect()
        };
        let (shape, offs) = (numbers("shape"), numbers("data_offsets"));
        let (Some("F32"), Some(shape), Some(offs)) = (dtype, shape, offs) else {
            return Err(format_err(&name));
        };
        let count = shape
            .iter()
            .try_fold(1usize, |a, d| a.checked_mul(*d))
            .filter(|c| *c <= MAX_TENSOR)
            .ok_or_else(|| format_err(&name))?;
        let [start, end] = offs[..] else {
            return Err(format_err(&name));
        };
        let raw = data
            .get(start..end)
            .filter(|r| r.len() == count * 4)
            .ok_or_else(|| format_err(&name))?;
        let values = raw
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        out.insert(
            name,
            Weight {
                shape,
                data: values,
            },
        );
    }
    Ok(out)
}

/// Größte Modelldatei, aus der [`rebuild_onnx`] liest (echte: 2,4 MB)
const MAX_ONNX: usize = 64 << 20;

/// Ein Feld einer Protobuf-Nachricht: Zahl (varint) oder Bytes
enum Field<'a> {
    Int(u64),
    Bytes(&'a [u8]),
}

fn varint(b: &mut &[u8]) -> Option<u64> {
    let mut v = 0u64;
    for i in 0..10 {
        let (&byte, rest) = b.split_first()?;
        *b = rest;
        v |= u64::from(byte & 0x7f) << (7 * i);
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Die Felder einer Protobuf-Nachricht der Reihe nach (Nummer, Wert). Jede
/// Länge wird gegen den Rest geprüft; nach einem Fehler ist Schluss.
fn fields(mut b: &[u8]) -> impl Iterator<Item = Result<(u64, Field<'_>)>> {
    std::iter::from_fn(move || {
        if b.is_empty() {
            return None;
        }
        let mut next = || -> Option<(u64, Field<'_>)> {
            let key = varint(&mut b)?;
            let value = match key & 7 {
                0 => Field::Int(varint(&mut b)?),
                wire @ (1 | 2 | 5) => {
                    let n = match wire {
                        1 => 8,
                        5 => 4,
                        _ => usize::try_from(varint(&mut b)?).ok()?,
                    };
                    let (v, rest) = b.split_at_checked(n)?;
                    b = rest;
                    Field::Bytes(v)
                }
                _ => return None,
            };
            Some((key >> 3, value))
        };
        let field = next();
        Some(field.ok_or_else(|| {
            b = &[];
            format_err("ONNX")
        }))
    })
}

/// `body.<Zahl>.weight` oder `body.<Zahl>.bias`
fn is_weight(name: &str) -> bool {
    name.strip_prefix("body.")
        .and_then(|r| {
            r.strip_suffix(".weight")
                .or_else(|| r.strip_suffix(".bias"))
        })
        .is_some_and(|i| !i.is_empty() && i.bytes().all(|c| c.is_ascii_digit()))
}

/// Liest die Gewichte (`body.*`) aus einem Modell, das [`build_compact_onnx`]
/// gebaut hat – auch aus einer älteren Fassung des Graphen. Feldnummern wie in
/// `onnx_writer` (ModelProto 7 = Graph, GraphProto 5 = Initializer,
/// TensorProto 1 = Form, 2 = Typ, 8 = Name, 9 = Rohdaten).
fn read_onnx_weights(b: &[u8]) -> Result<HashMap<String, Weight>> {
    if b.len() > MAX_ONNX {
        return Err(format_err("ONNX"));
    }
    let mut out = HashMap::new();
    for f in fields(b) {
        let (7, Field::Bytes(graph)) = f? else {
            continue;
        };
        for f in fields(graph) {
            let (5, Field::Bytes(tensor)) = f? else {
                continue;
            };
            let (mut name, mut dims, mut ty, mut raw) = (None, Vec::new(), 0, None);
            for f in fields(tensor) {
                match f? {
                    (1, Field::Int(d)) if dims.len() < 8 => {
                        dims.push(usize::try_from(d).map_err(|_| format_err("ONNX"))?)
                    }
                    (1, _) => return Err(format_err("ONNX")),
                    (2, Field::Int(t)) => ty = t,
                    (8, Field::Bytes(n)) => name = Some(String::from_utf8_lossy(n).into_owned()),
                    (9, Field::Bytes(r)) => raw = Some(r),
                    _ => {}
                }
            }
            let Some(name) = name.filter(|n| is_weight(n)) else {
                continue;
            };
            // Nur FLOAT mit Rohdaten, wie `onnx_writer` sie schreibt
            let (1, Some(raw)) = (ty, raw) else {
                return Err(format_err(&name));
            };
            // PReLU-Steigungen stehen als [C,1,1] im Graphen, in den Gewichten als [C]
            if let [c, 1, 1] = dims[..] {
                dims = vec![c];
            }
            dims.iter()
                .try_fold(1usize, |a, d| a.checked_mul(*d))
                .filter(|c| *c <= MAX_TENSOR && c * 4 == raw.len())
                .ok_or_else(|| format_err(&name))?;
            let data = raw
                .chunks_exact(4)
                .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect();
            out.insert(name, Weight { shape: dims, data });
        }
    }
    Ok(out)
}

/// Baut das Netz als ONNX. Eingang `image` [1,3,H,W] (sRGB 0…1), Ausgang
/// `upscaled` [1,3,sH,sW]. Liefert das Modell und den Faktor `s`.
pub fn build_compact_onnx(safetensors: &[u8]) -> Result<(Vec<u8>, usize)> {
    build_graph(read_safetensors(safetensors)?)
}

/// Baut ein früher gebautes Modell (z. B. mit `PRelu` aus 1.2.14/1.2.15) aus
/// seinen eigenen Gewichten neu, wie [`build_compact_onnx`] es heute baut.
pub fn rebuild_onnx(onnx: &[u8]) -> Result<(Vec<u8>, usize)> {
    build_graph(read_onnx_weights(onnx)?)
}

fn build_graph(sd: HashMap<String, Weight>) -> Result<(Vec<u8>, usize)> {
    let mut g = Graph {
        nodes: vec![],
        initializers: vec![],
        inputs: vec![],
        outputs: vec![],
    };
    let conv3 = || {
        vec![
            ("kernel_shape", Attr::Ints(vec![3, 3])),
            ("strides", Attr::Ints(vec![1, 1])),
            ("pads", Attr::Ints(vec![1, 1, 1, 1])),
        ]
    };
    let mut x = "image".to_string();
    let mut last_out = 0usize;
    let mut i = 0;
    loop {
        let key = format!("body.{i}.weight");
        let Some(w) = sd.get(&key) else { break };
        match w.shape.len() {
            // Faltung 3×3 mit Bias
            4 => {
                let [out_ch, in_ch, 3, 3] = w.shape[..] else {
                    return Err(format_err(&key));
                };
                let bias_key = format!("body.{i}.bias");
                let bias = sd
                    .get(&bias_key)
                    .filter(|b| b.shape == [out_ch])
                    .ok_or_else(|| format_err(&bias_key))?;
                if i == 0 && in_ch != 3 {
                    return Err(format_err(&key));
                }
                g.initializers.push(Initializer {
                    name: key.clone(),
                    dims: w.shape.iter().map(|d| *d as i64).collect(),
                    data: w.data.clone(),
                });
                g.initializers.push(Initializer {
                    name: bias_key.clone(),
                    dims: vec![out_ch as i64],
                    data: bias.data.clone(),
                });
                let o = format!("conv{i}");
                g.nodes.push(Node {
                    op: "Conv",
                    inputs: vec![x, key, bias_key],
                    output: o.clone(),
                    attrs: conv3(),
                });
                x = o;
                last_out = out_ch;
            }
            // PReLU je Kanal als Relu(x) + a·(x − Relu(x)). Das ist genau
            // PReLU (x − Relu(x) ist exakt min(x, 0)), aber ohne `PRelu`, das
            // die WebGPU-Laufzeit nicht kann. Steigung als [C,1,1] zum
            // Verrechnen mit [N,C,H,W].
            1 => {
                let c = w.shape[0];
                g.initializers.push(Initializer {
                    name: key.clone(),
                    dims: vec![c as i64, 1, 1],
                    data: w.data.clone(),
                });
                let [pos, neg, leak, o] =
                    ["relu", "neg", "leak", "prelu"].map(|s| format!("{s}{i}"));
                let mut op = |op, inputs: &[&str], output: &str| {
                    g.nodes.push(Node {
                        op,
                        inputs: inputs.iter().map(|s| s.to_string()).collect(),
                        output: output.to_string(),
                        attrs: vec![],
                    })
                };
                op("Relu", &[&x], &pos);
                op("Sub", &[&x, &pos], &neg);
                op("Mul", &[&neg, &key], &leak);
                op("Add", &[&pos, &leak], &o);
                x = o;
            }
            _ => return Err(format_err(&key)),
        }
        i += 1;
    }
    // Schlussfaltung: 3·s² Kanäle
    let scale = (1..=4)
        .find(|s| 3 * s * s == last_out)
        .ok_or_else(|| format_err("Faktor"))?;
    if i < 3 {
        return Err(format_err("zu wenige Schichten"));
    }
    // Nächster Nachbar als 1×1-Faltung: Kanal c·s²+k bekommt Eingangskanal c
    let s2 = scale * scale;
    let mut rep = vec![0f32; 3 * s2 * 3];
    for c in 0..3 {
        for k in 0..s2 {
            rep[(c * s2 + k) * 3 + c] = 1.0;
        }
    }
    g.initializers.push(Initializer {
        name: "nearest".into(),
        dims: vec![(3 * s2) as i64, 3, 1, 1],
        data: rep,
    });
    g.nodes.push(Node {
        op: "Conv",
        inputs: vec!["image".into(), "nearest".into()],
        output: "base".into(),
        attrs: vec![("kernel_shape", Attr::Ints(vec![1, 1]))],
    });
    g.nodes.push(Node {
        op: "Add",
        inputs: vec![x, "base".into()],
        output: "sum".into(),
        attrs: vec![],
    });
    g.nodes.push(Node {
        op: "DepthToSpace",
        inputs: vec!["sum".into()],
        output: "upscaled".into(),
        attrs: vec![
            ("blocksize", Attr::Int(scale as i64)),
            ("mode", Attr::Str("CRD")),
        ],
    });
    g.inputs = vec![Io {
        name: "image".into(),
        dims: vec![
            Dim::Fixed(1),
            Dim::Fixed(3),
            Dim::Named("h"),
            Dim::Named("w"),
        ],
    }];
    g.outputs = vec![Io {
        // Eigene Namen: Die Ausgabe ist größer als die Eingabe. Mit denselben
        // Namen wie dort scheiterte die WebGPU-Laufzeit beim Wiederverwenden
        // des Puffers („Shape mismatch attempting to re-use buffer“).
        name: "upscaled".into(),
        dims: vec![
            Dim::Fixed(1),
            Dim::Fixed(3),
            Dim::Named("h2"),
            Dim::Named("w2"),
        ],
    }];
    Ok((crate::onnx_writer::encode(&g), scale))
}

pub struct Upscaler {
    session: Model,
}

impl Upscaler {
    pub fn load(path: &Path) -> Result<Self> {
        Ok(Self {
            session: crate::accel::open_model(path)?,
        })
    }

    pub fn on_gpu(&self) -> bool {
        self.session.on_gpu()
    }

    /// Ein Durchlauf: kanalweise Eingabe 3×`h`×`w` (sRGB 0…1), Ausgabe
    /// 3×2h×2w.
    pub fn run(&self, image: Vec<f32>, w: usize, h: usize) -> Result<Vec<f32>> {
        let img = Tensor::from_array(([1usize, 3, h, w], image))?;
        let mut s = self.session.lock();
        let out = s.run(vec![("image", img.into_dyn())])?;
        let (_, v) = out["upscaled"].try_extract_tensor::<f32>()?;
        Ok(v.to_vec())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// safetensors-Datei aus (Name, Form, Werte)
    pub(crate) fn safetensors(tensors: &[(&str, Vec<usize>, Vec<f32>)]) -> Vec<u8> {
        let mut head = serde_json::Map::new();
        let mut data = Vec::new();
        for (name, shape, values) in tensors {
            let start = data.len();
            data.extend(values.iter().flat_map(|v| v.to_le_bytes()));
            head.insert(
                name.to_string(),
                serde_json::json!({ "dtype": "F32", "shape": shape, "data_offsets": [start, data.len()] }),
            );
        }
        let head = serde_json::to_vec(&head).unwrap();
        let mut out = (head.len() as u64).to_le_bytes().to_vec();
        out.extend(head);
        out.extend(data);
        out
    }

    /// Kleines Netz mit festen Pseudozufallsgewichten: 3 → 4 → 4 → 12 Kanäle
    pub(crate) fn tiny() -> Vec<(&'static str, Vec<usize>, Vec<f32>)> {
        let mut seed = 1u32;
        let mut r = |n: usize| -> Vec<f32> {
            (0..n)
                .map(|_| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (seed >> 8) as f32 / (1 << 24) as f32 - 0.5
                })
                .collect()
        };
        vec![
            ("body.0.weight", vec![4, 3, 3, 3], r(108)),
            ("body.0.bias", vec![4], r(4)),
            ("body.1.weight", vec![4], r(4)),
            ("body.2.weight", vec![4, 4, 3, 3], r(144)),
            ("body.2.bias", vec![4], r(4)),
            ("body.3.weight", vec![4], r(4)),
            ("body.4.weight", vec![12, 4, 3, 3], r(432)),
            ("body.4.bias", vec![12], r(12)),
        ]
    }

    /// Naive Rechnung des Netzes (wie PyTorch), zum Vergleich mit ONNX
    pub(crate) fn reference(
        weights: &[(&str, Vec<usize>, Vec<f32>)],
        x: &[f32],
        w: usize,
        h: usize,
    ) -> Vec<f32> {
        let get = |n: &str| {
            weights
                .iter()
                .find(|t| t.0 == n)
                .map(|t| (t.1.clone(), t.2.clone()))
                .unwrap()
        };
        let conv = |inp: &[f32], cin: usize, wt: &[f32], b: &[f32], cout: usize| {
            let mut out = vec![0f32; cout * w * h];
            for o in 0..cout {
                for y in 0..h {
                    for xx in 0..w {
                        let mut s = b[o];
                        for c in 0..cin {
                            for ky in 0..3 {
                                for kx in 0..3 {
                                    let (sy, sx) = (
                                        y as isize + ky as isize - 1,
                                        xx as isize + kx as isize - 1,
                                    );
                                    if sy < 0 || sx < 0 || sy >= h as isize || sx >= w as isize {
                                        continue;
                                    }
                                    s += wt[((o * cin + c) * 3 + ky) * 3 + kx]
                                        * inp[c * w * h + sy as usize * w + sx as usize];
                                }
                            }
                        }
                        out[o * w * h + y * w + xx] = s;
                    }
                }
            }
            out
        };
        let prelu = |v: &mut [f32], a: &[f32]| {
            for (c, ch) in v.chunks_mut(w * h).enumerate() {
                for p in ch {
                    if *p < 0.0 {
                        *p *= a[c];
                    }
                }
            }
        };
        let (_, w0) = get("body.0.weight");
        let (_, b0) = get("body.0.bias");
        let mut a = conv(x, 3, &w0, &b0, 4);
        prelu(&mut a, &get("body.1.weight").1);
        let mut a = conv(&a, 4, &get("body.2.weight").1, &get("body.2.bias").1, 4);
        prelu(&mut a, &get("body.3.weight").1);
        let a = conv(&a, 4, &get("body.4.weight").1, &get("body.4.bias").1, 12);
        // Pixel-Shuffle (CRD) plus nächster Nachbar
        let (w2, h2) = (w * 2, h * 2);
        let mut out = vec![0f32; 3 * w2 * h2];
        for c in 0..3 {
            for y in 0..h2 {
                for xx in 0..w2 {
                    let k = (y % 2) * 2 + xx % 2;
                    out[c * w2 * h2 + y * w2 + xx] = a[(c * 4 + k) * w * h + (y / 2) * w + xx / 2]
                        + x[c * w * h + (y / 2) * w + xx / 2];
                }
            }
        }
        out
    }

    /// Mit echter ONNX Runtime (`LUMENKORN_TEST_ORT`): Das gebaute Netz rechnet
    /// genau wie die Referenz (PReLU, Pixel-Shuffle, nächster Nachbar). Mit
    /// `LUMENKORN_TEST_SR` (Pfad der echten safetensors-Datei) auch das echte
    /// Modell: endliche Werte, doppelte Größe, ungefähr das Eingangsbild.
    #[test]
    fn onnx_matches_reference_with_runtime() {
        let Ok(lib) = std::env::var("LUMENKORN_TEST_ORT") else {
            return;
        };
        crate::runtime::init(Path::new(&lib)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let weights = tiny();
        let (onnx, _) = build_compact_onnx(&safetensors(&weights)).unwrap();
        let path = dir.path().join("tiny.onnx");
        std::fs::write(&path, onnx).unwrap();
        let up = Upscaler::load(&path).unwrap();
        let (w, h) = (7, 5);
        let x: Vec<f32> = (0..3 * w * h)
            .map(|i| ((i * 37) % 101) as f32 / 100.0)
            .collect();
        let got = up.run(x.clone(), w, h).unwrap();
        let want = reference(&weights, &x, w, h);
        assert_eq!(got.len(), want.len());
        let worst = got
            .iter()
            .zip(&want)
            .map(|(a, b)| (a - b).abs())
            .fold(0f32, f32::max);
        assert!(worst < 1e-4, "{worst}");

        let Ok(real) = std::env::var("LUMENKORN_TEST_SR") else {
            return;
        };
        let (onnx, scale) = build_compact_onnx(&std::fs::read(real).unwrap()).unwrap();
        assert_eq!(scale, 2);
        let path = dir.path().join("real.onnx");
        std::fs::write(&path, onnx).unwrap();
        let up = Upscaler::load(&path).unwrap();
        let (w, h) = (64, 48);
        let x: Vec<f32> = (0..3 * w * h)
            .map(|i| 0.3 + 0.4 * (((i % w) as f32) / w as f32))
            .collect();
        let t = std::time::Instant::now();
        let y = up.run(x.clone(), w, h).unwrap();
        eprintln!(
            "echtes Modell: {w}×{h} in {:.1?}, GPU {}",
            t.elapsed(),
            up.on_gpu()
        );
        assert_eq!(y.len(), 3 * w * h * 4);
        assert!(y.iter().all(|v| v.is_finite()));
        // Glatter Verlauf bleibt ein glatter Verlauf
        let mean_in = x.iter().sum::<f32>() / x.len() as f32;
        let mean_out = y.iter().sum::<f32>() / y.len() as f32;
        assert!((mean_in - mean_out).abs() < 0.03, "{mean_in} {mean_out}");
    }

    /// Ein Modell wie aus 1.2.14/1.2.15: Gewichte mit PReLU-Steigungen als
    /// [C,1,1] neben einem `PRelu`-Knoten (die Knoten liest `rebuild_onnx` nicht)
    pub(crate) fn old_model(weights: &[(&str, Vec<usize>, Vec<f32>)]) -> Vec<u8> {
        let initializers = weights
            .iter()
            .map(|(name, shape, data)| Initializer {
                name: name.to_string(),
                dims: match shape[..] {
                    [c] if name.ends_with(".weight") => vec![c as i64, 1, 1],
                    _ => shape.iter().map(|d| *d as i64).collect(),
                },
                data: data.clone(),
            })
            .chain([Initializer {
                name: "nearest".into(),
                dims: vec![12, 3, 1, 1],
                data: vec![0.0; 36],
            }])
            .collect();
        crate::onnx_writer::encode(&Graph {
            nodes: vec![Node {
                op: "PRelu",
                inputs: vec!["conv0".into(), "body.1.weight".into()],
                output: "prelu1".into(),
                attrs: vec![],
            }],
            initializers,
            inputs: vec![],
            outputs: vec![],
        })
    }

    #[test]
    fn rebuilds_older_models_without_prelu() {
        let fresh = build_compact_onnx(&safetensors(&tiny())).unwrap();
        let old = old_model(&tiny());
        assert!(old.windows(5).any(|w| w == b"PRelu"));
        // Aus dem alten Modell entsteht genau das heutige, und das bleibt so
        assert_eq!(rebuild_onnx(&old).unwrap(), fresh);
        assert_eq!(rebuild_onnx(&fresh.0).unwrap(), fresh);
        // Kaputte Dateien: abgeschnitten, Unsinn, riesige Längenangabe, zu groß
        assert!(rebuild_onnx(&old[..old.len() - 7]).is_err());
        assert!(rebuild_onnx(b"\x3a\xff\xff\xff\xff\xff\xff\xff\xff\x7f").is_err());
        assert!(rebuild_onnx(&[0xff; 64]).is_err());
        assert!(rebuild_onnx(b"").is_err(), "keine Gewichte");
        assert!(rebuild_onnx(&vec![0u8; MAX_ONNX + 1]).is_err());
        // Form passt nicht zu den Daten
        let mut t = tiny();
        t[2].1 = vec![2, 2];
        assert!(rebuild_onnx(&old_model(&t)).is_err());
        assert!(is_weight("body.12.bias") && !is_weight("body..weight"));
        assert!(!is_weight("body.1.weight.x") && !is_weight("nearest"));
    }

    #[test]
    fn builds_the_graph_and_checks_the_weights() {
        let (onnx, scale) = build_compact_onnx(&safetensors(&tiny())).unwrap();
        assert_eq!(scale, 2);
        assert!(onnx.len() > 2000);
        // Kein `PRelu`: sonst rechnet das Modell mit WebGPU nur auf der CPU
        assert!(!onnx.windows(5).any(|w| w == b"PRelu"));
        // Kaputte Dateien: abgeschnitten, falsche Form, fehlender Bias, Unsinn
        let good = safetensors(&tiny());
        assert!(build_compact_onnx(&good[..good.len() - 4]).is_err());
        assert!(build_compact_onnx(b"\xff\xff\xff\xff\xff\xff\xff\x7f{}").is_err());
        let mut t = tiny();
        t[1].1 = vec![5];
        assert!(build_compact_onnx(&safetensors(&t)).is_err());
        let mut t = tiny();
        t.retain(|x| x.0 != "body.2.bias");
        assert!(build_compact_onnx(&safetensors(&t)).is_err());
        let mut t = tiny();
        t[6].1 = vec![10, 4, 3, 3];
        t[6].2.truncate(360);
        t[7].1 = vec![10];
        t[7].2.truncate(10);
        assert!(
            build_compact_onnx(&safetensors(&t)).is_err(),
            "10 Kanäle: kein Faktor"
        );
    }
}

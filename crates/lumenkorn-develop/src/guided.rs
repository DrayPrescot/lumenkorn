//! Geführter Filter (He, Sun, Tang 2010): glättet ein Feld, lässt aber Kanten
//! stehen, wo das Führungsbild Kanten hat. Für die Oberflächenkarte der
//! Neubelichtung (Führung: Foto) und ihre Schlagschatten (Führung: Karte).

use crate::ImageF32;
use rayon::prelude::*;

/// Mittelwert über ein Fenster (2r+1)² mit Summentabelle, am Rand verkleinert.
pub fn box_mean(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut s = vec![0f64; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0f64;
        for x in 0..w {
            row += v[y * w + x] as f64;
            s[(y + 1) * (w + 1) + x + 1] = s[y * (w + 1) + x + 1] + row;
        }
    }
    let mut out = vec![0f32; w * h];
    out.par_chunks_mut(w.max(1))
        .enumerate()
        .for_each(|(y, line)| {
            let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(h));
            for (x, o) in line.iter_mut().enumerate() {
                let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(w));
                let sum = s[y1 * (w + 1) + x1] - s[y0 * (w + 1) + x1] - s[y1 * (w + 1) + x0]
                    + s[y0 * (w + 1) + x0];
                *o = (sum / ((y1 - y0) * (x1 - x0)) as f64) as f32;
            }
        });
    out
}

/// Glättet die Felder (je w×h wie `guide`) entlang der Kanten der
/// dreikanaligen Führung. `r` = Fensterradius, `eps` = wie stark Kanten
/// der Führung zählen müssen (kleiner: mehr Kanten bleiben).
pub fn guided(guide: &ImageF32, fields: &mut [Vec<f32>], r: usize, eps: f32) {
    let (w, h) = (guide.width, guide.height);
    let n = w * h;
    let ch: Vec<Vec<f32>> = (0..3)
        .map(|c| guide.data.par_iter().map(|p| p[c]).collect())
        .collect();
    let mean: Vec<Vec<f32>> = ch.iter().map(|c| box_mean(c, w, h, r)).collect();
    let mut tmp = vec![0f32; n];
    let fill_prod = |out: &mut [f32], a: &[f32], b: &[f32]| {
        out.par_iter_mut()
            .zip(a.par_iter().zip(b.par_iter()))
            .for_each(|(o, (&x, &y))| *o = x * y);
    };
    let mut var = Vec::with_capacity(6);
    for (i, j) in [(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)] {
        fill_prod(&mut tmp, &ch[i], &ch[j]);
        let mut m = box_mean(&tmp, w, h, r);
        let bias = if i == j { eps } else { 0.0 };
        m.par_iter_mut()
            .zip(mean[i].par_iter().zip(mean[j].par_iter()))
            .for_each(|(v, (&mi, &mj))| *v = *v - mi * mj + bias);
        var.push(m);
    }
    // Inverse der 3×3-Kovarianz je Pixel (symmetrisch: 6 Werte)
    let inv: Vec<[f32; 6]> = (0..n)
        .into_par_iter()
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
    let mut a = [vec![0f32; n], vec![0f32; n], vec![0f32; n]];
    let mut b = vec![0f32; n];
    for p in fields.iter_mut() {
        let mp = box_mean(p, w, h, r);
        let mut cov = Vec::with_capacity(3);
        for c in 0..3 {
            fill_prod(&mut tmp, &ch[c], p);
            let mut m = box_mean(&tmp, w, h, r);
            m.par_iter_mut()
                .zip(mean[c].par_iter().zip(mp.par_iter()))
                .for_each(|(v, (&mc, &mk))| *v -= mc * mk);
            cov.push(m);
        }
        let (a0, a12) = a.split_at_mut(1);
        let (a1, a2) = a12.split_at_mut(1);
        a0[0]
            .par_iter_mut()
            .zip(a1[0].par_iter_mut())
            .zip(a2[0].par_iter_mut())
            .zip(b.par_iter_mut())
            .enumerate()
            .for_each(|(k, (((o0, o1), o2), ob))| {
                let m = inv[k];
                let cv = [cov[0][k], cov[1][k], cov[2][k]];
                let av = [
                    m[0] * cv[0] + m[1] * cv[1] + m[2] * cv[2],
                    m[1] * cv[0] + m[3] * cv[1] + m[4] * cv[2],
                    m[2] * cv[0] + m[4] * cv[1] + m[5] * cv[2],
                ];
                *o0 = av[0];
                *o1 = av[1];
                *o2 = av[2];
                *ob = mp[k] - av[0] * mean[0][k] - av[1] * mean[1][k] - av[2] * mean[2][k];
            });
        let ma: Vec<Vec<f32>> = a.iter().map(|x| box_mean(x, w, h, r)).collect();
        let mb = box_mean(&b, w, h, r);
        p.par_iter_mut().enumerate().for_each(|(k, out)| {
            *out = ma[0][k] * ch[0][k] + ma[1][k] * ch[1][k] + ma[2][k] * ch[2][k] + mb[k];
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn box_mean_shrinks_the_window_at_the_border() {
        let v: Vec<f32> = (0..12).map(|i| i as f32).collect();
        let m = box_mean(&v, 4, 3, 1);
        // Ecke: Mittel aus 0, 1, 4, 5
        assert!((m[0] - 2.5).abs() < 1e-6);
        // Mitte (1,1): Mittel aus 0…2, 4…6, 8…10
        assert!((m[5] - 5.0).abs() < 1e-6);
    }
}

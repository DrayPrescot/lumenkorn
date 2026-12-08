import { describe, expect, it } from "vitest";
import { PARADE_COLS, PARADE_LEVELS, countPixels, paradeLayout, paradeRgba } from "./histogram";

/** Bild w×h: links rot, rechts blau */
function redBlue(w: number, h: number): Uint8ClampedArray {
  const px = new Uint8ClampedArray(w * h * 4);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4;
      px.set(x < w / 2 ? [255, 0, 0, 255] : [0, 0, 255, 255], i);
    }
  }
  return px;
}

describe("countPixels", () => {
  it("zählt Histogramm und Parade in einem Durchgang", () => {
    const w = 2 * PARADE_COLS;
    const b = countPixels(redBlue(w, 4), w, 4, true);
    const p = b.parade!;
    expect(b.bins[0][255]).toBe(w * 2);
    expect(b.bins[2][0]).toBe(w * 2);
    // Alles ist Rot oder Blau auf voller Stärke: zählt als ausgebrannt
    expect(b.clipHigh).toBe(1);
    const lane = PARADE_LEVELS * PARADE_COLS;
    const top = (PARADE_LEVELS - 1) * PARADE_COLS;
    // Rote Spur: links ganz oben, rechts ganz unten
    expect(p.counts[top + 0]).toBe(8);
    expect(p.counts[0 + PARADE_COLS - 1]).toBe(8);
    // Blaue Spur umgekehrt
    expect(p.counts[2 * lane + 0]).toBe(8);
    expect(p.counts[2 * lane + top + PARADE_COLS - 1]).toBe(8);
    // Jede Spalte fasst zwei Bildspalten mit je vier Pixeln
    expect([...p.column].every((n) => n === 8)).toBe(true);
  });

  it("zählt die Parade nur, wenn sie verlangt ist", () => {
    const a = countPixels(redBlue(256, 4), 256, 4);
    const b = countPixels(redBlue(256, 4), 256, 4, true);
    expect(a.parade).toBeNull();
    expect(a.bins).toEqual(b.bins);
    expect(a.clipHigh).toBe(b.clipHigh);
  });

  it("zählt bei schmalen Bildern jedes Pixel genau einmal", () => {
    const p = countPixels(redBlue(3, 2), 3, 2, true).parade!;
    const sum = p.column.reduce((a, n) => a + n, 0);
    expect(sum).toBe(6);
    expect(p.column[0]).toBe(2);
  });

  it("verkraftet ein leeres Bild", () => {
    const b = countPixels(new Uint8ClampedArray(0), 0, 0, true);
    expect(b.clipLow).toBe(0);
    expect(paradeRgba(b.parade!, paradeLayout(300, 100)).data.length).toBeGreaterThan(0);
  });
});

describe("paradeLayout", () => {
  it("folgt der Anzeige bis zur gezählten Auflösung", () => {
    const small = paradeLayout(300, 100);
    expect(3 * small.cols + 2 * small.gap).toBeLessThanOrEqual(300);
    expect(small.levels).toBe(100);
    const big = paradeLayout(3000, 900);
    expect(big.cols).toBe(PARADE_COLS);
    expect(big.levels).toBe(PARADE_LEVELS);
    // Auch winzige oder noch nicht gemessene Flächen ergeben ein Bild
    const none = paradeLayout(0, 0);
    expect(none.cols).toBeGreaterThan(0);
    expect(none.levels).toBeGreaterThan(0);
  });
});

describe("paradeRgba", () => {
  const layout = { cols: 128, levels: 128, gap: 4 };

  it("zeichnet die Spuren nebeneinander, hell oben", () => {
    const img = paradeRgba(countPixels(redBlue(256, 4), 256, 4, true).parade!, layout);
    expect(img.width).toBe(3 * 128 + 2 * 4);
    expect(img.height).toBe(128);
    const alpha = (x: number, row: number) => img.data[(row * img.width + x) * 4 + 3];
    const red = (x: number, row: number) => img.data[(row * img.width + x) * 4];
    const blueLane = 2 * (128 + 4);
    // Rote Spur: linke Spalte oben voll, rechte Spalte unten voll
    expect(alpha(0, 0)).toBeGreaterThan(200);
    expect(alpha(127, 127)).toBeGreaterThan(200);
    // Auf einem Drittel der Höhe nichts (dort keine Hilfslinie)
    expect(alpha(0, 43)).toBe(0);
    // Blaue Spur: rechte Spalte oben
    expect(alpha(blueLane + 127, 0)).toBeGreaterThan(200);
    // Die Lücke zwischen den Spuren bleibt leer
    expect(alpha(129, 0)).toBe(0);
    // Die rote Spur ist rötlich
    expect(red(0, 0)).toBeGreaterThan(img.data[2]);
  });

  it("fasst beim Verkleinern zusammen, ohne Helligkeit zu verlieren", () => {
    const p = countPixels(redBlue(256, 4), 256, 4, true).parade!;
    const img = paradeRgba(p, { cols: 32, levels: 40, gap: 2 });
    expect(img.width).toBe(3 * 32 + 2 * 2);
    expect(img.height).toBe(40);
    // Ganz oben links (Rot, volle Stärke) bleibt voll
    expect(img.data[3]).toBeGreaterThan(200);
  });

  it("zeigt Hilfslinien, wo kein Bildinhalt liegt", () => {
    const img = paradeRgba(countPixels(redBlue(256, 4), 256, 4, true).parade!, layout);
    const half = Math.round(0.5 * 127);
    const a = img.data[(half * img.width + 5) * 4 + 3];
    expect(a).toBeGreaterThan(0);
    expect(a).toBeLessThan(60);
  });
});

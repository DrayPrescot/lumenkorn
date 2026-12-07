import { describe, expect, it } from "vitest";
import { PARADE_COLS, PARADE_GAP, PARADE_LEVELS, countPixels, paradeRgba } from "./histogram";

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
    const b = countPixels(redBlue(256, 4), 256, 4, true);
    const p = b.parade!;
    expect(b.bins[0][255]).toBe(512);
    expect(b.bins[2][0]).toBe(512);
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
    expect(paradeRgba(b.parade!).data.length).toBeGreaterThan(0);
  });
});

describe("paradeRgba", () => {
  it("zeichnet die Spuren nebeneinander, hell oben", () => {
    const img = paradeRgba(countPixels(redBlue(256, 4), 256, 4, true).parade!);
    expect(img.width).toBe(3 * PARADE_COLS + 2 * PARADE_GAP);
    expect(img.height).toBe(PARADE_LEVELS);
    const alpha = (x: number, row: number) => img.data[(row * img.width + x) * 4 + 3];
    const red = (x: number, row: number) => img.data[(row * img.width + x) * 4];
    const blueLane = 2 * (PARADE_COLS + PARADE_GAP);
    // Rote Spur: linke Spalte oben voll, rechte Spalte unten voll
    expect(alpha(0, 0)).toBeGreaterThan(200);
    expect(alpha(PARADE_COLS - 1, PARADE_LEVELS - 1)).toBeGreaterThan(200);
    // In der Mitte der Höhe nichts (keine Hilfslinie dort: Zeile 1/3)
    expect(alpha(0, Math.round(PARADE_LEVELS / 3))).toBe(0);
    // Blaue Spur: rechte Spalte oben
    expect(alpha(blueLane + PARADE_COLS - 1, 0)).toBeGreaterThan(200);
    // Die Lücke zwischen den Spuren bleibt leer
    expect(alpha(PARADE_COLS + 1, 0)).toBe(0);
    // Die rote Spur ist rötlich
    expect(red(0, 0)).toBeGreaterThan(img.data[2]);
  });

  it("zeigt Hilfslinien, wo kein Bildinhalt liegt", () => {
    const img = paradeRgba(countPixels(redBlue(256, 4), 256, 4, true).parade!);
    const half = Math.round(0.5 * (PARADE_LEVELS - 1));
    const a = img.data[(half * img.width + 5) * 4 + 3];
    expect(a).toBeGreaterThan(0);
    expect(a).toBeLessThan(60);
  });
});

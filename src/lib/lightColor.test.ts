import { describe, expect, it } from "vitest";
import {
  channelTrack,
  DISTANCE_MAX,
  DISTANCE_MIN,
  DISTANCE_SCALE,
  KELVIN_MAX,
  KELVIN_MIN,
  lampCss,
  lightCss,
  MIRED_SCALE,
  parseHex,
  toHex,
} from "./lightColor";

const rgb = (s: string) => s.match(/\d+/g)!.map(Number);

describe("Lampenfarbe", () => {
  it("ist bei 5500 K weiß, darunter warm, darüber kühl", () => {
    expect(lightCss(5500)).toBe("rgb(255 255 255)");
    const [r, , b] = rgb(lightCss(3000));
    expect(r).toBeGreaterThan(b);
    const [r2, , b2] = rgb(lightCss(10000));
    expect(b2).toBeGreaterThan(r2);
  });

  it("bleibt außerhalb der Grenzen gültig", () => {
    for (const k of [0, 500, 50000]) for (const v of rgb(lightCss(k))) expect(v).toBeGreaterThanOrEqual(0);
  });
});

describe("RGB-Farbe der Lampe", () => {
  it("zeigt Kelvin oder RGB, je nach Wahl", () => {
    expect(lampCss({ kelvin: 3000, useRgb: false, rgb: [0, 0, 255] })).toBe(lightCss(3000));
    expect(lampCss({ kelvin: 3000, useRgb: true, rgb: [0, 0, 255] })).toBe("rgb(0 0 255)");
  });

  it("streckt dunkle Farben für die Anzeige auf den hellsten Kanal", () => {
    expect(lampCss({ kelvin: 5500, useRgb: true, rgb: [64, 32, 0] })).toBe("rgb(255 128 0)");
    expect(lampCss({ kelvin: 5500, useRgb: true, rgb: [0, 0, 0] })).toBe("rgb(0 0 0)");
  });

  it("liest und schreibt Hex", () => {
    expect(toHex([255, 128, 0])).toBe("#ff8000");
    expect(toHex([300, -4, 15.6])).toBe("#ff0010");
    expect(parseHex("#FF8000")).toEqual([255, 128, 0]);
    expect(parseHex(" ff8000 ")).toEqual([255, 128, 0]);
    expect(parseHex("#f80")).toEqual([255, 136, 0]);
    for (const bad of ["", "#ff80", "#gg0000", "ff80000", "rot"]) expect(parseHex(bad)).toBeNull();
  });

  it("färbt die Schiene eines Kanals von 0 bis 255", () => {
    expect(channelTrack([10, 20, 30], 1)).toBe("linear-gradient(to right, rgb(10 0 30), rgb(10 255 30))");
  });
});

describe("Skalen der Regler", () => {
  it("bilden die Grenzen auf 0 und 1 ab und kehren sich um", () => {
    for (const [s, lo, hi] of [
      [MIRED_SCALE, KELVIN_MIN, KELVIN_MAX],
      [DISTANCE_SCALE, DISTANCE_MIN, DISTANCE_MAX],
    ] as const) {
      expect(s.to(lo)).toBeCloseTo(0);
      expect(s.to(hi)).toBeCloseTo(1);
      for (const v of [lo, (lo + hi) / 3, hi]) expect(s.from(s.to(v))).toBeCloseTo(v);
    }
    expect(DISTANCE_SCALE.from(DISTANCE_SCALE.to(0))).toBeCloseTo(0);
    expect(DISTANCE_SCALE.from(DISTANCE_SCALE.to(-2))).toBeCloseTo(-2);
  });

  it("gibt dem Bereich nahe am Ziel mehr Weg", () => {
    const near = DISTANCE_SCALE.to(1) - DISTANCE_SCALE.to(0);
    const far = DISTANCE_SCALE.to(10) - DISTANCE_SCALE.to(9);
    expect(near).toBeGreaterThan(far * 3);
  });
});

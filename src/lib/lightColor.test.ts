import { describe, expect, it } from "vitest";
import { DISTANCE_MAX, DISTANCE_MIN, DISTANCE_SCALE, KELVIN_MAX, KELVIN_MIN, lightCss, MIRED_SCALE } from "./lightColor";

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

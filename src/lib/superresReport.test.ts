import { describe, expect, it } from "vitest";
import type { SuperresPlan, SuperresProgress } from "./api";
import { dims, estimate, finishedMessage, megapixels } from "./superresReport";

const plan = (p: Partial<SuperresPlan>): SuperresPlan => ({
  id: 1,
  before: [6000, 4000],
  after: [12000, 8000],
  inputPixels: 24e6,
  cropped: false,
  perspective: false,
  tooLarge: false,
  ...p,
});

const progress = (p: Partial<SuperresProgress>): SuperresProgress => ({
  done: 0,
  total: 0,
  current: null,
  tilesDone: 0,
  tilesTotal: 0,
  created: [],
  failed: [],
  finished: true,
  cancelled: false,
  ...p,
});

describe("superresReport", () => {
  it("schätzt die Größe nach dem, was das Modell rechnet", () => {
    const e = estimate([
      plan({}),
      plan({ id: 2, cropped: true, before: [3000, 2000], after: [6000, 4000], inputPixels: 6e6 }),
      plan({ id: 3, tooLarge: true, inputPixels: 60e6 }),
      plan({ id: 4, before: null, after: null, inputPixels: null }),
    ]);
    expect([e.ok, e.tooLarge, e.cropped]).toEqual([3, 1, 1]);
    // 24 MP und ein unbekanntes (wie 24 MP) → 96 MP zu 4 Byte, dazu der Zuschnitt mit 6 MP
    expect(e.bytes).toBe((2 * 24e6 + 6e6) * 4 * 4);
  });

  it("schreibt Größen lesbar", () => {
    expect(dims([12000, 8000])).toMatch(/^12[.,]000 × 8[.,]000$/);
    expect(megapixels([12000, 8000])).toBe("96");
    expect(megapixels([3000, 2000])).toBe("6");
    expect(megapixels([2500, 1500])).toMatch(/^3[.,]8$/);
  });

  it("meldet Erfolg, Fehler und Abbruch", () => {
    const ok = finishedMessage(progress({ total: 2, created: [5, 6] }));
    expect(ok.error).toBe(false);
    expect(ok.text).toContain("2");
    const bad = finishedMessage(progress({ total: 2, created: [5], failed: ["a.cr3: zu groß", "b.cr3: kaputt"] }));
    expect(bad.error).toBe(true);
    expect(bad.text).toContain("a.cr3: zu groß");
    expect(bad.text).not.toContain("b.cr3");
    expect(finishedMessage(progress({ cancelled: true })).text.length).toBeGreaterThan(0);
    expect(finishedMessage(progress({})).text.length).toBeGreaterThan(0);
  });
});

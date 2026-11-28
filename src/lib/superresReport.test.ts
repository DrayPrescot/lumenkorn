import { describe, expect, it } from "vitest";
import type { SuperresProgress } from "./api";
import { estimate, finishedMessage, MAX_INPUT_PIXELS } from "./superresReport";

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
  it("schätzt die Größe und zählt zu große Fotos", () => {
    const e = estimate([
      { width: 6000, height: 4000 },
      { width: 10000, height: 6000 },
      { width: null, height: null },
    ]);
    expect(e.ok).toBe(2);
    expect(e.tooLarge).toBe(1);
    // 24 MP → 96 MP zu 4 Byte, zweimal
    expect(e.bytes).toBe(2 * 24e6 * 4 * 4);
    expect(estimate([{ width: MAX_INPUT_PIXELS, height: 1 }]).tooLarge).toBe(0);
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

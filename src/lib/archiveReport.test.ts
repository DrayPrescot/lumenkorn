import { describe, expect, it } from "vitest";
import type { ArchiveProgress } from "./api";
import { bytes, estimateText, finishedMessage, savedPercent } from "./archiveReport";

const progress = (p: Partial<ArchiveProgress>): ArchiveProgress => ({
  done: 0,
  total: 0,
  current: null,
  failed: [],
  archived: 0,
  kept: 0,
  before: 0,
  after: 0,
  checking: false,
  duplicates: 0,
  duplicateBytes: 0,
  finished: true,
  cancelled: false,
  ...p,
});

describe("archiveReport", () => {
  it("rechnet die Ersparnis", () => {
    expect(savedPercent(1000, 250)).toBe(75);
    expect(savedPercent(0, 0)).toBe(0);
    expect(savedPercent(3, 2)).toBe(33);
  });

  it("beschreibt die geschätzte Größe je Stufe", () => {
    expect(estimateText(10_000_000_000, 2_400_000_000)).toMatch(/^etwa 2[.,]4 GB, 76 % kleiner$/);
    expect(estimateText(5_000_000, 5_000_000)).toBe("bleibt etwa gleich groß");
  });

  it("zeigt Größen mit passender Einheit", () => {
    expect(bytes(2_500_000_000)).toMatch(/^2[.,]5 GB$/);
    expect(bytes(34_000_000)).toBe("34 MB");
    expect(bytes(12_000)).toBe("12 KB");
    expect(bytes(10)).toBe("1 KB");
  });

  it("meldet Erfolg mit Zahlen und Größen", () => {
    const m = finishedMessage(progress({ total: 3, archived: 2, kept: 1, before: 40_000_000, after: 10_000_000 }));
    expect(m.error).toBe(false);
    expect(m.text).toContain("2");
    expect(m.text).toContain("40 MB");
    expect(m.text).toContain("10 MB");
    expect(m.text).toContain("75");
  });

  it("meldet Fehler mit dem ersten Grund", () => {
    const m = finishedMessage(progress({ total: 2, archived: 1, before: 2_000_000, after: 1_000_000, failed: ["a.cr3: kaputt", "b.cr3: auch"] }));
    expect(m.error).toBe(true);
    expect(m.text).toContain("a.cr3: kaputt");
    expect(m.text).not.toContain("b.cr3");
  });

  it("nennt entfernte doppelte Dateien, auch ohne Archivieren", () => {
    const m = finishedMessage(progress({ duplicates: 3, duplicateBytes: 12_000_000 }));
    expect(m.error).toBe(false);
    expect(m.text).toBe("3 doppelte Dateien entfernt (12 MB).");
    const both = finishedMessage(progress({ archived: 1, before: 4_000_000, after: 1_000_000, duplicates: 1, duplicateBytes: 2_000_000 }));
    expect(both.text).toContain("1 doppelte Datei entfernt (2 MB).");
    expect(both.text).toContain("75");
  });

  it("sagt etwas, auch wenn nichts zu tun war oder abgebrochen wurde", () => {
    expect(finishedMessage(progress({})).text.length).toBeGreaterThan(0);
    const c = finishedMessage(progress({ cancelled: true }));
    expect(c.error).toBe(false);
    expect(c.text.length).toBeGreaterThan(0);
  });
});

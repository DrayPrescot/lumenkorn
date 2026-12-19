import { describe, expect, it } from "vitest";
import { activeTier, tierDownload } from "./animalTier";

const st = (t2: boolean, t3: boolean, ready = true) => ({ animalsReady: ready, animalsTier2Ready: t2, animalsTier3Ready: t3 });

describe("Tierarten-Liste", () => {
  it("lädt nur, was für die gewählte Stufe fehlt", () => {
    expect(tierDownload(1, st(false, false))).toBeNull();
    expect(tierDownload(2, st(false, false))).toBe("animalsTier2");
    expect(tierDownload(2, st(true, false))).toBeNull();
    expect(tierDownload(3, st(true, false))).toBe("animalsTier3");
    expect(tierDownload(3, st(false, true))).toBeNull();
  });

  it("nimmt die mitgelieferte Liste, solange die gewählte fehlt", () => {
    expect(activeTier(1, st(true, true))).toBe(1);
    expect(activeTier(2, st(false, false))).toBe(1);
    expect(activeTier(2, st(true, false))).toBe(2);
    expect(activeTier(3, st(true, false))).toBe(1);
    expect(activeTier(3, st(false, true))).toBe(3);
    // Ohne BioCLIP bestimmt CLIP, keine Liste gilt
    expect(activeTier(3, st(true, true, false))).toBeNull();
  });
});

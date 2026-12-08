import { describe, expect, it } from "vitest";
import { DEVELOP, INFO, MAIN_MIN, SIDEBAR, clampSize, panelWidths } from "./panes";

describe("clampSize", () => {
  it("nimmt den Standard für fehlende oder kaputte Werte", () => {
    expect(clampSize(undefined, SIDEBAR)).toBe(SIDEBAR.def);
    expect(clampSize("300", SIDEBAR)).toBe(SIDEBAR.def);
    expect(clampSize(NaN, SIDEBAR)).toBe(SIDEBAR.def);
    expect(clampSize(Infinity, SIDEBAR)).toBe(SIDEBAR.def);
  });

  it("hält gespeicherte Werte in den Grenzen", () => {
    expect(clampSize(10, SIDEBAR)).toBe(SIDEBAR.min);
    expect(clampSize(5000, SIDEBAR)).toBe(SIDEBAR.max);
    expect(clampSize(300.4, SIDEBAR)).toBe(300);
    // Zusätzliche Grenze (schmales Fenster), aber nie unter das Minimum
    expect(clampSize(400, SIDEBAR, 250)).toBe(250);
    expect(clampSize(400, SIDEBAR, 50)).toBe(SIDEBAR.min);
  });
});

describe("panelWidths", () => {
  it("übernimmt die gespeicherten Breiten bei großem Fenster", () => {
    const w = panelWidths(1920, 300, 500, DEVELOP, true);
    expect(w).toMatchObject({ sidebar: 300, panel: 500 });
    expect(w.panelMax).toBe(DEVELOP.max);
  });

  it("lässt der Bildfläche ihren Platz", () => {
    const w = panelWidths(1200, 440, 640, DEVELOP, true);
    expect(w.sidebar + w.panel + MAIN_MIN).toBeLessThanOrEqual(1200);
    expect(w.panel).toBeGreaterThanOrEqual(DEVELOP.min);
    expect(w.sidebar).toBeGreaterThanOrEqual(SIDEBAR.min);
    // Ziehen darf nur so weit, wie Platz ist
    expect(w.sidebar + w.panelMax + MAIN_MIN).toBeLessThanOrEqual(1200);
  });

  it("gibt der Seitenleiste den Platz der ausgeblendeten Infoleiste", () => {
    const w = panelWidths(1000, 440, 520, INFO, false);
    expect(w.panel).toBe(0);
    expect(w.sidebar).toBe(440);
  });
});

import { describe, expect, it } from "vitest";
import rustDefaults from "../../crates/lumenkorn-develop/tests/default-params.json";
import { DEFAULT_PARAMS } from "./api";
import { canonicalJson, paramsEqual } from "./paramsEqual";

describe("paramsEqual / canonicalJson", () => {
  it("erkennt gleiche Objekte trotz unterschiedlicher Schlüsselreihenfolge (auch verschachtelt)", () => {
    const a = {
      hsl: { hue: [0], saturation: [0], luminance: [0] },
      colorGrade: { shadows: { hue: 0, saturation: 0, luminance: 0 }, blending: 50, balance: 0 },
      monochrome: false,
    };
    const b = {
      monochrome: false,
      colorGrade: { balance: 0, blending: 50, shadows: { luminance: 0, hue: 0, saturation: 0 } },
      hsl: { luminance: [0], hue: [0], saturation: [0] },
    };
    expect(paramsEqual(a, b)).toBe(true);
    expect(canonicalJson(a)).toBe(canonicalJson(b));
  });

  it("erkennt echte Wertänderungen in Feldern und Arrays", () => {
    expect(paramsEqual(DEFAULT_PARAMS, { ...DEFAULT_PARAMS, exposure: 0.5 })).toBe(false);
    expect(
      paramsEqual(
        { ...DEFAULT_PARAMS, toneCurve: { ...DEFAULT_PARAMS.toneCurve, rgb: [[0.5, 0.6]] } },
        DEFAULT_PARAMS,
      ),
    ).toBe(false);
  });

  it("DEFAULT_PARAMS entspricht der Rust-Vorlage tests/default-params.json", () => {
    expect(paramsEqual(rustDefaults, DEFAULT_PARAMS)).toBe(true);
  });
});

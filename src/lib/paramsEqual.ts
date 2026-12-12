/**
 * Kanonische JSON-Darstellung mit sortierten Objektschlüsseln: Vergleiche
 * zwischen Parametern aus dem Frontend (`DEFAULT_PARAMS`) und aus dem Backend
 * (Rust-Struct-Reihenfolge oder alphabetische `serde_json::Value`-Map) hängen
 * so nicht von der zufälligen Feldreihenfolge ab.
 */
export function canonicalJson(value: unknown): string {
  return JSON.stringify(canonicalize(value));
}

function canonicalize(value: unknown): unknown {
  if (value === null || typeof value !== "object") {
    return Object.is(value, -0) ? 0 : value;
  }
  if (Array.isArray(value)) {
    return value.map(canonicalize);
  }
  const src = value as Record<string, unknown>;
  const out: Record<string, unknown> = {};
  for (const key of Object.keys(src).sort()) {
    const v = src[key];
    if (v !== undefined) out[key] = canonicalize(v);
  }
  return out;
}

/** Wertgleichheit zweier Parameterobjekte unabhängig von ihrer Schlüsselreihenfolge. */
export function paramsEqual(a: unknown, b: unknown): boolean {
  return canonicalJson(a) === canonicalJson(b);
}

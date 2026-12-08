// Größen der Teilfenster, die man mit der Maus ziehen kann: Seitenleiste,
// rechte Leiste (Bibliothek und Entwickeln getrennt), Histogramm und Parade.
// Gespeichert in `prefs` (nur dieses Gerät).

export interface SizeRange {
  min: number;
  max: number;
  /** Standard (Doppelklick auf den Griff) */
  def: number;
}

export const SIDEBAR: SizeRange = { min: 200, max: 440, def: 268 };
/** Infoleiste der Bibliothek */
export const INFO: SizeRange = { min: 260, max: 520, def: 296 };
/** Bearbeitungsleiste im Entwickeln-Modus */
export const DEVELOP: SizeRange = { min: 260, max: 640, def: 296 };
export const HISTOGRAM_HEIGHT: SizeRange = { min: 48, max: 240, def: 72 };
export const PARADE_HEIGHT: SizeRange = { min: 64, max: 400, def: 140 };
/** So breit bleibt die Bildfläche mindestens */
export const MAIN_MIN = 420;
/** Schritt mit den Pfeiltasten */
export const KEY_STEP = 16;

/** Gültige Größe: gespeicherte Werte können fehlen oder aus einer anderen
 *  Fassung stammen. `max` begrenzt zusätzlich (Fensterbreite). */
export function clampSize(v: unknown, r: SizeRange, max = r.max): number {
  const hi = Math.max(r.min, Math.min(r.max, max));
  if (typeof v !== "number" || !Number.isFinite(v)) return Math.min(r.def, hi);
  return Math.round(Math.min(hi, Math.max(r.min, v)));
}

/** Breiten für ein Fenster der Breite `win`: Die Bildfläche behält
 *  `MAIN_MIN`, notfalls werden die Leisten schmaler als gespeichert. Dazu,
 *  wie weit man jede Leiste ziehen darf. */
export function panelWidths(
  win: number,
  sidebar: unknown,
  panel: unknown,
  panelRange: SizeRange,
  panelShown: boolean,
): { sidebar: number; panel: number; sidebarMax: number; panelMax: number } {
  const p = panelShown ? clampSize(panel, panelRange, win - SIDEBAR.min - MAIN_MIN) : 0;
  const s = clampSize(sidebar, SIDEBAR, win - p - MAIN_MIN);
  return {
    sidebar: s,
    panel: p,
    sidebarMax: Math.max(SIDEBAR.min, Math.min(SIDEBAR.max, win - p - MAIN_MIN)),
    panelMax: Math.max(panelRange.min, Math.min(panelRange.max, win - s - MAIN_MIN)),
  };
}

// Texte und Schätzungen zur Super-Auflösung. Reine Funktionen (getestet in
// `superresReport.test.ts`).

import type { SuperresPlan, SuperresProgress } from "./api";
import { num, t } from "./i18n";

/** Größte Eingabe bzw. Quelle in Pixeln (wie `superres::MAX_INPUT_PIXELS` und
 *  `MAX_SOURCE_PIXELS` im Backend) */
export const MAX_INPUT_PIXELS = 50_000_000;
export const MAX_SOURCE_PIXELS = 120_000_000;
/** Gemessen an Kamera-RAWs: 3,6–4,1 Byte je Pixel des Ergebnisses */
const BYTES_PER_OUTPUT_PIXEL = 4;

/** Was entsteht: Zahl der Fotos, die gehen, zu große, Größe der neuen Dateien,
 *  ob Zuschnitte dabei sind */
export function estimate(plans: SuperresPlan[]): { ok: number; tooLarge: number; bytes: number; cropped: number } {
  let ok = 0;
  let tooLarge = 0;
  let bytes = 0;
  let cropped = 0;
  for (const p of plans) {
    if (p.tooLarge) {
      tooLarge++;
      continue;
    }
    ok++;
    if (p.cropped) cropped++;
    // Ohne Maße: wie ein 24-MP-Foto
    bytes += (p.inputPixels ?? 24e6) * 4 * BYTES_PER_OUTPUT_PIXEL;
  }
  return { ok, tooLarge, bytes, cropped };
}

/** „6.000 × 4.000“ */
export function dims([w, h]: [number, number]): string {
  return `${num(w)} × ${num(h)}`;
}

/** Megapixel, ab 10 ohne Nachkommastelle */
export function megapixels([w, h]: [number, number]): string {
  const mp = (w * h) / 1e6;
  return num(mp, { maximumFractionDigits: mp >= 10 ? 0 : 1 });
}

/** Meldung am Ende eines Durchgangs */
export function finishedMessage(p: SuperresProgress): { text: string; error: boolean } {
  const parts: string[] = [];
  if (p.cancelled) parts.push(t("Super-Auflösung abgebrochen."));
  const n = p.created.length;
  if (n) {
    parts.push(t(n === 1 ? "{n} Foto vergrößert, die neue Datei liegt neben dem Original." : "{n} Fotos vergrößert, die neuen Dateien liegen neben den Originalen.", { n }));
  }
  if (p.failed.length) {
    parts.push(t("{n} nicht vergrößert: {error}", { n: p.failed.length, error: p.failed[0] }));
  }
  if (!parts.length) parts.push(t("Nichts vergrößert."));
  return { text: parts.join(" "), error: p.failed.length > 0 };
}

// Texte und Schätzungen zur Super-Auflösung. Reine Funktionen (getestet in
// `superresReport.test.ts`).

import type { SuperresProgress } from "./api";
import { t } from "./i18n";

/** Größte Eingabe in Pixeln (wie `superres::MAX_INPUT_PIXELS` im Backend) */
export const MAX_INPUT_PIXELS = 50_000_000;
/** Gemessen an Kamera-RAWs: 3,6–4,1 Byte je Pixel des Ergebnisses */
const BYTES_PER_OUTPUT_PIXEL = 4;

export interface SizeInfo {
  width: number | null;
  height: number | null;
}

/** Was entsteht: Zahl der Fotos, die gehen, zu große, unbekannte Maße, Größe */
export function estimate(photos: SizeInfo[]): { ok: number; tooLarge: number; bytes: number } {
  let ok = 0;
  let tooLarge = 0;
  let bytes = 0;
  for (const p of photos) {
    const px = p.width && p.height ? p.width * p.height : null;
    if (px !== null && px > MAX_INPUT_PIXELS) {
      tooLarge++;
      continue;
    }
    ok++;
    // Ohne Maße: wie ein 24-MP-Foto
    bytes += (px ?? 24e6) * 4 * BYTES_PER_OUTPUT_PIXEL;
  }
  return { ok, tooLarge, bytes };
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

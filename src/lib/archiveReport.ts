// Texte zum Archivieren: Größen, Ersparnis, Meldung am Ende eines Durchgangs.
// Reine Funktionen (getestet in `archiveReport.test.ts`).

import type { ArchiveProgress } from "./api";
import { num, t } from "./i18n";

/** Dateigröße lesbar: KB, MB oder GB */
export function bytes(b: number): string {
  const fmt = (v: number, d: number) => num(v, { maximumFractionDigits: d });
  if (b >= 1e9) return `${fmt(b / 1e9, 1)} GB`;
  if (b >= 1e6) return `${fmt(b / 1e6, 0)} MB`;
  return `${fmt(Math.max(1, b / 1e3), 0)} KB`;
}

/** Ersparnis in Prozent (ganze Zahl) */
export function savedPercent(before: number, after: number): number {
  return before > 0 ? Math.round((100 * (before - after)) / before) : 0;
}

/** Geschätzte Größe nach dem Archivieren mit einer Stufe */
export function estimateText(before: number, after: number): string {
  const percent = savedPercent(before, after);
  if (percent < 1) return t("bleibt etwa gleich groß");
  return t("etwa {size}, {percent} % kleiner", { size: bytes(after), percent });
}

/** Meldung am Ende eines Durchgangs */
export function finishedMessage(p: ArchiveProgress): { text: string; error: boolean } {
  const parts: string[] = [];
  if (p.cancelled) parts.push(t("Archivieren abgebrochen."));
  if (p.archived) {
    parts.push(
      t(p.archived === 1 ? "{n} Foto archiviert: {before} → {after} ({percent} % kleiner)." : "{n} Fotos archiviert: {before} → {after} ({percent} % kleiner).", {
        n: p.archived,
        before: bytes(p.before),
        after: bytes(p.after),
        percent: savedPercent(p.before, p.after),
      }),
    );
  } else if (!p.cancelled && !p.failed.length && !p.duplicates) {
    parts.push(t("Nichts zu archivieren."));
  }
  if (p.duplicates) {
    parts.push(
      t(p.duplicates === 1 ? "{n} doppelte Datei entfernt ({size})." : "{n} doppelte Dateien entfernt ({size}).", {
        n: p.duplicates,
        size: bytes(p.duplicateBytes),
      }),
    );
  }
  if (p.kept) {
    parts.push(t(p.kept === 1 ? "{n} Foto war schon kompakt und bleibt, wie es ist." : "{n} Fotos waren schon kompakt und bleiben, wie sie sind.", { n: p.kept }));
  }
  if (p.failed.length) {
    parts.push(t("{n} nicht archiviert: {error}", { n: p.failed.length, error: p.failed[0] }));
  }
  return { text: parts.join(" "), error: p.failed.length > 0 };
}

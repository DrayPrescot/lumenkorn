// Einstellungen der Oberfläche, die nur dieses Gerät betreffen: Standardordner
// für Export und Fotoalbum, Darstellung des Histogramms, Größe der Teilfenster.
// (Das Importziel speichert das Backend in import.json, die KI-Einstellungen in
// ki/einstellungen.json.)

import { DEVELOP, HISTOGRAM_HEIGHT, INFO, PARADE_HEIGHT, SIDEBAR, clampSize } from "./panes";

const KEY = "lumenkorn.prefs";

/** Histogramm im Entwickeln-Modus: Kanäle übereinander oder RGB-Parade */
export type ScopeMode = "histogram" | "parade";

interface Stored {
  exportDir?: string | null;
  albumDir?: string | null;
  scope?: ScopeMode;
  sidebarWidth?: number;
  infoWidth?: number;
  developWidth?: number;
  histogramHeight?: number;
  paradeHeight?: number;
}

function read(): Stored {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    return v && typeof v === "object" ? (v as Stored) : {};
  } catch {
    return {};
  }
}

const stored = read();

class Prefs {
  /** Exportziel; null: Unterordner aus den Einstellungen (`lib.exportSubfolder`) */
  exportDir = $state<string | null>(stored.exportDir ?? null);
  /** Speicherort für Fotoalben; null: wie der Speichern-Dialog zuletzt */
  albumDir = $state<string | null>(stored.albumDir ?? null);
  /** Histogramm oder RGB-Parade */
  scope = $state<ScopeMode>(stored.scope === "parade" ? "parade" : "histogram");
  /** Breite der Seitenleiste (px) */
  sidebarWidth = $state(clampSize(stored.sidebarWidth, SIDEBAR));
  /** Breite der rechten Leiste in der Bibliothek bzw. beim Entwickeln (px) */
  infoWidth = $state(clampSize(stored.infoWidth, INFO));
  developWidth = $state(clampSize(stored.developWidth, DEVELOP));
  /** Höhe von Histogramm bzw. Parade (px) */
  histogramHeight = $state(clampSize(stored.histogramHeight, HISTOGRAM_HEIGHT));
  paradeHeight = $state(clampSize(stored.paradeHeight, PARADE_HEIGHT));

  save() {
    try {
      const s: Stored = {
        exportDir: this.exportDir,
        albumDir: this.albumDir,
        scope: this.scope,
        sidebarWidth: this.sidebarWidth,
        infoWidth: this.infoWidth,
        developWidth: this.developWidth,
        histogramHeight: this.histogramHeight,
        paradeHeight: this.paradeHeight,
      };
      localStorage.setItem(KEY, JSON.stringify(s));
    } catch {
      // Speicher gesperrt: gilt dann nur für diese Sitzung
    }
  }
}

export const prefs = new Prefs();

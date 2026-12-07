// Einstellungen der Oberfläche, die nur dieses Gerät betreffen: Standardordner
// für Export und Fotoalbum, Darstellung des Histogramms. (Das Importziel
// speichert das Backend in import.json, die KI-Einstellungen in
// ki/einstellungen.json.)

const KEY = "lumenkorn.prefs";

/** Histogramm im Entwickeln-Modus: Kanäle übereinander oder RGB-Parade */
export type ScopeMode = "histogram" | "parade";

interface Stored {
  exportDir?: string | null;
  albumDir?: string | null;
  scope?: ScopeMode;
}

function read(): Stored {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? "{}") as Stored;
  } catch {
    return {};
  }
}

class Prefs {
  /** Exportziel; null: Unterordner aus den Einstellungen (`lib.exportSubfolder`) */
  exportDir = $state<string | null>(read().exportDir ?? null);
  /** Speicherort für Fotoalben; null: wie der Speichern-Dialog zuletzt */
  albumDir = $state<string | null>(read().albumDir ?? null);
  /** Histogramm oder RGB-Parade */
  scope = $state<ScopeMode>(read().scope === "parade" ? "parade" : "histogram");

  save() {
    try {
      const stored: Stored = { exportDir: this.exportDir, albumDir: this.albumDir, scope: this.scope };
      localStorage.setItem(KEY, JSON.stringify(stored));
    } catch {
      // Speicher gesperrt: gilt dann nur für diese Sitzung
    }
  }
}

export const prefs = new Prefs();

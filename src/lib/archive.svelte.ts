// Ordner archivieren: Dialog öffnen, Archivieren starten, verfolgen und abbrechen.
// Die Bibliothek (`lib`) reicht `archive-progress` hierher weiter.

import { api, type ArchiveProgress, type ArchiveQuality } from "./api";
import { finishedMessage } from "./archiveReport";
import { lib } from "./store.svelte";

export { bytes, savedPercent } from "./archiveReport";

class Archive {
  /** Offener Dialog für diesen Ordner */
  dialog = $state<{ path: string; name: string } | null>(null);
  progress = $state<ArchiveProgress | null>(null);
  #timer: ReturnType<typeof setTimeout> | undefined;

  /** Läuft gerade ein Durchgang? */
  get running(): boolean {
    return !!this.progress && !this.progress.finished;
  }

  open(path: string, name: string) {
    this.dialog = { path, name };
  }

  /** Archivieren starten, vorher auf Wunsch doppelte Dateien entfernen (läuft im Hintergrund, Fortschritt per `archive-progress`). */
  async start(path: string, quality: ArchiveQuality, toTrash: boolean, removeDuplicates: boolean): Promise<boolean> {
    try {
      await api.archiveFolder(path, quality, toTrash, removeDuplicates);
      return true;
    } catch (e) {
      lib.notify(String(e), "error");
      return false;
    }
  }

  /** Vor dem nächsten Foto abbrechen; das laufende wird noch fertig. */
  async cancel() {
    try {
      await api.archiveCancel();
    } catch (e) {
      lib.notify(String(e), "error");
    }
  }

  onProgress(p: ArchiveProgress) {
    this.progress = p;
    clearTimeout(this.#timer);
    if (!p.finished) return;
    const m = finishedMessage(p);
    lib.notify(m.text, m.error ? "error" : "info");
    // Zähler im Ordnerbaum, Dateinamen und -größen in der Liste
    lib.loadRoots();
    this.#timer = setTimeout(() => (this.progress = null), 1500);
  }
}

export const archive = new Archive();

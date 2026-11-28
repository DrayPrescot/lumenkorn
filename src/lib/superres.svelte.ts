// Super-Auflösung: Dialog öffnen, starten (lädt das Modell bei Bedarf), Fortschritt
// verfolgen, abbrechen. Die Bibliothek (`lib`) reicht `superres-progress` hierher weiter.

import { api, type SuperresProgress } from "./api";
import { finishedMessage } from "./superresReport";
import { lib } from "./store.svelte";

class Superres {
  /** Offener Dialog für diese Fotos */
  dialog = $state<number[] | null>(null);
  progress = $state<SuperresProgress | null>(null);
  #timer: ReturnType<typeof setTimeout> | undefined;

  get running(): boolean {
    return !!this.progress && !this.progress.finished;
  }

  open(ids: number[]) {
    if (ids.length) this.dialog = ids;
  }

  /** Modell laden (im Hintergrund, Fortschritt in `lib.aiDownload`) */
  async download(): Promise<boolean> {
    try {
      await api.aiDownload("upscale");
      return true;
    } catch (e) {
      lib.notify(String(e), "error");
      return false;
    }
  }

  async start(ids: number[]): Promise<boolean> {
    try {
      await api.superresStart(ids);
      return true;
    } catch (e) {
      lib.notify(String(e), "error");
      return false;
    }
  }

  /** Vor der nächsten Kachel abbrechen; das halbe Ergebnis wird verworfen. */
  async cancel() {
    try {
      await api.superresCancel();
    } catch (e) {
      lib.notify(String(e), "error");
    }
  }

  onProgress(p: SuperresProgress) {
    this.progress = p;
    clearTimeout(this.#timer);
    if (!p.finished) return;
    const m = finishedMessage(p);
    lib.notify(m.text, m.error ? "error" : "info");
    void lib.loadImages(true);
    this.#timer = setTimeout(() => (this.progress = null), 1500);
  }
}

export const superres = new Superres();

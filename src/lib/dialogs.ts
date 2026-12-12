// Native Datei- und Ordnerdialoge über @tauri-apps/plugin-dialog.

import { t } from "./i18n";

const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** Speichern-Dialog für eine PDF-Datei. `null`, wenn abgebrochen oder nicht verfügbar. */
export async function pickPdfTarget(title: string, name: string, dir: string | null = null): Promise<string | null> {
  if (!isTauri) return null;
  try {
    const { save } = await import("@tauri-apps/plugin-dialog");
    // Mit Standardordner (Einstellungen) dort vorschlagen
    const sep = dir && dir.includes("/") && !dir.includes("\\") ? "/" : "\\";
    const defaultPath = dir ? `${dir.replace(/[\\/]+$/, "")}${sep}${name}.pdf` : `${name}.pdf`;
    const res = await save({ title, defaultPath, filters: [{ name: "PDF", extensions: ["pdf"] }] });
    return typeof res === "string" ? res : null;
  } catch {
    return null;
  }
}

/** Speichern-Dialog für ein Video (MP4). `null`, wenn abgebrochen oder nicht verfügbar. */
export async function pickVideoTarget(title: string, name: string): Promise<string | null> {
  if (!isTauri) return null;
  try {
    const { save } = await import("@tauri-apps/plugin-dialog");
    const res = await save({ title, defaultPath: `${name}.mp4`, filters: [{ name: t("Video (MP4)"), extensions: ["mp4"] }] });
    return typeof res === "string" ? res : null;
  } catch {
    return null;
  }
}

/** Musikdateien wählen (Diashow, mehrere). Leer, wenn abgebrochen oder nicht verfügbar. */
export async function pickMusicFiles(title: string): Promise<string[]> {
  if (!isTauri) return [];
  try {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const res = await open({
      title,
      multiple: true,
      filters: [{ name: t("Musik"), extensions: ["mp3", "m4a", "aac", "wav", "flac", "ogg", "opus"] }],
    });
    return Array.isArray(res) ? res : typeof res === "string" ? [res] : [];
  } catch {
    return [];
  }
}

/** Öffnet den Ordnerdialog. Liefert `null`, wenn abgebrochen oder nicht verfügbar (Android). */
export async function pickFolder(title: string): Promise<string | null> {
  if (!isTauri) return null;
  try {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const res = await open({ directory: true, multiple: false, title });
    return typeof res === "string" ? res : null;
  } catch {
    return null;
  }
}

// Tierarten-Liste für BioCLIP 2: welche gilt und was für die gewählte noch
// fehlt. Wie `animal_tier` im Backend (src-tauri/src/ai/analysis.rs): Ist die
// gewählte Liste nicht installiert, gilt die mitgelieferte.
import type { AiComponent, AiStatus } from "./api";

/** Ungefähre Zahl der Arten je Stufe (für die Auswahl) */
export const TIER_SPECIES = { 1: 10_000, 2: 34_000, 3: 100_000 } as const;

type TierStatus = Pick<AiStatus, "animalsReady" | "animalsTier2Ready" | "animalsTier3Ready">;

/** Download für die Liste dieser Stufe, `null`, wenn nichts fehlt */
export function tierDownload(tier: number, s: TierStatus): AiComponent | null {
  if (tier === 2 && !s.animalsTier2Ready) return "animalsTier2";
  if (tier === 3 && !s.animalsTier3Ready) return "animalsTier3";
  return null;
}

/** Stufe der Liste, mit der gerade bestimmt wird (`null` ohne BioCLIP) */
export function activeTier(chosen: number, s: TierStatus): number | null {
  if (!s.animalsReady) return null;
  if (chosen === 3 && s.animalsTier3Ready) return 3;
  if (chosen === 2 && s.animalsTier2Ready) return 2;
  return 1;
}

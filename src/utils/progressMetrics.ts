import { useEffect, useState } from "react";
import { auditNote } from "../api/tauri";

/**
 * The body measurements the app records. Masses are stored in pounds (as they always
 * have been) and shown and entered in kilograms.
 */
export type MetricKey =
  | "weight"
  | "bmi"
  | "body_fat_percent"
  | "muscle_mass"
  | "heart_rate"
  | "lean_body_mass"
  | "bone_mass"
  | "skeletal_muscle_mass"
  | "visceral_fat"
  | "subcutaneous_fat_percent"
  | "protein_percent"
  | "bmr"
  | "body_age";

export type MetricGroup = "Body" | "Composition" | "Metabolic";

export interface MetricDef {
  key: MetricKey;
  label: string;
  group: MetricGroup;
  /** Shown after the value, e.g. "kg" */
  unit: string;
  /** Stored in pounds, shown in kilograms */
  mass?: boolean;
  /** Whole numbers only */
  integer?: boolean;
  decimals: number;
  /** For the empty field */
  example: string;
}

const LB_PER_KG = 2.20462;

export const METRICS: MetricDef[] = [
  { key: "weight", label: "Weight", group: "Body", unit: "kg", mass: true, decimals: 1, example: "72.5" },
  { key: "bmi", label: "BMI", group: "Body", unit: "", decimals: 1, example: "22.5" },
  { key: "heart_rate", label: "Resting heart rate", group: "Body", unit: "bpm", integer: true, decimals: 0, example: "72" },
  { key: "body_fat_percent", label: "Body fat", group: "Composition", unit: "%", decimals: 1, example: "16.3" },
  { key: "muscle_mass", label: "Muscle mass", group: "Composition", unit: "kg", mass: true, decimals: 1, example: "49.6" },
  { key: "skeletal_muscle_mass", label: "Skeletal muscle", group: "Composition", unit: "kg", mass: true, decimals: 1, example: "30.0" },
  { key: "lean_body_mass", label: "Lean body mass", group: "Composition", unit: "kg", mass: true, decimals: 1, example: "57.8" },
  { key: "bone_mass", label: "Bone mass", group: "Composition", unit: "kg", mass: true, decimals: 1, example: "2.9" },
  { key: "visceral_fat", label: "Visceral fat", group: "Composition", unit: "", integer: true, decimals: 0, example: "9" },
  { key: "subcutaneous_fat_percent", label: "Subcutaneous fat", group: "Composition", unit: "%", decimals: 1, example: "21.6" },
  { key: "protein_percent", label: "Protein", group: "Composition", unit: "%", decimals: 1, example: "15.7" },
  { key: "bmr", label: "BMR", group: "Metabolic", unit: "kcal", integer: true, decimals: 0, example: "1442" },
  { key: "body_age", label: "Body age", group: "Metabolic", unit: "yrs", integer: true, decimals: 0, example: "37" },
];

/** The headline cards, in order, from what the gym records. */
export const HEADLINE: MetricKey[] = ["weight", "body_fat_percent", "muscle_mass", "bmi"];

/** A stored value as shown (kilograms for masses). */
export function toDisplay(def: MetricDef, stored: number | null | undefined): number | null {
  if (stored == null || !Number.isFinite(Number(stored))) return null;
  const v = def.mass ? Number(stored) / LB_PER_KG : Number(stored);
  const f = 10 ** def.decimals;
  return Math.round(v * f) / f;
}

/** What someone typed, as stored (pounds for masses); null when empty or not a number. */
export function fromInput(def: MetricDef, text: string): number | null {
  if (text.trim() === "") return null;
  const n = Number(text);
  if (!Number.isFinite(n)) return null;
  if (def.integer) return Math.round(n);
  return def.mass ? Math.round(n * LB_PER_KG * 100) / 100 : n;
}

export function formatMetric(def: MetricDef, value: number | null): string {
  if (value == null) return "—";
  return `${value.toFixed(def.decimals)}${def.unit === "%" ? "%" : def.unit ? ` ${def.unit}` : ""}`;
}

// ---- Which measurements this gym records (its scale decides) ----------------

const STORAGE_KEY = "gym_recorded_metrics";
const EVENT = "recorded-metrics-changed";

/** Everything by default, so nothing a gym already records disappears. */
export function recordedMetrics(): MetricKey[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return METRICS.map((m) => m.key);
    const keys = JSON.parse(raw) as string[];
    return METRICS.map((m) => m.key).filter((k) => keys.includes(k));
  } catch {
    return METRICS.map((m) => m.key);
  }
}

export function setRecordedMetrics(keys: MetricKey[]): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(keys));
  } catch {
    // Private storage unavailable: the choice just doesn't stick.
  }
  window.dispatchEvent(new Event(EVENT));
  auditNote("settings", `Recorded measurements: ${keys.length ? keys.join(", ") : "none"}`);
}

export function useRecordedMetrics(): MetricKey[] {
  const [keys, setKeys] = useState<MetricKey[]>(recordedMetrics);
  useEffect(() => {
    const update = () => setKeys(recordedMetrics());
    window.addEventListener(EVENT, update);
    return () => window.removeEventListener(EVENT, update);
  }, []);
  return keys;
}

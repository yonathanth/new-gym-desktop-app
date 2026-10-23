import { auditNote } from "../api/tauri";
import { useEffect, useState } from "react";

const STORAGE_KEY = "gym_plan_colors_on_attendance";
const EVENT = "plan-colors-config-updated";

/** Whether attendance and check-in show each member's plan and add-on colors. Off by default. */
export function isPlanColorsEnabled(): boolean {
  try {
    return localStorage.getItem(STORAGE_KEY) === "true";
  } catch {
    return false;
  }
}

export function setPlanColorsEnabled(enabled: boolean): void {
  try {
    localStorage.setItem(STORAGE_KEY, String(enabled));
  } catch {
    // Private storage unavailable: the setting just doesn't stick.
  }
  window.dispatchEvent(new Event(EVENT));
  auditNote("settings", `Plan colors on attendance ${enabled ? "enabled" : "disabled"}`, "status_change");
}

export function usePlanColors(): boolean {
  const [enabled, setEnabled] = useState(isPlanColorsEnabled);
  useEffect(() => {
    const update = () => setEnabled(isPlanColorsEnabled());
    window.addEventListener(EVENT, update);
    return () => window.removeEventListener(EVENT, update);
  }, []);
  return enabled;
}

/** A see-through version of a plan color, for tinting a card or row behind its text. */
export function tint(color: string, percent: number): string {
  return `color-mix(in srgb, ${color} ${percent}%, transparent)`;
}

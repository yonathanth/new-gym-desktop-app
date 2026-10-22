import { auditNote } from "../api/tauri";
import { useState, useEffect } from "react";

const STORAGE_KEY = "gym_addon_subscriptions_enabled";
export const ADDON_SUBSCRIPTIONS_CONFIG_EVENT = "addon-subscriptions-config-updated";

/**
 * Returns whether Additional Services & Add-On Subscriptions are enabled.
 * Defaults to true.
 */
export function isAddonSubscriptionsEnabled(): boolean {
  if (typeof window === "undefined") return true;
  const val = localStorage.getItem(STORAGE_KEY);
  if (val === null) return true;
  return val === "true";
}

/**
 * Updates add-on subscriptions enabled state and broadcasts an event to all components.
 */
export function setAddonSubscriptionsEnabled(enabled: boolean): void {
  if (typeof window === "undefined") return;
  localStorage.setItem(STORAGE_KEY, String(enabled));
  window.dispatchEvent(new Event(ADDON_SUBSCRIPTIONS_CONFIG_EVENT));
  auditNote("addon", `Add-on subscriptions ${enabled ? "enabled" : "disabled"}`, "status_change");
}

/**
 * React hook that reactively subscribes to the add-on subscriptions toggle.
 */
export function useAddonSubscriptions(): boolean {
  const [enabled, setEnabled] = useState<boolean>(() => isAddonSubscriptionsEnabled());

  useEffect(() => {
    const handleUpdate = () => {
      setEnabled(isAddonSubscriptionsEnabled());
    };
    window.addEventListener(ADDON_SUBSCRIPTIONS_CONFIG_EVENT, handleUpdate);
    return () => {
      window.removeEventListener(ADDON_SUBSCRIPTIONS_CONFIG_EVENT, handleUpdate);
    };
  }, []);

  return enabled;
}

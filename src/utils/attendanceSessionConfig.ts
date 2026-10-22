import { auditNote } from "../api/tauri";
import { useState, useEffect } from "react";

const STORAGE_KEY = "attendance_session_tracking_enabled";
export const ATTENDANCE_SESSION_CONFIG_EVENT = "attendance-session-config-updated";

/**
 * Returns whether Attendance Session Tracking (on-floor active vs completed) is enabled.
 * Defaults to true.
 */
export function isAttendanceSessionTrackingEnabled(): boolean {
  if (typeof window === "undefined") return true;
  const val = localStorage.getItem(STORAGE_KEY);
  if (val === null) return true;
  return val === "true";
}

/**
 * Updates attendance session tracking enabled state and broadcasts an event to all components.
 */
export function setAttendanceSessionTrackingEnabled(enabled: boolean): void {
  if (typeof window === "undefined") return;
  localStorage.setItem(STORAGE_KEY, String(enabled));
  window.dispatchEvent(new Event(ATTENDANCE_SESSION_CONFIG_EVENT));
  auditNote("settings", `Attendance session tracking ${enabled ? "enabled" : "disabled"}`, "status_change");
}

/**
 * React hook that reactively subscribes to the attendance session tracking toggle.
 */
export function useAttendanceSessionTracking(): boolean {
  const [enabled, setEnabled] = useState<boolean>(() => isAttendanceSessionTrackingEnabled());

  useEffect(() => {
    const handleUpdate = () => {
      setEnabled(isAttendanceSessionTrackingEnabled());
    };
    window.addEventListener(ATTENDANCE_SESSION_CONFIG_EVENT, handleUpdate);
    return () => {
      window.removeEventListener(ATTENDANCE_SESSION_CONFIG_EVENT, handleUpdate);
    };
  }, []);

  return enabled;
}

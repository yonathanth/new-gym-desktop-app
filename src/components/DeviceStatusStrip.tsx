import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  deviceConfigGet,
  deviceDoorLog,
  type DeviceConfig,
  type DoorEventDto,
} from "../api/tauri";

const HINT: React.CSSProperties = { fontSize: 11, color: "var(--c-94a3b8)" };

function timeAgo(iso: string | null): string {
  if (!iso) return "never";
  const then = new Date(iso).getTime();
  if (Number.isNaN(then)) return iso;
  const secs = Math.max(0, Math.round((Date.now() - then) / 1000));
  if (secs < 60) return `${secs}s ago`;
  if (secs < 3600) return `${Math.round(secs / 60)}m ago`;
  if (secs < 86400) return `${Math.round(secs / 3600)}h ago`;
  return new Date(iso).toLocaleDateString();
}

function actionLabel(e: DoorEventDto): string {
  switch (e.action) {
    case "remote_unlock":
      return e.actor_username ? `Gate opened by ${e.actor_username}` : "Gate opened from the app";
    case "granted":
      // The terminal admitted someone this app has no record of; the PIN it
      // reported is carried in `detail`.
      return e.reason === "unknown_pin"
        ? `Entry by an unrecognised user (${e.detail ?? "?"})`
        : "Entry granted";
    case "denied":
      return `Entry refused${e.reason ? ` — ${e.reason}` : ""}`;
    default:
      return e.action;
  }
}

/**
 * Live state of the door terminal, plus the recent door log.
 *
 * The terminal decides entry itself and keeps working when this computer is off,
 * so "offline" here means the app has lost sight of it — not that the door has
 * stopped working. The wording reflects that, or staff will panic unnecessarily.
 */
export default function DeviceStatusStrip() {
  const [config, setConfig] = useState<DeviceConfig | null>(null);
  const [events, setEvents] = useState<DoorEventDto[]>([]);
  const [expanded, setExpanded] = useState(false);

  const refresh = useCallback(async () => {
    try {
      const [cfg, log] = await Promise.all([deviceConfigGet(), deviceDoorLog(25)]);
      setConfig(cfg);
      setEvents(log);
    } catch {
      /* the strip is informational; a failed refresh should not disturb check-in */
    }
  }, []);

  useEffect(() => {
    refresh();
    const timer = window.setInterval(refresh, 20_000);
    return () => window.clearInterval(timer);
  }, [refresh]);

  // Refresh promptly on device activity rather than waiting for the next poll.
  useEffect(() => {
    const unlisteners: Array<() => void> = [];
    (async () => {
      for (const evt of ["device:online", "device:offline", "device:command_result", "attendance:result"]) {
        try {
          unlisteners.push(await listen(evt, () => refresh()));
        } catch (e) {
          console.error(`Failed to listen for ${evt}`, e);
        }
      }
    })();
    return () => unlisteners.forEach((u) => u());
  }, [refresh]);

  if (!config) return null;

  const online = config.connected;

  return (
    <div
      style={{
        background: "var(--c-141417)",
        border: "1px solid var(--c-27272e)",
        borderRadius: 10,
        padding: "12px 16px",
        display: "grid",
        gap: 10,
      }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
        <span
          style={{
            width: 9,
            height: 9,
            borderRadius: "50%",
            background: online ? "var(--c-22c55e)" : "var(--c-fbbf24)",
            boxShadow: online ? "0 0 8px rgba(34,197,94,0.6)" : "none",
          }}
        />
        <span style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>{config.name}</span>
        <span style={HINT}>
          {/*
            While connected the terminal polls every couple of seconds, so the elapsed
            time is always "0s ago" — it says nothing. Once contact is lost it becomes
            the only indication of how long the door has been unmanaged, so it stays.
          */}
          {online
            ? "connected"
            : `not reachable from this computer · last contact ${timeAgo(config.last_seen_at)}`}
        </span>

        <button
          type="button"
          className="button ghost"
          onClick={() => setExpanded((v) => !v)}
          style={{ marginLeft: "auto", fontSize: 11, padding: "4px 10px" }}
        >
          {expanded ? "Hide door log" : `Door log (${events.length})`}
        </button>
      </div>

      {!online && (
        <div style={{ ...HINT, color: "var(--c-fbbf24)" }}>
          The terminal decides entry on its own, so members can still get in. Roster changes
          and opening the gate from here will resume when it reconnects.
        </div>
      )}

      {expanded && (
        <div style={{ display: "grid", gap: 4, maxHeight: 220, overflowY: "auto" }}>
          {events.length === 0 ? (
            <div style={HINT}>No door activity recorded yet.</div>
          ) : (
            events.map((e) => (
              <div
                key={e.id}
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 10,
                  padding: "6px 10px",
                  borderRadius: 6,
                  background: "var(--c-0c0c0e)",
                  border: "1px solid var(--c-1f1f25)",
                }}
              >
                <span
                  style={{
                    fontSize: 12,
                    color: e.result === "ok" ? "var(--c-4ade80)" : "var(--c-f87171)",
                  }}
                >
                  {e.result === "ok" ? "✓" : "✕"}
                </span>
                <span style={{ fontSize: 12, color: "var(--c-e2e8f0)" }}>{actionLabel(e)}</span>
                <span style={{ ...HINT, marginLeft: "auto" }}>{timeAgo(e.created_at)}</span>
              </div>
            ))
          )}
        </div>
      )}
    </div>
  );
}

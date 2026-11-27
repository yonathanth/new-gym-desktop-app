import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { deviceSubjectSnapshot, type DeviceSubjectSnapshot } from "../api/tauri";
import { accessMethodLabel, useActiveAccessDevice } from "../utils/accessDevice";

const LABEL: React.CSSProperties = { fontSize: 11, color: "var(--c-94a3b8)" };
const VALUE: React.CSSProperties = { fontSize: 13, color: "var(--c-f1f5f9)", fontWeight: 600 };

/**
 * `20261020` as the device stores it → something a person can read.
 *
 * The device spells "unlimited" as `0` at both ends of the window, which means two
 * different things depending on the end, so the caller says which one it is.
 */
function formatDeviceDate(
  raw: string | null | undefined,
  unlimited: string
): string | null {
  if (!raw) return null;
  if (raw === "0") return unlimited;
  const m = /^(\d{4})(\d{2})(\d{2})$/.exec(raw.trim());
  if (!m) return raw;
  return `${m[3]}/${m[2]}/${m[1]}`;
}

/** SQLite `CURRENT_TIMESTAMP` (UTC, no zone suffix) → epoch ms. */
function parseUtc(iso: string): number {
  return new Date(iso.replace(" ", "T") + (iso.endsWith("Z") ? "" : "Z")).getTime();
}

function timeAgo(iso: string | null | undefined): string | null {
  if (!iso) return null;
  const then = parseUtc(iso);
  if (Number.isNaN(then)) return iso;
  const secs = Math.max(0, Math.round((Date.now() - then) / 1000));
  if (secs < 60) return "just now";
  if (secs < 3600) return `${Math.round(secs / 60)}m ago`;
  if (secs < 86400) return `${Math.round(secs / 3600)}h ago`;
  return new Date(then).toLocaleDateString();
}

/**
 * What the door terminal itself holds for this person.
 *
 * Shows the device's own values rather than the app's intent. The two should agree,
 * and when they do not this is where it becomes visible — otherwise verifying an
 * expiry means walking to the terminal and reading its screen.
 */
function SenseFaceRecordPanel({
  subjectType,
  subjectId,
}: {
  subjectType: "member" | "staff";
  subjectId: number;
}) {
  const [snapshot, setSnapshot] = useState<DeviceSubjectSnapshot | null>(null);
  const [loading, setLoading] = useState(true);

  const load = useCallback(async () => {
    try {
      setSnapshot(await deviceSubjectSnapshot(subjectType, subjectId));
    } catch {
      /* advisory only */
    } finally {
      setLoading(false);
    }
  }, [subjectType, subjectId]);

  useEffect(() => {
    load();
    // The device reports its rows spontaneously, so refresh on a slow poll rather
    // than leaving a stale snapshot on screen.
    const timer = window.setInterval(load, 15_000);
    return () => window.clearInterval(timer);
  }, [load]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    (async () => {
      try {
        unlisten = await listen("device:enroll_result", () => load());
      } catch {
        /* ignore */
      }
    })();
    return () => {
      if (unlisten) unlisten();
    };
  }, [load]);

  if (loading) return null;

  if (!snapshot) {
    return (
      <div style={{ ...LABEL, lineHeight: 1.6 }}>
        Not registered on the door terminal yet.
      </div>
    );
  }

  const endOnDevice = formatDeviceDate(snapshot.device_end_time, "no expiry");
  const startOnDevice = formatDeviceDate(snapshot.device_start_time, "no limit");
  const sentStart = formatDeviceDate(snapshot.sent_start_time, "no limit");
  const sentEnd = formatDeviceDate(snapshot.sent_end_time, "no expiry");

  // This firmware volunteers its rows only when a record is edited at the terminal,
  // so for anyone enrolled from the app there is nothing to echo back. That is normal,
  // not a fault: the window below is what the device acknowledged receiving.
  //
  // A read-back is only the device's copy until the next accepted push. After that it
  // describes a record the terminal has since replaced, so the newer of the two wins —
  // otherwise every renewal keeps showing the dates from the last read-back.
  const echoed =
    Boolean(snapshot.device_snapshot_at) &&
    !(
      snapshot.last_pushed_at &&
      parseUtc(snapshot.last_pushed_at) > parseUtc(snapshot.device_snapshot_at!)
    );
  const shownStart = echoed ? startOnDevice : sentStart;
  const shownEnd = echoed ? endOnDevice : sentEnd;
  // The device has spoken and contradicts what the app sent. Only meaningful once it
  // has actually echoed, since before that there is nothing to disagree with.
  const mismatch = echoed && sentEnd != null && endOnDevice != null && sentEnd !== endOnDevice;

  const enrolled = snapshot.credentials.filter((c) => c.state === "enrolled");

  return (
    <div
      style={{
        display: "grid",
        gap: 10,
        padding: "12px 14px",
        borderRadius: 8,
        background: "var(--c-0c0c0e)",
        border: `1px solid ${mismatch ? "rgba(239,68,68,0.4)" : "var(--c-27272e)"}`,
      }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
        <span style={{ fontSize: 12, fontWeight: 600, color: "var(--c-ffffff)" }}>
          On the terminal
        </span>
        <span style={LABEL}>{snapshot.terminal_name}</span>
        <span
          title={
            echoed
              ? "These values came from the terminal's own copy of the record."
              : "These values are what the app sent and the terminal accepted. The terminal has not sent its own copy back."
          }
          style={{
            fontSize: 10,
            fontWeight: 600,
            letterSpacing: 0.3,
            textTransform: "uppercase",
            padding: "2px 6px",
            borderRadius: 4,
            color: echoed ? "var(--c-4ade80)" : "var(--c-94a3b8)",
            background: echoed ? "rgba(var(--rgb-green), 0.12)" : "rgba(var(--rgb-slate), 0.12)",
          }}
        >
          {echoed ? "device copy" : "as sent"}
        </span>
        {snapshot.device_disabled && (
          <span style={{ fontSize: 11, color: "var(--c-f87171)" }}>· access disabled</span>
        )}
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
        <div>
          <div style={LABEL}>User ID</div>
          <div style={{ ...VALUE, fontFamily: "monospace" }}>{snapshot.device_pin}</div>
        </div>
        <div>
          <div style={LABEL}>Name on device</div>
          <div style={VALUE}>{snapshot.device_name || snapshot.sent_name || "—"}</div>
        </div>
        <div>
          <div style={LABEL}>Access from</div>
          <div style={VALUE}>{shownStart ?? "—"}</div>
        </div>
        <div>
          <div style={LABEL}>Access until</div>
          <div
            style={{
              ...VALUE,
              color: mismatch ? "var(--c-fca5a5)" : shownEnd ? "var(--c-4ade80)" : "var(--c-f1f5f9)",
            }}
          >
            {shownEnd ?? "—"}
          </div>
        </div>
      </div>

      <div>
        <div style={LABEL}>Registered on device</div>
        <div style={{ fontSize: 12, color: enrolled.length ? "var(--c-4ade80)" : "var(--c-94a3b8)" }}>
          {enrolled.length === 0
            ? "nothing captured yet"
            : enrolled
                .map((c) => accessMethodLabel(c.method, c.finger_index))
                .join(", ")}
        </div>
      </div>

      {echoed ? (
        <div style={LABEL}>
          Read back from the terminal {timeAgo(snapshot.device_snapshot_at)}
        </div>
      ) : (
        <div style={{ ...LABEL, lineHeight: 1.6 }}>
          Accepted by the terminal {timeAgo(snapshot.last_pushed_at) ?? "on the last sync"}.
          It reports records back only when one is edited on the device itself, so use
          Refresh from terminal in Settings → Access Device to read its own copy.
        </div>
      )}

      {mismatch && (
        <div style={{ fontSize: 12, color: "var(--c-fca5a5)", lineHeight: 1.6 }}>
          The terminal holds {endOnDevice} but this app sent {sentEnd}. Edit and save
          this member to send the correct dates again.
        </div>
      )}

      {snapshot.push_failures > 0 && (
        <div style={{ fontSize: 12, color: "var(--c-fbbf24)", lineHeight: 1.6 }}>
          The terminal refused this record {snapshot.push_failures} time
          {snapshot.push_failures === 1 ? "" : "s"}. Automatic retrying stops after a
          few; retry it from Settings → Access Device.
        </div>
      )}
    </div>
  );
}

/**
 * The SenseFace keeps one record per person on one terminal, shown here. On DS-F881
 * terminals the access manager already lists each terminal's record, so nothing is
 * repeated.
 */
export default function DeviceRecordPanel(props: { subjectType: "member" | "staff"; subjectId: number }) {
  const { isDsf881, loading } = useActiveAccessDevice();
  if (loading || isDsf881) return null;
  return <SenseFaceRecordPanel {...props} />;
}

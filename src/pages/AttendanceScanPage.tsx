import { useEffect, useRef, useState } from "react";
import AddonBadges, { useMemberAddonBadges } from "../components/AddonBadges";
import { useAddonSubscriptions } from "../utils/addonSubscriptionsConfig";
import { useCalendar } from "../CalendarContext";
import type { MemberAddonBadgeDto } from "../api/tauri";
import { listen } from "@tauri-apps/api/event";
import {
  attendanceCheckInByMemberId,
  type AttendanceResultDto,
  fingerprintStatusGet,
  fingerprintReloadTemplates,
  fingerprintRetryDevice,
  deviceUnlockDoor,
} from "../api/tauri";
import { invoke } from "@tauri-apps/api/core";
import { useAuth } from "../AuthContext";
import DeviceStatusStrip from "../components/DeviceStatusStrip";
import { useActiveAccessDevice } from "../utils/accessDevice";
import { playAttendanceSound, playFailureSound } from "../utils/sound";
import { tint, usePlanColors } from "../utils/planColorsConfig";

export default function AttendanceScanPage() {
  const { currentUser } = useAuth();
  const { terminalActive } = useActiveAccessDevice();
  const [unlocking, setUnlocking] = useState(false);
  const [doorMessage, setDoorMessage] = useState<string | null>(null);
  const [memberIdInput, setMemberIdInput] = useState("");
  const [busy, setBusy] = useState(false);
  const [results, setResults] = useState<AttendanceResultDto[]>([]);
  // The scan listener is set up once, so it reads recent results through this ref;
  // reading `results` directly always saw the empty first list and never
  // suppressed a duplicate sound.
  const resultsRef = useRef<AttendanceResultDto[]>([]);
  resultsRef.current = results;

  // Add-ons of the members just scanned, so an expired add-on is visible the moment
  // they walk in even though their membership let them through.
  const addonsEnabled = useAddonSubscriptions();
  const addonsByMember = useMemberAddonBadges(
    addonsEnabled
      ? results.filter((r) => r.member_id > 0 && r.subject_type !== "staff" && r.staff_id == null).map((r) => r.member_id)
      : []
  );
  const { mode: calendarMode } = useCalendar();
  const addonCalendar = { calendar: calendarMode as "gc" | "et" };
  const [fingerprintStatus, setFingerprintStatus] = useState<{
    mode: string;
    ready: boolean;
    error?: string;
    templateCount?: number;
    retryable?: boolean;
  }>({ mode: "connecting", ready: false, templateCount: 0 });
  const [isScanning, setIsScanning] = useState<boolean>(false);
  const [reloadingTemplates, setReloadingTemplates] = useState<boolean>(false);
  const [retrying, setRetrying] = useState<boolean>(false);
  const listRef = useRef<HTMLDivElement>(null);

  async function submitId() {
    const id = Number(memberIdInput.trim());
    if (!id || Number.isNaN(id)) return;
    setBusy(true);
    try {
      const res = await attendanceCheckInByMemberId(id);
      setResults((prev) => [res, ...prev].slice(0, 30));
      setMemberIdInput("");
      playAttendanceSound(res);
    } catch (e: any) {
      const err: AttendanceResultDto = {
        member_id: Number(memberIdInput.trim()) || 0,
        full_name: "",
        status: "unknown",
        days_left: 0,
        checked_in_today: false,
        was_recorded_now: false,
        message: e?.message || "Failed to check in",
      };
      setResults((prev) => [err, ...prev].slice(0, 30));
      playFailureSound();
    } finally {
      setBusy(false);
    }
  }

  async function reloadTemplates() {
    setReloadingTemplates(true);
    try {
      await fingerprintReloadTemplates();
      setTimeout(async () => {
        try {
          const status = await fingerprintStatusGet();
          if (status) {
            setFingerprintStatus((prev) => ({
              ...prev,
              templateCount: status.templates || 0,
            }));
          }
        } catch (e) {
          console.error("Failed to refresh status:", e);
        }
      }, 500);
    } catch (e) {
      console.error(e);
    } finally {
      setReloadingTemplates(false);
    }
  }

  async function retryDevice() {
    if (retrying) return;
    setRetrying(true);
    try {
      if (isScanning) {
        try {
          await invoke<boolean>("api_fingerprint_stop");
        } catch {}
        setIsScanning(false);
      }
      await fingerprintRetryDevice();
    } catch (e) {
      console.error("Failed to retry device:", e);
    } finally {
      setTimeout(() => setRetrying(false), 1500);
    }
  }

  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (e.key === "Enter") submitId();
    };
    document.addEventListener("keydown", handler);
    return () => document.removeEventListener("keydown", handler);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [memberIdInput]);

  useEffect(() => {
    if (!listRef.current) return;
    listRef.current.scrollTop = 0;
  }, [results]);

  useEffect(() => {
    (async () => {
      try {
        const s = await fingerprintStatusGet();
        if (s && s.mode) {
          if (s.mode === "native" || s.mode === "mock") {
            setFingerprintStatus({
              mode: s.mode!,
              ready: true,
              templateCount: s.templates || 0,
            });
            if (typeof (s as any).scanning === "boolean") {
              setIsScanning((s as any).scanning);
            }
          } else if (s.mode === "no_device") {
            setFingerprintStatus({
              mode: "no_device",
              ready: false,
              error: "No scanner detected",
              templateCount: 0,
              retryable: true,
            });
          } else if (s.mode === "error") {
            setFingerprintStatus({
              mode: "error",
              ready: false,
              error: (s as any).message || "Device error",
              templateCount: 0,
              retryable: true,
            });
          }
        }
      } catch (e) {
        console.error("Failed to get fingerprint status:", e);
      }
    })();
  }, []);

  useEffect(() => {
    let unlistenAttendance: (() => void) | null = null;
    let unlistenReady: (() => void) | null = null;
    let unlistenError: (() => void) | null = null;
    let unlistenNoDevice: (() => void) | null = null;
    let unlistenScanningChanged: (() => void) | null = null;
    let isSetupComplete = false;

    (async () => {
      try {
        unlistenAttendance = await listen<AttendanceResultDto>(
          "attendance:result",
          (ev) => {
            if (!ev?.payload || !isSetupComplete) return;
            setResults((prev) => {
              const isDuplicate = prev.some(
                (existing) =>
                  existing.member_id === ev.payload.member_id &&
                  existing.message === ev.payload.message &&
                  Date.now() - ((existing as any).timestamp || 0) < 1000
              );
              if (isDuplicate) return prev;
              const newResult = { ...ev.payload, timestamp: Date.now() };
              return [newResult, ...prev].slice(0, 30);
            });

            if (
              ev.payload &&
              !resultsRef.current.some(
                (r) =>
                  r.member_id === ev.payload.member_id &&
                  Math.abs(Date.now() - ((r as any).timestamp || 0)) < 2000
              )
            ) {
              playAttendanceSound(ev.payload);
            }
          }
        );

        unlistenReady = await listen<{ mode: string; templates?: number }>("fingerprint:ready", (ev) => {
          if (!ev?.payload) return;
          setFingerprintStatus((prev) => ({
            mode: ev.payload.mode === "native" || ev.payload.mode === "mock" ? ev.payload.mode : prev.mode,
            ready: true,
            error: undefined,
            templateCount: ev.payload.templates || prev.templateCount || 0,
          }));
        });

        unlistenError = await listen<string>("fingerprint:error", (ev) => {
          if (!ev?.payload) return;
          setFingerprintStatus({
            mode: "error",
            ready: false,
            error: ev.payload,
            templateCount: 0,
            retryable: true,
          });
        });

        unlistenNoDevice = await listen<{ message: string }>("fingerprint:no_device", (ev) => {
          if (!ev?.payload) return;
          setFingerprintStatus({
            mode: "no_device",
            ready: false,
            error: ev.payload.message,
            templateCount: 0,
            retryable: true,
          });
        });

        unlistenScanningChanged = await listen<{ scanning: boolean }>("fingerprint:scanning_changed", (ev) => {
          if (!ev?.payload) return;
          setIsScanning(ev.payload.scanning);
        });

        isSetupComplete = true;
      } catch (e) {
        console.error("Failed to set up fingerprint event listeners:", e);
      }
    })();

    return () => {
      isSetupComplete = false;
      try {
        unlistenAttendance?.();
        unlistenReady?.();
        unlistenError?.();
        unlistenNoDevice?.();
        unlistenScanningChanged?.();
      } catch {}
    };
  }, []);

  useEffect(() => {
    return () => {
      if (isScanning) {
        (async () => {
          try {
            await invoke<boolean>("api_fingerprint_stop");
          } catch {}
        })();
      }
    };
  }, [isScanning]);

  const scannerLabel = fingerprintStatus.ready
    ? isScanning
      ? "Scanner Active & Ready"
      : "Scanner Idle"
    : fingerprintStatus.error || "Scanner Disconnected";

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 20,
        width: "100%",
        maxWidth: "100%",
        minWidth: 0,
        boxSizing: "border-box",
      }}
    >
      {/* Simplified Header & Scanner Status */}
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          flexWrap: "wrap",
          gap: 16,
          width: "100%",
        }}
      >
        <div>
          <h2 style={{ margin: 0, fontSize: 20, fontWeight: 700, color: "var(--c-ffffff)", letterSpacing: "-0.01em" }}>
            Live Attendance Kiosk
          </h2>
          <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)" }}>
            Member entrance terminal, biometric check-in stream, and manual ID entry.
          </p>
        </div>

        {/*
          The USB scanner pill only means something when the USB reader is the active
          device. With a terminal, DeviceStatusStrip below reports the real state.
        */}
        <div
          style={{
            display: terminalActive ? "none" : "flex",
            alignItems: "center",
            gap: 10,
            flexWrap: "wrap",
          }}
        >
          <div
            style={{
              display: "flex",
              alignItems: "center",
              gap: 8,
              padding: "6px 12px",
              borderRadius: 8,
              background: fingerprintStatus.ready
                ? isScanning
                  ? "rgba(var(--rgb-green), 0.12)"
                  : "rgba(var(--rgb-amber), 0.12)"
                : "rgba(239, 68, 68, 0.12)",
              border: `1px solid ${
                fingerprintStatus.ready
                  ? isScanning
                    ? "rgba(var(--rgb-green), 0.3)"
                    : "rgba(var(--rgb-amber), 0.3)"
                  : "rgba(239, 68, 68, 0.3)"
              }`,
            }}
          >
            <span
              style={{
                width: 8,
                height: 8,
                borderRadius: "50%",
                background: fingerprintStatus.ready
                  ? isScanning
                    ? "var(--c-4ade80)"
                    : "var(--c-fbbf24)"
                  : "var(--c-f87171)",
              }}
            />
            <span
              style={{
                fontSize: 12,
                fontWeight: 600,
                color: fingerprintStatus.ready
                  ? isScanning
                    ? "var(--c-4ade80)"
                    : "var(--c-fbbf24)"
                  : "var(--c-f87171)",
              }}
            >
              {scannerLabel}
            </span>
          </div>

          <button
            className="button ghost"
            onClick={retryDevice}
            disabled={retrying}
            style={{ fontSize: 12, padding: "6px 12px" }}
          >
            {retrying ? "Reconnecting..." : "Reconnect USB"}
          </button>
        </div>
      </div>

      {/* Manual Check-in & Scanner Bar (Ultra-Simple & High Impact) */}
      <div
        style={{
          background: "var(--c-141417)",
          borderRadius: 10,
          padding: "16px 20px",
          border: "1px solid var(--c-27272e)",
          boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          gap: 16,
          flexWrap: "wrap",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 10, flex: 1, minWidth: 280, maxWidth: 460 }}>
          <input
            className="input"
            placeholder="Enter Member ID and press Enter..."
            value={memberIdInput}
            onChange={(e) => setMemberIdInput(e.target.value)}
            style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", fontSize: 13, flex: 1 }}
          />
          <button
            className="button"
            onClick={submitId}
            disabled={busy || !memberIdInput.trim()}
            style={{ fontSize: 13, padding: "8px 18px", fontWeight: 600 }}
          >
            {busy ? "Checking..." : "Check In"}
          </button>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
          {isScanning ? (
            <button
              className="button ghost"
              onClick={async () => {
                try {
                  await invoke<boolean>("api_fingerprint_stop");
                } catch {}
              }}
              style={{ fontSize: 12, padding: "6px 14px", color: "var(--c-f87171)" }}
            >
              Pause Scanner
            </button>
          ) : (
            <button
              className="button ghost"
              onClick={async () => {
                try {
                  await invoke<boolean>("api_fingerprint_start");
                } catch {}
              }}
              disabled={!fingerprintStatus.ready}
              style={{ fontSize: 12, padding: "6px 14px", color: "var(--c-4ade80)" }}
            >
              Resume Scanner
            </button>
          )}

          <button
            className="button ghost"
            onClick={reloadTemplates}
            disabled={reloadingTemplates || !fingerprintStatus.ready}
            style={{ fontSize: 12, padding: "6px 14px" }}
          >
            {reloadingTemplates ? "Syncing..." : "Sync Templates"}
          </button>

          {/*
            Opening the gate from the app is deliberately attributed to the signed-in
            user: every press is written to the door audit log. It is refused outright
            when the terminal is offline rather than queued, so it can never fire later
            onto an empty lobby.
          */}
          {currentUser && (
            <button
              className="button ghost"
              onClick={async () => {
                setUnlocking(true);
                setDoorMessage(null);
                try {
                  await deviceUnlockDoor();
                  setDoorMessage("Gate opened");
                } catch (e: unknown) {
                  const msg =
                    e && typeof e === "object" && "message" in e
                      ? String((e as { message?: unknown }).message)
                      : typeof e === "string"
                      ? e
                      : "Could not open the gate";
                  setDoorMessage(msg);
                } finally {
                  setUnlocking(false);
                  setTimeout(() => setDoorMessage(null), 4000);
                }
              }}
              disabled={unlocking}
              style={{ fontSize: 12, padding: "6px 14px", color: "var(--c-60a5fa)" }}
              title="Release the magnetic lock for the configured time"
            >
              {unlocking ? "Opening..." : "Open Gate"}
            </button>
          )}

          {doorMessage && (
            <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>{doorMessage}</span>
          )}
        </div>
      </div>

      {/* Terminal state and door log — only when a terminal is the active device. */}
      {terminalActive && <DeviceStatusStrip />}

      {/* Live Stream Feed Card */}
      <div
        style={{
          background: "var(--c-141417)",
          borderRadius: 10,
          padding: "20px 24px",
          border: "1px solid var(--c-27272e)",
          boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
          display: "flex",
          flexDirection: "column",
          minHeight: 460,
          width: "100%",
          boxSizing: "border-box",
        }}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 16 }}>
          <div>
            <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>
              Live Attendance Feed ({results.length})
            </h4>
            <p style={{ margin: "2px 0 0", fontSize: 12, color: "var(--c-94a3b8)" }}>
              Real-time member biometric verification stream
            </p>
          </div>

          <button
            className="button ghost"
            onClick={() => setResults([])}
            disabled={results.length === 0}
            style={{ fontSize: 12, padding: "4px 10px" }}
          >
            Clear Feed
          </button>
        </div>

        <div
          ref={listRef}
          style={{
            display: "flex",
            flexDirection: "column",
            gap: 10,
            maxHeight: 520,
            overflowY: "auto",
            paddingRight: 4,
          }}
        >
          {results.length === 0 ? (
            <div style={{ textAlign: "center", padding: "64px 20px", color: "var(--c-94a3b8)", fontSize: 13 }}>
              Ready for check-in. Place finger on scanner or enter Member ID above.
            </div>
          ) : (
            results.map((r, idx) => (
              <ResultRow key={idx} r={r} addons={addonsByMember.get(r.member_id) ?? []} calendar={addonCalendar} />
            ))
          )}
        </div>
      </div>
    </div>
  );
}

function ResultRow({
  r,
  addons,
  calendar,
}: {
  r: AttendanceResultDto;
  addons: MemberAddonBadgeDto[];
  calendar: { calendar: "gc" | "et" };
}) {
  const isStaff = r.subject_type === "staff" || r.staff_id != null;

  const getMessageColor = () => {
    if (isStaff && r.was_recorded_now) return "var(--c-4ade80)";
    if (isStaff && r.status === "late") return "var(--c-fbbf24)";
    if (isStaff && r.status === "error") return "var(--c-f87171)";
    if (r.was_recorded_now && r.status === "active") return "var(--c-4ade80)";
    if (r.checked_in_today && r.status === "active") return "var(--c-4ade80)";
    if (r.message === "Checked in") return "var(--c-4ade80)";
    if (r.message === "Member is pending" || r.status === "pending") return "var(--c-fbbf24)";
    if (r.message === "Member is frozen" || r.status === "frozen") return "var(--c-38bdf8)";
    if (r.message === "Member is inactive" || r.status === "inactive") return "var(--c-f87171)";
    if (
      r.status === "nomatch" ||
      r.status === "error" ||
      r.member_id === 0 ||
      r.message.includes("not recognized") ||
      r.message.includes("failed")
    ) {
      return "var(--c-f87171)";
    }
    return "var(--c-fbbf24)";
  };

  const planColors = usePlanColors();
  const planColor = planColors && r.service_color ? r.service_color : null;
  const statusColor =
    r.status === "active"
      ? "var(--c-4ade80)"
      : r.status === "frozen"
      ? "var(--c-38bdf8)"
      : r.status === "pending"
      ? "var(--c-fbbf24)"
      : "var(--c-f87171)";

  if (isStaff) {
    const localeTimeOpts: Intl.DateTimeFormatOptions = {
      hour: "2-digit",
      minute: "2-digit",
    };
    const timeStr =
      r.scanned_at != null
        ? new Date(r.scanned_at).toLocaleTimeString(undefined, localeTimeOpts)
        : "";
    const isLate = r.status === "late";

    return (
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 12,
          padding: "14px 18px",
          background: isLate ? "rgba(var(--rgb-amber), 0.08)" : "var(--c-0c0c0e)",
          border: `1px solid ${isLate ? "rgba(var(--rgb-amber), 0.4)" : "var(--c-27272e)"}`,
          borderRadius: 8,
        }}
      >
        <div style={{ display: "grid", gap: 3 }}>
          <div style={{ fontWeight: 600, fontSize: 14, color: "var(--c-ffffff)" }}>
            Staff: {r.full_name || "Unknown"}
          </div>
          <div style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
            {r.staff_id != null && `ID: #${r.staff_id}`}
            {timeStr ? ` · ${timeStr}` : ""}
          </div>
        </div>
        <div style={{ fontWeight: 600, color: getMessageColor(), fontSize: 13 }}>
          {isLate ? "Staff Late Check-in" : r.message || `Checked in at ${timeStr}`}
        </div>
      </div>
    );
  }

  return (
    <div
      style={{
        display: "flex",
        alignItems: "center",
        justifyContent: "space-between",
        gap: 12,
        padding: "14px 18px",
        // The whole card takes a soft tint of the plan's color.
        background: planColor ? tint(planColor, 12) : "var(--c-0c0c0e)",
        border: `1px solid ${planColor ? tint(planColor, 45) : "var(--c-27272e)"}`,
        borderRadius: 8,
      }}
    >
      <div style={{ display: "grid", gap: 3 }}>
        <div style={{ fontWeight: 600, fontSize: 14, color: "var(--c-ffffff)" }}>
          {r.full_name || "Unknown Member"}
        </div>
        <div style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
          Services:{" "}
          {planColor && (
            <span
              aria-hidden="true"
              style={{ display: "inline-block", width: 8, height: 8, borderRadius: "50%", background: planColor, marginRight: 5 }}
            />
          )}
          <span style={{ color: "var(--c-ffffff)", fontWeight: 600 }}>{r.service_name?.trim() || "Standard"}</span>
          {" · "}
          ID: <span style={{ fontFamily: "monospace", color: "var(--c-cbd5e1)" }}>#{r.member_id}</span>
          {" · "}
          Status: <span style={{ color: statusColor, fontWeight: 600, textTransform: "capitalize" }}>{r.status}</span>
          {r.days_left != null && (
            <>
              {" · "}
              <span
                style={{
                  fontWeight: 600,
                  color: r.days_left <= 3 ? "var(--c-f87171)" : r.days_left <= 7 ? "var(--c-fbbf24)" : "var(--c-4ade80)",
                }}
              >
                {r.days_left <= 0 ? "Expired" : `${r.days_left}d left`}
              </span>
            </>
          )}
        </div>
        {addons.length > 0 && (
          <div style={{ marginTop: 3 }}>
            <AddonBadges list={addons} calendar={calendar} emptyText={null} max={4} />
          </div>
        )}
      </div>
      <div style={{ fontWeight: 600, color: getMessageColor(), fontSize: 13 }}>
        {r.message}
      </div>
    </div>
  );
}

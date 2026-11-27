import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  deviceListCredentials,
  deviceGrantAccessMethods,
  deviceRemoveCredential,
  deviceCancelEnrollment,
  type DeviceCredentialDto,
  type AccessMethodKind,
} from "../api/tauri";
import { generatePin, notifyCredentialsChanged, useActiveAccessDevice } from "../utils/accessDevice";
import Dsf881AccessManager from "./Dsf881AccessManager";

export const MAX_FINGERS = 3;

/** A slot the person may fill, rendered whether or not it is filled yet. */
interface Slot {
  key: string;
  method: AccessMethodKind;
  fingerIndex: number;
  label: string;
  capturedAtTerminal: boolean;
}

const SLOTS: Slot[] = [
  { key: "face", method: "face", fingerIndex: 0, label: "Face", capturedAtTerminal: true },
  ...Array.from({ length: MAX_FINGERS }, (_, i) => ({
    key: `finger:${i}`,
    method: "finger" as AccessMethodKind,
    fingerIndex: i,
    label: `Fingerprint ${i + 1}`,
    capturedAtTerminal: true,
  })),
  { key: "card", method: "card", fingerIndex: 0, label: "RFID Card", capturedAtTerminal: false },
  { key: "password", method: "password", fingerIndex: 0, label: "PIN", capturedAtTerminal: false },
];

function errText(e: unknown, fallback: string): string {
  if (e && typeof e === "object" && "message" in e) {
    const m = (e as { message?: unknown }).message;
    if (typeof m === "string" && m) return m;
  }
  return typeof e === "string" ? e : fallback;
}

/**
 * Registers access methods one at a time, under the operator's control.
 *
 * Enrolment occupies the terminal: it takes over the screen until the person
 * presents themselves. Queuing several at once means the member is marched through
 * prompts they did not choose, with no way to stop partway and no confirmation that
 * any of it worked. So exactly one enrolment is ever outstanding here, its result is
 * shown before anything else can start, and the operator decides when they have
 * enough.
 */
function SenseFaceAccessMethodsManager({
  subjectType,
  subjectId,
  personName,
  onChanged,
}: {
  subjectType: "member" | "staff";
  subjectId: number;
  personName?: string;
  onChanged?: (enrolledCount: number) => void;
}) {
  const [credentials, setCredentials] = useState<DeviceCredentialDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [busySlot, setBusySlot] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [devicePin, setDevicePin] = useState<string | null>(null);
  const [valueDraft, setValueDraft] = useState<Record<string, string>>({});

  // Live connection state. "Enabled in Settings" is not enough to send someone to
  // the terminal: it has to be listening, or they stand there and nothing happens.
  const { terminalActive, terminalConnected, loading: deviceLoading } = useActiveAccessDevice();
  const offline = !deviceLoading && terminalActive && !terminalConnected;

  const load = useCallback(async () => {
    try {
      const list = await deviceListCredentials(subjectType, subjectId);
      setCredentials(list);
      if (list.length > 0) setDevicePin(list[0].device_pin);
      onChanged?.(list.filter((c) => c.state === "enrolled").length);
    } catch (e: unknown) {
      setError(errText(e, "Could not load access methods"));
    } finally {
      setLoading(false);
    }
  }, [subjectType, subjectId, onChanged]);

  useEffect(() => {
    load();
  }, [load]);

  // The terminal confirms asynchronously; without this the slot would sit on
  // "waiting" until the screen was reopened.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    (async () => {
      try {
        unlisten = await listen<{
          subject_type: string | null;
          subject_id: number | null;
          method: string;
          finger_index: number;
        }>("device:enroll_result", (ev) => {
          if (ev.payload.subject_id !== subjectId || ev.payload.subject_type !== subjectType) {
            return;
          }
          setBusySlot(null);
          setNotice(
            `${ev.payload.method === "finger" ? `Fingerprint ${ev.payload.finger_index + 1}` : "Face"} registered.`
          );
          load();
        });
      } catch (e) {
        console.error("enroll_result listener", e);
      }
    })();
    return () => {
      if (unlisten) unlisten();
    };
  }, [subjectType, subjectId, load]);

  useEffect(() => {
    if (!offline || busySlot === null) return;
    const slot = SLOTS.find((s) => s.key === busySlot);
    if (!slot?.capturedAtTerminal) return;
    setNotice(null);
    setError(
      `The terminal went offline before the ${slot.label.toLowerCase()} was registered. Cancel it and enroll again once the terminal reconnects.`
    );
  }, [offline, busySlot]);

  const findCredential = (slot: Slot) =>
    credentials.find((c) => c.method === slot.method && c.finger_index === slot.fingerIndex);

  const startEnrollment = async (slot: Slot) => {
    setBusySlot(slot.key);
    setError(null);
    setNotice(null);
    try {
      const value = slot.capturedAtTerminal ? undefined : (valueDraft[slot.key] ?? "").trim();
      if (!slot.capturedAtTerminal && !value) {
        setError(`Enter a value for ${slot.label}`);
        setBusySlot(null);
        return;
      }

      const plan = await deviceGrantAccessMethods(subjectType, subjectId, [
        { method: slot.method, finger_index: slot.fingerIndex, value },
      ]);
      setDevicePin(plan.device_pin);

      if (slot.capturedAtTerminal) {
        setNotice(
          plan.terminal_enabled
            ? `Ask ${personName ?? "them"} to present their ${slot.label.toLowerCase()} at the terminal now.`
            : `Saved. ${slot.label} will be registered once the terminal is switched on.`
        );
        // Stays busy until the terminal reports back, so nothing else can be
        // started while the person is standing at the device.
        if (!plan.terminal_enabled) setBusySlot(null);
      } else {
        setNotice(`${slot.label} set.`);
        setBusySlot(null);
      }
      await load();
      notifyCredentialsChanged();
    } catch (e: unknown) {
      setError(errText(e, `Could not register ${slot.label}`));
      setBusySlot(null);
    }
  };

  const cancelEnrollment = async (slot: Slot) => {
    try {
      await deviceCancelEnrollment(subjectType, subjectId, slot.method, slot.fingerIndex);
      setBusySlot(null);
      setNotice(`${slot.label} cancelled.`);
      await load();
      notifyCredentialsChanged();
    } catch (e: unknown) {
      setError(errText(e, "Could not cancel"));
    }
  };

  const removeCredential = async (slot: Slot) => {
    setBusySlot(slot.key);
    setError(null);
    setNotice(null);
    try {
      await deviceRemoveCredential(subjectType, subjectId, slot.method, slot.fingerIndex);
      setNotice(`${slot.label} removed.`);
      await load();
      notifyCredentialsChanged();
    } catch (e: unknown) {
      setError(errText(e, "Could not remove"));
    } finally {
      setBusySlot(null);
    }
  };

  if (loading) {
    return <div style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>Loading access methods...</div>;
  }

  const anyBusy = busySlot !== null;
  const enrolledCount = credentials.filter((c) => c.state === "enrolled").length;

  return (
    <div style={{ display: "grid", gap: 10 }}>
      {devicePin && (
        <div style={{ fontSize: 11, color: "var(--c-94a3b8)" }}>
          Terminal user ID <strong style={{ color: "var(--c-f1f5f9)" }}>{devicePin}</strong> ·{" "}
          {enrolledCount === 0 ? "nothing registered yet" : `${enrolledCount} registered`}
        </div>
      )}

      {offline && (
        <div
          style={{
            background: "rgba(var(--rgb-amber), 0.10)",
            border: "1px solid rgba(var(--rgb-amber), 0.35)",
            borderRadius: 6,
            padding: "8px 12px",
            color: "var(--c-fbbf24)",
            fontSize: 12,
            lineHeight: 1.5,
          }}
        >
          The terminal is offline. Face and fingerprint can be registered once it reconnects.
          Card and PIN can still be set here and reach the terminal when it is back.
        </div>
      )}

      {error && <div style={{ fontSize: 12, color: "var(--c-fca5a5)" }}>{error}</div>}
      {notice && <div style={{ fontSize: 12, color: "var(--c-4ade80)" }}>{notice}</div>}

      <div style={{ display: "grid", gap: 6 }}>
        {SLOTS.map((slot) => {
          const cred = findCredential(slot);
          const enrolled = cred?.state === "enrolled";
          // Only an enrolment started in this session is actually waiting at the
          // terminal. A pending row from earlier is an interrupted attempt: its command
          // expires, so claiming it is still "waiting" would be false.
          const waiting = busySlot === slot.key;
          const unfinished = !waiting && cred?.state === "pending";
          // Capture needs a live terminal; card and PIN are queued either way.
          const captureBlocked = slot.capturedAtTerminal && offline;

          return (
            <div
              key={slot.key}
              style={{
                display: "flex",
                alignItems: "center",
                gap: 10,
                padding: "8px 12px",
                borderRadius: 6,
                background: enrolled ? "rgba(var(--rgb-green), 0.08)" : "var(--c-0c0c0e)",
                border: `1px solid ${
                  enrolled
                    ? "rgba(var(--rgb-green), 0.3)"
                    : waiting && !offline
                    ? "rgba(var(--rgb-amber), 0.4)"
                    : "var(--c-27272e)"
                }`,
              }}
            >
              <span style={{ fontSize: 13, color: enrolled ? "var(--c-4ade80)" : "var(--c-64748b)", width: 16 }}>
                {enrolled ? "✓" : waiting ? "…" : "○"}
              </span>

              <span
                style={{
                  fontSize: 13,
                  fontWeight: 600,
                  color: enrolled ? "var(--c-4ade80)" : "var(--c-e2e8f0)",
                  minWidth: 110,
                }}
              >
                {slot.label}
              </span>

              {slot.method === "card" && enrolled && cred?.value && (
                <span style={{ fontSize: 11, color: "var(--c-94a3b8)", fontFamily: "monospace" }}>
                  {cred.value}
                </span>
              )}
              {slot.method === "password" && enrolled && (
                <span style={{ fontSize: 11, color: "var(--c-94a3b8)" }}>set</span>
              )}

              {/* Value entry for the methods pushed from here rather than captured. */}
              {!slot.capturedAtTerminal && !enrolled && (
                <input
                  className="input"
                  placeholder={slot.method === "card" ? "Card number" : "4-6 digits"}
                  value={valueDraft[slot.key] ?? ""}
                  disabled={anyBusy}
                  onChange={(e) =>
                    setValueDraft((prev) => ({
                      ...prev,
                      [slot.key]:
                        slot.method === "password"
                          ? e.target.value.replace(/[^0-9]/g, "").slice(0, 6)
                          : e.target.value,
                    }))
                  }
                  onFocus={() => {
                    if (slot.method === "password" && !valueDraft[slot.key]) {
                      setValueDraft((prev) => ({ ...prev, [slot.key]: generatePin() }));
                    }
                  }}
                  style={{ width: 130, fontSize: 12, padding: "4px 8px" }}
                />
              )}

              <span style={{ marginLeft: "auto", display: "flex", gap: 6 }}>
                {waiting ? (
                  <>
                    <span
                      style={{
                        fontSize: 11,
                        color: offline && slot.capturedAtTerminal ? "var(--c-f87171)" : "var(--c-fbbf24)",
                        alignSelf: "center",
                      }}
                    >
                      {offline && slot.capturedAtTerminal ? "terminal offline" : "waiting at terminal"}
                    </span>
                    <button
                      className="button ghost"
                      onClick={() => cancelEnrollment(slot)}
                      style={{ fontSize: 11, padding: "4px 10px" }}
                    >
                      Cancel
                    </button>
                  </>
                ) : enrolled ? (
                  <>
                    {slot.capturedAtTerminal && (
                      <button
                        className="button ghost"
                        disabled={anyBusy || captureBlocked}
                        onClick={() => startEnrollment(slot)}
                        title={captureBlocked ? "The terminal is offline" : undefined}
                        style={{ fontSize: 11, padding: "4px 10px" }}
                      >
                        Replace
                      </button>
                    )}
                    <button
                      className="button ghost"
                      disabled={anyBusy}
                      onClick={() => removeCredential(slot)}
                      style={{ fontSize: 11, padding: "4px 10px", color: "var(--c-f87171)" }}
                    >
                      Remove
                    </button>
                  </>
                ) : (
                  <>
                    {unfinished && (
                      <span style={{ fontSize: 11, color: "var(--c-94a3b8)", alignSelf: "center" }}>
                        not finished
                      </span>
                    )}
                    <button
                      className="button"
                      disabled={anyBusy || captureBlocked}
                      onClick={() => startEnrollment(slot)}
                      style={{ fontSize: 11, padding: "5px 12px" }}
                      title={
                        captureBlocked
                          ? "The terminal is offline. Enroll once it reconnects."
                          : anyBusy
                          ? "Finish or cancel the current registration first"
                          : undefined
                      }
                    >
                      {slot.capturedAtTerminal ? (unfinished ? "Enroll again" : "Enroll") : "Set"}
                    </button>
                    {unfinished && (
                      <button
                        className="button ghost"
                        disabled={anyBusy}
                        onClick={() => cancelEnrollment(slot)}
                        style={{ fontSize: 11, padding: "4px 10px" }}
                      >
                        Cancel
                      </button>
                    )}
                  </>
                )}
              </span>
            </div>
          );
        })}
      </div>
    </div>
  );
}

/**
 * Access methods for whichever networked terminal the gym runs. DS-F881 gyms hold the
 * same people on several terminals, so they get a manager that shows each terminal.
 */
export default function AccessMethodsManager(props: {
  subjectType: "member" | "staff";
  subjectId: number;
  personName?: string;
  onChanged?: (enrolledCount: number) => void;
}) {
  const { isDsf881, loading } = useActiveAccessDevice();
  if (loading) return <div style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>Loading access methods...</div>;
  return isDsf881 ? <Dsf881AccessManager {...props} /> : <SenseFaceAccessMethodsManager {...props} />;
}

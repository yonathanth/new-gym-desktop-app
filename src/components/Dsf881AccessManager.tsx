import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  dsf881Enroll,
  dsf881RemoveCredential,
  dsf881RemoveStray,
  dsf881ResyncSubject,
  dsf881SetValue,
  dsf881SubjectAccess,
  type AccessMethodKind,
  type Dsf881SubjectAccess,
  type Dsf881SubjectTerminal,
} from "../api/tauri";
import { useAuth } from "../AuthContext";
import {
  CREDENTIALS_CHANGED_EVENT,
  generatePin,
  notifyCredentialsChanged,
  useActiveAccessDevice,
} from "../utils/accessDevice";

/** The terminal holds one face and up to three fingerprints per person. */
const MAX_FINGERS = 3;

interface Slot {
  key: string;
  method: AccessMethodKind;
  fingerIndex: number;
  label: string;
  captured: boolean;
}

const SLOTS: Slot[] = [
  { key: "face", method: "face", fingerIndex: 0, label: "Face", captured: true },
  ...Array.from({ length: MAX_FINGERS }, (_, i) => ({
    key: `finger:${i}`,
    method: "finger" as AccessMethodKind,
    fingerIndex: i,
    label: `Fingerprint ${i + 1}`,
    captured: true,
  })),
  { key: "card", method: "card", fingerIndex: 0, label: "RFID Card", captured: false },
  { key: "password", method: "password", fingerIndex: 0, label: "PIN", captured: false },
];

const TEXT_MUTED = "var(--c-94a3b8)";
const GREEN = "var(--c-4ade80)";
const AMBER = "var(--c-fbbf24)";
const RED = "var(--c-f87171)";

function errText(e: unknown, fallback: string): string {
  if (e && typeof e === "object" && "message" in e) {
    const m = (e as { message?: unknown }).message;
    if (typeof m === "string" && m) return m;
  }
  return typeof e === "string" ? e : fallback;
}

function relative(iso: string | null): string {
  if (!iso) return "";
  const then = new Date(iso).getTime();
  if (Number.isNaN(then)) return "";
  const mins = Math.round((Date.now() - then) / 60000);
  if (mins < 1) return "just now";
  if (mins < 60) return `${mins} min ago`;
  const hours = Math.round(mins / 60);
  if (hours < 24) return `${hours} h ago`;
  return new Date(iso).toLocaleDateString();
}

function expiryText(access: Dsf881SubjectAccess): { text: string; color: string } {
  if (!access.enabled) {
    const why: Record<string, string> = {
      expired: "membership expired",
      frozen: "membership frozen",
      pending: "membership not started",
      inactive: "membership inactive",
      usage_exhausted: "sessions used up",
      staff_suspended: "staff suspended",
      staff_terminated: "staff access ended",
    };
    return { text: `Blocked at the terminals: ${why[access.reason] ?? access.reason}`, color: RED };
  }
  if (!access.expiration || access.expiration >= 4_102_000_000) {
    return { text: "Allowed at the terminals, no expiry", color: GREEN };
  }
  const date = new Date(access.expiration * 1000).toLocaleDateString();
  return { text: `Allowed at the terminals until ${date}`, color: GREEN };
}

/** A terminal's state for one slot: on it, on its way, or absent. */
function slotStateOn(t: Dsf881SubjectTerminal, slot: Slot): "enrolled" | "pending" | null {
  const c = t.credentials.find((c) => c.method === slot.method && c.finger_index === slot.fingerIndex);
  if (!c) return null;
  return c.state === "enrolled" ? "enrolled" : "pending";
}

function TerminalChip({ name, state }: { name: string; state: "enrolled" | "pending" | null }) {
  const color = state === "enrolled" ? GREEN : state === "pending" ? AMBER : "var(--c-52525b, #52525b)";
  const mark = state === "enrolled" ? "✓" : state === "pending" ? "…" : "–";
  const title =
    state === "enrolled"
      ? `On ${name}`
      : state === "pending"
      ? `Waiting to be copied to ${name}`
      : `Not on ${name}`;
  return (
    <span
      title={title}
      style={{
        display: "inline-flex",
        alignItems: "center",
        gap: 4,
        fontSize: 10.5,
        padding: "2px 7px",
        borderRadius: 999,
        border: `1px solid color-mix(in srgb, ${color} 45%, transparent)`,
        color,
        whiteSpace: "nowrap",
        maxWidth: 120,
        overflow: "hidden",
        textOverflow: "ellipsis",
      }}
    >
      {mark} {name}
    </span>
  );
}

/**
 * Access methods for a person on the gym's DS-F881 terminals.
 *
 * One row per method, with a chip per terminal showing where it is actually held. A
 * face or fingerprint is captured at one terminal (the default one unless another is
 * picked) and then copied to the others by the app; card and PIN go to all of them.
 */
export default function Dsf881AccessManager({
  subjectType,
  subjectId,
  personName,
  onChanged,
  showTerminals = true,
}: {
  subjectType: "member" | "staff";
  subjectId: number;
  personName?: string;
  onChanged?: (enrolledCount: number) => void;
  /** The per-terminal sync list. Off where space is tight and the member page shows it. */
  showTerminals?: boolean;
}) {
  const [access, setAccess] = useState<Dsf881SubjectAccess | null>(null);
  const [loading, setLoading] = useState(true);
  const [busySlot, setBusySlot] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [valueDraft, setValueDraft] = useState<Record<string, string>>({});
  const [terminalId, setTerminalId] = useState<number | null>(null);
  const [resyncing, setResyncing] = useState(false);
  // A face or finger refused because a leftover terminal user already holds it.
  const [blocker, setBlocker] = useState<{ terminalId: number; pin: string; label: string } | null>(null);
  const [freeing, setFreeing] = useState(false);
  const { can } = useAuth();
  const canFree = can("devices.configure");
  // Which capture this screen is still waiting for. Cancelling moves it on, so a late
  // answer for an abandoned capture does not overwrite what the screen now shows.
  const attempt = useRef(0);
  // Switched off in Settings is not the same as unreachable, and needs a different fix.
  const { terminalActive, loading: deviceLoading } = useActiveAccessDevice();
  const switchedOff = !deviceLoading && !terminalActive;

  const load = useCallback(async () => {
    try {
      const a = await dsf881SubjectAccess(subjectType, subjectId);
      setAccess(a);
      onChanged?.(a.methods.filter((m) => m.on_terminals > 0).length);
      setTerminalId((current) => {
        if (current !== null && a.terminals.some((t) => t.terminal_id === current)) return current;
        return (a.terminals.find((t) => t.is_enroll_default) ?? a.terminals[0])?.terminal_id ?? null;
      });
    } catch (e: unknown) {
      setError(errText(e, "Could not load access methods"));
    } finally {
      setLoading(false);
    }
  }, [subjectType, subjectId, onChanged]);

  useEffect(() => {
    load();
  }, [load]);

  // Copies to the other terminals finish in the background; refresh as they land.
  useEffect(() => {
    let cancelled = false;
    const unlisteners: Array<() => void> = [];
    for (const evt of ["device:command_result", "device:enroll_result", "device:online", "device:offline"]) {
      listen<{ subject_type?: string; subject_id?: number }>(evt, (ev) => {
        const p = ev.payload ?? {};
        if (p.subject_id !== undefined && (p.subject_id !== subjectId || p.subject_type !== subjectType)) return;
        load();
      })
        .then((fn) => (cancelled ? fn() : unlisteners.push(fn)))
        .catch(() => {});
    }
    window.addEventListener(CREDENTIALS_CHANGED_EVENT, load);
    return () => {
      cancelled = true;
      unlisteners.forEach((fn) => fn());
      window.removeEventListener(CREDENTIALS_CHANGED_EVENT, load);
    };
  }, [subjectType, subjectId, load]);

  const selectedTerminal = useMemo(
    () => access?.terminals.find((t) => t.terminal_id === terminalId) ?? null,
    [access, terminalId]
  );

  const enroll = async (slot: Slot) => {
    if (!selectedTerminal) return;
    const mine = ++attempt.current;
    setBusySlot(slot.key);
    setError(null);
    setBlocker(null);
    setNotice(`Ask ${personName ?? "them"} to present their ${slot.label.toLowerCase()} at ${selectedTerminal.name} now.`);
    try {
      const outcome = await dsf881Enroll({
        subjectType,
        subjectId,
        terminalId: selectedTerminal.terminal_id,
        method: slot.method as "face" | "finger",
        fingerIndex: slot.fingerIndex,
      });
      if (attempt.current !== mine) {
        // Cancelled here meanwhile. A capture that happened anyway still counts.
        await load();
        return;
      }
      if (outcome.ok) {
        setNotice(outcome.message);
      } else {
        setNotice(null);
        setError(outcome.message);
        if (outcome.duplicate_pin && outcome.duplicate_removable) {
          setBlocker({ terminalId: outcome.terminal_id, pin: outcome.duplicate_pin, label: slot.label.toLowerCase() });
        }
      }
      await load();
      notifyCredentialsChanged();
    } catch (e: unknown) {
      if (attempt.current !== mine) return;
      setNotice(null);
      setError(errText(e, `Could not register ${slot.label.toLowerCase()}`));
    } finally {
      if (attempt.current === mine) setBusySlot(null);
    }
  };

  // Removes the leftover terminal user holding this face, so it can be registered.
  const freeBlocker = async () => {
    if (!blocker) return;
    setFreeing(true);
    try {
      await dsf881RemoveStray(blocker.terminalId, blocker.pin);
      setError(null);
      setBlocker(null);
      setNotice(`Removed the old entry (ID ${blocker.pin}) from the terminal. Register the ${blocker.label} again.`);
    } catch (e: unknown) {
      setError(errText(e, "Could not remove the old entry"));
    } finally {
      setFreeing(false);
    }
  };

  const cancelWait = () => {
    attempt.current++;
    setBusySlot(null);
    setError(null);
    setNotice("Stopped waiting. If they were already captured, it will still appear here.");
  };

  const setValue = async (slot: Slot) => {
    const value = (valueDraft[slot.key] ?? "").trim();
    if (!value) {
      setError(`Enter a value for ${slot.label}`);
      return;
    }
    setBusySlot(slot.key);
    setError(null);
    setNotice(null);
    try {
      await dsf881SetValue(subjectType, subjectId, slot.method as "card" | "password", value);
      setValueDraft((d) => ({ ...d, [slot.key]: "" }));
      setNotice(`${slot.label} set. Sending to every terminal.`);
      await load();
      notifyCredentialsChanged();
    } catch (e: unknown) {
      setError(errText(e, `Could not set ${slot.label}`));
    } finally {
      setBusySlot(null);
    }
  };

  const remove = async (slot: Slot) => {
    setBusySlot(slot.key);
    setError(null);
    setNotice(null);
    try {
      await dsf881RemoveCredential(subjectType, subjectId, slot.method, slot.fingerIndex);
      setNotice(`${slot.label} removed from every terminal.`);
      await load();
      notifyCredentialsChanged();
    } catch (e: unknown) {
      setError(errText(e, "Could not remove"));
    } finally {
      setBusySlot(null);
    }
  };

  const resync = async () => {
    setResyncing(true);
    setError(null);
    try {
      await dsf881ResyncSubject(subjectType, subjectId);
      setNotice("Sending to every terminal again.");
      await load();
    } catch (e: unknown) {
      setError(errText(e, "Could not resend"));
    } finally {
      setResyncing(false);
    }
  };

  if (loading) {
    return <div style={{ fontSize: 12, color: TEXT_MUTED }}>Loading access methods...</div>;
  }
  if (!access) {
    return error ? <div style={{ fontSize: 12, color: "var(--c-fca5a5)" }}>{error}</div> : null;
  }
  if (access.terminals.length === 0) {
    return (
      <div style={{ fontSize: 12, color: TEXT_MUTED, lineHeight: 1.6 }}>
        No terminals are set up yet. Add them in Settings → Access Device.
      </div>
    );
  }

  const anyBusy = busySlot !== null;
  const onAll = access.terminals.filter((t) => t.on_terminal).length;
  const expiry = expiryText(access);
  const needsAttention = access.terminals.some((t) => t.blocked || (!t.on_terminal && !t.pending));
  const captureBlocked = switchedOff || !selectedTerminal?.connected;

  return (
    <div style={{ display: "grid", gap: 12 }}>
      {/* Identity and what the terminals will do with this person. */}
      <div style={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: "4px 12px", fontSize: 11.5 }}>
        <span style={{ color: TEXT_MUTED }}>
          Terminal user ID <strong style={{ color: "var(--c-f1f5f9)" }}>{access.device_pin}</strong>
        </span>
        <span style={{ color: TEXT_MUTED }}>
          On {onAll} of {access.terminal_count} terminal{access.terminal_count === 1 ? "" : "s"}
        </span>
        <span style={{ color: expiry.color }}>{expiry.text}</span>
      </div>

      {/* Where captures happen. */}
      <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
        <span style={{ fontSize: 12, color: TEXT_MUTED }}>Register at</span>
        <select
          className="input"
          value={terminalId ?? ""}
          disabled={anyBusy}
          onChange={(e) => setTerminalId(Number(e.target.value))}
          style={{ width: "auto", minWidth: 180, fontSize: 12, padding: "5px 8px" }}
        >
          {access.terminals.map((t) => (
            <option key={t.terminal_id} value={t.terminal_id}>
              {t.name}
              {t.is_enroll_default ? " (default)" : ""}
              {switchedOff || t.connected ? "" : " (offline)"}
            </option>
          ))}
        </select>
        {switchedOff ? (
          <span style={{ fontSize: 11.5, color: AMBER }}>
            The terminals are switched off in Settings → Access Device. Turn on Enabled to register.
          </span>
        ) : (
          captureBlocked && (
            <span style={{ fontSize: 11.5, color: AMBER }}>
              Not reachable right now. Face and fingerprint need it online; card and PIN can still be set.
            </span>
          )
        )}
      </div>

      {error && <div style={{ fontSize: 12, color: "var(--c-fca5a5)", lineHeight: 1.5 }}>{error}</div>}
      {blocker && (
        <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
          {canFree ? (
            <button
              className="button ghost"
              onClick={freeBlocker}
              disabled={freeing}
              title="Deletes that one leftover user from the terminal. Nobody in the app is linked to it."
              style={{ fontSize: 12, padding: "5px 12px", color: AMBER }}
            >
              {freeing ? "Removing..." : `Remove old entry ${blocker.pin} from the terminal`}
            </button>
          ) : (
            <span style={{ fontSize: 12, color: TEXT_MUTED }}>Ask a manager to remove the old entry from the terminal.</span>
          )}
        </div>
      )}
      {notice && <div style={{ fontSize: 12, color: GREEN, lineHeight: 1.5 }}>{notice}</div>}

      {/* One row per method, with where it is held. */}
      <div style={{ display: "grid", gap: 6 }}>
        {SLOTS.map((slot) => {
          const method = access.methods.find((m) => m.method === slot.method && m.finger_index === slot.fingerIndex);
          const has = !!method;
          const everywhere = has && method!.on_terminals === access.terminal_count;
          const waiting = busySlot === slot.key && slot.captured;
          return (
            <div
              key={slot.key}
              style={{
                display: "grid",
                gridTemplateColumns: "16px minmax(96px, auto) 1fr auto",
                alignItems: "center",
                gap: 10,
                padding: "8px 12px",
                borderRadius: 6,
                background: everywhere ? "rgba(var(--rgb-green), 0.07)" : "var(--c-0c0c0e)",
                border: `1px solid ${
                  waiting
                    ? "rgba(var(--rgb-amber), 0.45)"
                    : everywhere
                    ? "rgba(var(--rgb-green), 0.28)"
                    : "var(--c-27272e)"
                }`,
              }}
            >
              <span style={{ fontSize: 13, color: everywhere ? GREEN : has ? AMBER : "var(--c-64748b)" }}>
                {everywhere ? "✓" : has || waiting ? "…" : "○"}
              </span>
              <span style={{ fontSize: 13, fontWeight: 600, color: everywhere ? GREEN : "var(--c-e2e8f0)" }}>
                {slot.label}
                {slot.method === "card" && method?.value && (
                  <span style={{ fontWeight: 400, fontSize: 11, color: TEXT_MUTED, fontFamily: "monospace", marginLeft: 8 }}>
                    {method.value}
                  </span>
                )}
              </span>

              <span style={{ display: "flex", flexWrap: "wrap", gap: 4, minWidth: 0 }}>
                {waiting ? (
                  <span style={{ fontSize: 11.5, color: AMBER }}>Waiting at {selectedTerminal?.name}...</span>
                ) : has ? (
                  access.terminals.map((t) => (
                    <TerminalChip key={t.terminal_id} name={t.name} state={slotStateOn(t, slot)} />
                  ))
                ) : !slot.captured ? (
                  <input
                    className="input"
                    placeholder={slot.method === "card" ? "Card number" : "4-6 digits"}
                    value={valueDraft[slot.key] ?? ""}
                    disabled={anyBusy}
                    onChange={(e) =>
                      setValueDraft((d) => ({
                        ...d,
                        [slot.key]: e.target.value.replace(/[^0-9]/g, "").slice(0, slot.method === "password" ? 6 : 20),
                      }))
                    }
                    onFocus={() => {
                      if (slot.method === "password" && !valueDraft[slot.key]) {
                        setValueDraft((d) => ({ ...d, [slot.key]: generatePin() }));
                      }
                    }}
                    style={{ width: 140, fontSize: 12, padding: "4px 8px" }}
                  />
                ) : null}
              </span>

              <span style={{ display: "flex", gap: 6, justifyContent: "flex-end" }}>
                {waiting ? (
                  <button
                    className="button ghost"
                    onClick={cancelWait}
                    style={{ fontSize: 11, padding: "4px 10px" }}
                  >
                    Cancel
                  </button>
                ) : has ? (
                  <>
                    {slot.captured && (
                      <button
                        className="button ghost"
                        disabled={anyBusy || captureBlocked}
                        onClick={() => enroll(slot)}
                        title={captureBlocked ? "The selected terminal is not reachable" : undefined}
                        style={{ fontSize: 11, padding: "4px 10px" }}
                      >
                        Replace
                      </button>
                    )}
                    <button
                      className="button ghost"
                      disabled={anyBusy}
                      onClick={() => remove(slot)}
                      style={{ fontSize: 11, padding: "4px 10px", color: RED }}
                    >
                      Remove
                    </button>
                  </>
                ) : (
                  <button
                    className="button"
                    disabled={anyBusy || (slot.captured && captureBlocked)}
                    onClick={() => (slot.captured ? enroll(slot) : setValue(slot))}
                    title={
                      slot.captured && captureBlocked
                        ? "The selected terminal is not reachable"
                        : anyBusy
                        ? "Finish the current registration first"
                        : undefined
                    }
                    style={{ fontSize: 11, padding: "5px 12px" }}
                  >
                    {slot.captured ? "Enroll" : "Set"}
                  </button>
                )}
              </span>
            </div>
          );
        })}
      </div>

      {/* The person's record on each terminal. */}
      {showTerminals && (
        <div style={{ display: "grid", gap: 4 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <span style={{ fontSize: 12, fontWeight: 600, color: "var(--c-e2e8f0)" }}>Terminals</span>
            {needsAttention && (
              <button
                className="button ghost"
                disabled={resyncing}
                onClick={resync}
                style={{ marginLeft: "auto", fontSize: 11, padding: "3px 10px" }}
              >
                {resyncing ? "Sending..." : "Send again"}
              </button>
            )}
          </div>
          {access.terminals.map((t) => {
            const status = t.blocked
              ? { text: `Stopped retrying: ${t.last_error ?? "refused"}`, color: RED }
              : t.pending
              ? { text: t.connected ? "Sending..." : "Waiting for the terminal to come back", color: AMBER }
              : t.on_terminal
              ? { text: `Up to date${t.last_pushed_at ? `, ${relative(t.last_pushed_at)}` : ""}`, color: TEXT_MUTED }
              : { text: "Not on this terminal yet", color: AMBER };
            return (
              <div
                key={t.terminal_id}
                style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5, padding: "2px 0" }}
              >
                <span
                  title={t.connected ? "Reachable" : "Not reachable"}
                  style={{
                    width: 7,
                    height: 7,
                    borderRadius: "50%",
                    background: t.connected ? "var(--c-22c55e)" : "var(--c-6b7280)",
                    flexShrink: 0,
                  }}
                />
                <span style={{ color: "var(--c-cbd5e1)", minWidth: 110 }}>{t.name}</span>
                <span style={{ color: status.color }}>{status.text}</span>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  deviceGrantAccessMethods,
  deviceConfigGet,
  type AccessMethodRequest,
  type AccessMethodKind,
  type EnrollmentPlan,
} from "../api/tauri";
import {
  TERMINAL_ACCESS_METHODS,
  accessMethodLabel,
  generatePin,
  useActiveAccessDevice,
} from "../utils/accessDevice";

const CARD_STYLE: React.CSSProperties = {
  background: "var(--c-0c0c0e)",
  border: "1px solid var(--c-27272e)",
  borderRadius: 8,
  padding: "14px 16px",
  display: "grid",
  gap: 12,
};

const HINT: React.CSSProperties = { fontSize: 11, color: "var(--c-94a3b8)", lineHeight: 1.5 };

export interface AccessMethodSelection {
  face: boolean;
  fingerCount: number;
  card: boolean;
  cardValue: string;
  password: boolean;
  passwordValue: string;
}

export const EMPTY_SELECTION: AccessMethodSelection = {
  face: false,
  fingerCount: 0,
  card: false,
  cardValue: "",
  password: false,
  passwordValue: "",
};

/** Turns the UI selection into the request the backend expects. */
export function selectionToRequests(sel: AccessMethodSelection): AccessMethodRequest[] {
  const out: AccessMethodRequest[] = [];
  if (sel.face) out.push({ method: "face" });
  for (let i = 0; i < sel.fingerCount; i++) {
    out.push({ method: "finger", finger_index: i });
  }
  if (sel.card && sel.cardValue.trim()) {
    out.push({ method: "card", value: sel.cardValue.trim() });
  }
  if (sel.password && sel.passwordValue.trim()) {
    out.push({ method: "password", value: sel.passwordValue.trim() });
  }
  return out;
}

export function selectionIsEmpty(sel: AccessMethodSelection): boolean {
  return selectionToRequests(sel).length === 0;
}

/**
 * Lets staff choose how a member will get in, before the member record exists.
 *
 * Nothing is sent to the terminal from here — enrolment needs a PIN, which needs a
 * member id, which needs a save. The selection is handed to {@link AccessEnrollmentStep}
 * once the member has been created.
 */
export default function AccessMethodsPicker({
  value,
  onChange,
  disabled,
}: {
  value: AccessMethodSelection;
  onChange: (next: AccessMethodSelection) => void;
  disabled?: boolean;
}) {
  const { terminalActive } = useActiveAccessDevice();
  const set = (patch: Partial<AccessMethodSelection>) => onChange({ ...value, ...patch });

  const toggleRow = (
    key: AccessMethodKind,
    checked: boolean,
    onToggle: (next: boolean) => void,
    extra?: React.ReactNode
  ) => {
    const def = TERMINAL_ACCESS_METHODS.find((m) => m.key === key)!;
    return (
      <div key={key} style={{ display: "grid", gap: 6 }}>
        <label style={{ display: "flex", alignItems: "flex-start", gap: 10, cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={checked}
            disabled={disabled}
            onChange={(e) => onToggle(e.target.checked)}
            style={{ width: 16, height: 16, marginTop: 2, accentColor: "var(--c-ffffff)", cursor: "pointer" }}
          />
          <span>
            <span style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>{def.label}</span>
            <span style={{ ...HINT, display: "block" }}>{def.description}</span>
          </span>
        </label>
        {checked && extra}
      </div>
    );
  };

  return (
    <div style={CARD_STYLE}>
      <div style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>Access Methods</div>
      <div style={HINT}>
        Pick how this member gets in. Face and fingerprint are registered at the terminal
        after saving; card and PIN take effect straight away.
      </div>

      {/*
        The choice is worth recording before the hardware is on the wall — a gym
        routinely registers members during setup. It is stored against the member and
        applied the first time the terminal is switched on.
      */}
      {!terminalActive && (
        <div
          style={{
            background: "rgba(var(--rgb-amber), 0.1)",
            border: "1px solid rgba(var(--rgb-amber), 0.35)",
            borderRadius: 6,
            padding: "8px 12px",
            color: "var(--c-fbbf24)",
            fontSize: 12,
            lineHeight: 1.5,
          }}
        >
          The door terminal is not active yet. Your selection is saved with the member and
          will be registered automatically once the terminal is enabled.
        </div>
      )}

      {toggleRow("face", value.face, (next) => set({ face: next }))}

      {toggleRow(
        "finger",
        value.fingerCount > 0,
        (next) => set({ fingerCount: next ? 1 : 0 }),
        <div style={{ display: "flex", alignItems: "center", gap: 8, paddingLeft: 26 }}>
          <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>How many fingers</span>
          <select
            className="input"
            disabled={disabled}
            value={value.fingerCount}
            onChange={(e) => set({ fingerCount: Number(e.target.value) })}
            style={{ width: 70, padding: "4px 8px", fontSize: 12 }}
          >
            {[1, 2, 3].map((n) => (
              <option key={n} value={n}>
                {n}
              </option>
            ))}
          </select>
          <span style={HINT}>Each is a separate prompt at the terminal</span>
        </div>
      )}

      {toggleRow(
        "card",
        value.card,
        (next) => set({ card: next }),
        <input
          className="input"
          disabled={disabled}
          placeholder="Card number"
          value={value.cardValue}
          onChange={(e) => set({ cardValue: e.target.value })}
          style={{ marginLeft: 26, width: "calc(100% - 26px)" }}
        />
      )}

      {toggleRow(
        "password",
        value.password,
        // A PIN is proposed on tick so the common case needs no typing, but it stays
        // editable for a member who wants something they will remember.
        (next) =>
          set({
            password: next,
            passwordValue: next && !value.passwordValue ? generatePin() : value.passwordValue,
          }),
        <div style={{ marginLeft: 26, display: "flex", gap: 8, alignItems: "center" }}>
          <input
            className="input"
            disabled={disabled}
            placeholder="4-6 digits"
            value={value.passwordValue}
            onChange={(e) =>
              set({ passwordValue: e.target.value.replace(/[^0-9]/g, "").slice(0, 6) })
            }
            style={{ width: 120 }}
          />
          <button
            type="button"
            className="button ghost"
            disabled={disabled}
            onClick={() => set({ passwordValue: generatePin() })}
            style={{ fontSize: 11, padding: "5px 10px" }}
          >
            Regenerate
          </button>
        </div>
      )}
    </div>
  );
}

/**
 * Drives enrolment once the member exists.
 *
 * Sends the chosen methods, then tracks the terminal steps live: the backend emits
 * `device:enroll_result` as each credential is captured, so staff can see the member
 * work through the prompts rather than guessing whether it took.
 */
export function AccessEnrollmentStep({
  subjectType,
  subjectId,
  memberName,
  selection,
  onDone,
}: {
  subjectType: "member" | "staff";
  subjectId: number;
  memberName: string;
  selection: AccessMethodSelection;
  onDone: () => void;
}) {
  const [plan, setPlan] = useState<EnrollmentPlan | null>(null);
  const [completed, setCompleted] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [offline, setOffline] = useState(false);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const requests = selectionToRequests(selection);
        const result = await deviceGrantAccessMethods(subjectType, subjectId, requests);
        if (cancelled) return;
        setPlan(result);

        // Commands queue regardless, but staff need to know nobody is waiting at a
        // live terminal — otherwise they stand there wondering why nothing happens.
        try {
          const cfg = await deviceConfigGet();
          if (!cancelled) setOffline(!cfg.connected);
        } catch {
          /* connection state is advisory only */
        }
      } catch (e: unknown) {
        if (cancelled) return;
        const msg =
          e && typeof e === "object" && "message" in e
            ? String((e as { message?: unknown }).message)
            : typeof e === "string"
            ? e
            : "Could not start enrollment";
        setError(msg);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [subjectType, subjectId, selection]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    (async () => {
      try {
        unlisten = await listen<{
          method: string;
          finger_index: number;
          subject_type: string | null;
          subject_id: number | null;
        }>("device:enroll_result", (ev) => {
          const d = ev.payload;
          if (d.subject_id !== subjectId || d.subject_type !== subjectType) return;
          const step = d.method === "finger" ? `finger:${d.finger_index}` : d.method;
          setCompleted((prev) => (prev.includes(step) ? prev : [...prev, step]));
        });
      } catch (e) {
        console.error("Failed to listen for enrollment results", e);
      }
    })();
    return () => {
      if (unlisten) unlisten();
    };
  }, [subjectType, subjectId]);

  const stepLabel = (step: string) => {
    const [method, idx] = step.split(":");
    return accessMethodLabel(method, Number(idx ?? 0));
  };

  const allDone =
    plan != null && plan.terminal_steps.every((s) => completed.includes(s));

  return (
    <div style={{ ...CARD_STYLE, gap: 14 }}>
      <div style={{ fontSize: 14, fontWeight: 600, color: "var(--c-ffffff)" }}>
        {allDone ? "Enrollment complete" : "Register at the terminal"}
      </div>

      {error && (
        <div
          style={{
            background: "rgba(239, 68, 68, 0.12)",
            border: "1px solid var(--c-ef4444)",
            borderRadius: 6,
            padding: "8px 12px",
            color: "var(--c-fca5a5)",
            fontSize: 12,
          }}
        >
          {error}
        </div>
      )}

      {plan && (
        <>
          <div style={HINT}>
            {memberName} is user <strong style={{ color: "var(--c-f1f5f9)" }}>{plan.device_pin}</strong> on
            the terminal.
          </div>

          {(!plan.terminal_enabled || offline) && plan.terminal_steps.length > 0 && (
            <div
              style={{
                background: "rgba(var(--rgb-amber), 0.12)",
                border: "1px solid rgba(var(--rgb-amber), 0.4)",
                borderRadius: 6,
                padding: "8px 12px",
                color: "var(--c-fbbf24)",
                fontSize: 12,
              }}
            >
              {plan.terminal_enabled
                ? "The terminal is not connected. Enrollment is saved and will begin as soon as it reconnects."
                : "The door terminal is not enabled yet. Enrollment is saved and will run automatically once it is switched on in Settings."}
            </div>
          )}

          {plan.pushed.length > 0 && (
            <div style={{ fontSize: 12, color: "var(--c-4ade80)" }}>
              ✓ {plan.pushed.map((m) => accessMethodLabel(m)).join(" and ")} set — no terminal
              visit needed.
            </div>
          )}

          {plan.terminal_steps.length > 0 && (
            <div style={{ display: "grid", gap: 8 }}>
              <div style={HINT}>Ask them to present each of these at the terminal, in order:</div>
              {plan.terminal_steps.map((step) => {
                const done = completed.includes(step);
                return (
                  <div
                    key={step}
                    style={{
                      display: "flex",
                      alignItems: "center",
                      gap: 10,
                      padding: "8px 12px",
                      borderRadius: 6,
                      background: done ? "rgba(var(--rgb-green), 0.1)" : "var(--c-141417)",
                      border: `1px solid ${done ? "rgba(var(--rgb-green), 0.35)" : "var(--c-27272e)"}`,
                    }}
                  >
                    <span style={{ fontSize: 14, color: done ? "var(--c-4ade80)" : "var(--c-64748b)" }}>
                      {done ? "✓" : "○"}
                    </span>
                    <span style={{ fontSize: 13, color: done ? "var(--c-4ade80)" : "var(--c-e2e8f0)" }}>
                      {stepLabel(step)}
                    </span>
                    <span style={{ ...HINT, marginLeft: "auto" }}>
                      {done ? "captured" : "waiting"}
                    </span>
                  </div>
                );
              })}
            </div>
          )}
        </>
      )}

      <div style={{ display: "flex", justifyContent: "flex-end", gap: 10 }}>
        <button type="button" className="button" onClick={onDone} style={{ fontSize: 13 }}>
          {allDone ? "Done" : "Finish later"}
        </button>
      </div>
    </div>
  );
}

import { useCallback, useEffect, useState } from "react";
import { useAuth } from "../AuthContext";
import {
  dsf881Audit,
  dsf881PendingRemovals,
  dsf881RemoveStray,
  dsf881RemoveUnlinked,
  dsf881ResyncSubject,
  dsf881TerminalsList,
  type Dsf881AuditResult,
  type Dsf881AuditRow,
  type Dsf881PendingRemoval,
  type Dsf881Terminal,
} from "../api/tauri";

const CARD: React.CSSProperties = {
  background: "var(--c-141417)",
  borderRadius: 10,
  padding: "16px 20px",
  border: "1px solid var(--c-27272e)",
};
const LABEL: React.CSSProperties = { fontSize: 12, color: "var(--c-94a3b8)" };

const KIND_TITLES: Record<Dsf881AuditRow["kind"], { title: string; hint: string }> = {
  missing: {
    title: "Missing from this terminal",
    hint: "The app has these people on its list for this terminal, but the terminal does not hold them, so they cannot get in here.",
  },
  different: {
    title: "Different on this terminal",
    hint: "The terminal holds these people, but not as the app says it should.",
  },
  not_in_app: {
    title: "On the terminal, not in the app",
    hint: "User IDs the app created that no longer belong to anyone. Usually someone deleted while the terminal was off.",
  },
  other: {
    title: "Added outside the app",
    hint: "Users the app never created: added on the terminal's own screen, an installer's test, an older system. A face held here blocks anyone else registering the same face. Remove only those you recognise as leftovers.",
  },
};

function errText(e: unknown, fallback: string): string {
  if (e && typeof e === "object" && "message" in e) {
    const m = (e as { message?: unknown }).message;
    if (typeof m === "string" && m) return m;
  }
  return typeof e === "string" ? e : fallback;
}

/**
 * Checks each DS-F881 terminal's users against the app, one terminal at a time.
 * Reading never changes a terminal; every fix is a separate button.
 */
export default function Dsf881AuditPage({ onBack }: { onBack: () => void }) {
  const [terminals, setTerminals] = useState<Dsf881Terminal[]>([]);
  const [terminalId, setTerminalId] = useState<number | null>(null);
  const [result, setResult] = useState<Dsf881AuditResult | null>(null);
  const [checking, setChecking] = useState(false);
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [pending, setPending] = useState<Dsf881PendingRemoval[]>([]);
  // Removing a user the app did not create takes a second, deliberate click.
  const [confirmPin, setConfirmPin] = useState<string | null>(null);
  const [otherFilter, setOtherFilter] = useState("");
  const { can } = useAuth();
  const canRemove = can("devices.configure");

  const loadPending = useCallback(async () => {
    try {
      setPending(await dsf881PendingRemovals());
    } catch {
      setPending([]);
    }
  }, []);

  useEffect(() => {
    loadPending();
  }, [loadPending]);

  useEffect(() => {
    (async () => {
      try {
        const list = await dsf881TerminalsList();
        setTerminals(list);
        setTerminalId(list[0]?.id ?? null);
      } catch (e: unknown) {
        setError(errText(e, "Could not load terminals"));
      }
    })();
  }, []);

  const check = useCallback(async (id: number) => {
    setChecking(true);
    setError(null);
    setNotice(null);
    try {
      setResult(await dsf881Audit(id));
    } catch (e: unknown) {
      setResult(null);
      setError(errText(e, "Could not read the terminal"));
    } finally {
      setChecking(false);
      loadPending();
    }
  }, [loadPending]);

  useEffect(() => {
    if (terminalId !== null) check(terminalId);
  }, [terminalId, check]);

  const resend = async (row: Dsf881AuditRow) => {
    if (!row.subject_type || row.subject_id === null) return;
    setBusyKey(row.device_pin);
    try {
      await dsf881ResyncSubject(row.subject_type, row.subject_id);
      setNotice(`Sending ${row.name} again. Check again in a few seconds.`);
    } catch (e: unknown) {
      setError(errText(e, "Could not resend"));
    } finally {
      setBusyKey(null);
    }
  };

  const resendAll = async () => {
    if (!result) return;
    const rows = result.rows.filter((r) => r.kind === "missing" || r.kind === "different");
    setBusyKey("all");
    try {
      for (const row of rows) {
        if (row.subject_type && row.subject_id !== null) {
          await dsf881ResyncSubject(row.subject_type, row.subject_id);
        }
      }
      setNotice(`Sending ${rows.length} people again. Check again once the terminal has caught up.`);
    } catch (e: unknown) {
      setError(errText(e, "Could not resend"));
    } finally {
      setBusyKey(null);
    }
  };

  const removeUnlinked = async (row: Dsf881AuditRow) => {
    if (terminalId === null) return;
    setBusyKey(row.device_pin);
    try {
      await dsf881RemoveUnlinked(terminalId, row.device_pin);
      setResult((r) => (r ? { ...r, rows: r.rows.filter((x) => x.device_pin !== row.device_pin) } : r));
      setNotice(`Removed terminal user ${row.device_pin}.`);
    } catch (e: unknown) {
      setError(errText(e, "Could not remove"));
    } finally {
      setBusyKey(null);
    }
  };

  const removeOther = async (row: Dsf881AuditRow) => {
    if (terminalId === null) return;
    setBusyKey(row.device_pin);
    try {
      await dsf881RemoveStray(terminalId, row.device_pin, row.name);
      setResult((r) =>
        r
          ? { ...r, other_users: r.other_users - 1, rows: r.rows.filter((x) => x.device_pin !== row.device_pin) }
          : r
      );
      setNotice(`Removed terminal user ${row.device_pin}${row.name ? ` (${row.name})` : ""}.`);
    } catch (e: unknown) {
      setError(errText(e, "Could not remove"));
    } finally {
      setBusyKey(null);
      setConfirmPin(null);
    }
  };

  // Users the app did not create are listed, but are not problems to fix.
  const issues = result?.rows.filter((r) => r.kind !== "other").length ?? 0;
  const fixable = result?.rows.filter((r) => r.kind !== "not_in_app" && r.kind !== "other").length ?? 0;
  const term = otherFilter.trim().toLowerCase();
  const others = (result?.rows ?? []).filter(
    (r) => r.kind === "other" && (!term || r.name.toLowerCase().includes(term) || r.device_pin.includes(term))
  );

  return (
    <div style={{ display: "grid", gap: 16, padding: 24, width: "100%", boxSizing: "border-box" }}>
      <div style={{ display: "flex", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
        <button type="button" className="button ghost" onClick={onBack}>
          ← Back
        </button>
        <div style={{ display: "grid", gap: 2 }}>
          <h2 style={{ margin: 0, fontSize: 18, fontWeight: 700, color: "var(--c-ffffff)" }}>Terminal audit</h2>
          <span style={LABEL}>Compares what each terminal holds with what the app expects. Reading changes nothing.</span>
        </div>
        <div style={{ marginLeft: "auto", display: "flex", gap: 8, alignItems: "center" }}>
          <select
            className="input"
            value={terminalId ?? ""}
            disabled={checking}
            onChange={(e) => setTerminalId(Number(e.target.value))}
            style={{ width: "auto", minWidth: 180, fontSize: 13 }}
          >
            {terminals.map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
          </select>
          <button
            type="button"
            className="button"
            disabled={checking || terminalId === null}
            onClick={() => terminalId !== null && check(terminalId)}
            style={{ fontSize: 13 }}
          >
            {checking ? "Reading terminal..." : "Check again"}
          </button>
        </div>
      </div>

      {terminals.length === 0 && !error && (
        <div style={{ ...CARD, ...LABEL }}>No terminals yet. Add them in Settings → Access Device.</div>
      )}
      {error && (
        <div style={{ ...CARD, borderColor: "rgba(239,68,68,0.4)", color: "var(--c-fca5a5)", fontSize: 13 }}>{error}</div>
      )}
      {notice && !error && (
        <div style={{ ...CARD, borderColor: "rgba(var(--rgb-green), 0.35)", color: "var(--c-86efac)", fontSize: 13 }}>
          {notice}
        </div>
      )}

      {result && (
        <>
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(150px, 1fr))", gap: 12 }}>
            {[
              { label: "Expected here", value: result.expected },
              { label: "Matching", value: result.matching, color: "var(--c-4ade80)" },
              { label: "Need attention", value: issues, color: issues ? "var(--c-fbbf24)" : undefined },
              { label: "Added outside the app", value: result.other_users, hint: "Not created by the app; listed below" },
            ].map((s) => (
              <div key={s.label} style={CARD} title={s.hint}>
                <div style={LABEL}>{s.label}</div>
                <div style={{ fontSize: 22, fontWeight: 700, color: s.color ?? "var(--c-ffffff)", marginTop: 4 }}>
                  {s.value}
                </div>
              </div>
            ))}
          </div>

          {issues === 0 ? (
            <div style={{ ...CARD, color: "var(--c-86efac)", fontSize: 13 }}>
              {result.terminal_name} holds everyone the app expects, as it expects. Checked{" "}
              {new Date(result.checked_at).toLocaleTimeString()}.
            </div>
          ) : (
            <>
              {fixable > 0 && (
                <div style={{ display: "flex", justifyContent: "flex-end" }}>
                  <button
                    className="button"
                    disabled={busyKey !== null}
                    onClick={resendAll}
                    style={{ fontSize: 13 }}
                  >
                    {busyKey === "all" ? "Sending..." : `Send all ${fixable} again`}
                  </button>
                </div>
              )}
              {(["missing", "different", "not_in_app"] as const).map((kind) => {
                const rows = result.rows.filter((r) => r.kind === kind);
                if (rows.length === 0) return null;
                return (
                  <div key={kind} style={{ ...CARD, display: "grid", gap: 10 }}>
                    <div>
                      <div style={{ fontWeight: 600, fontSize: 14, color: "var(--c-ffffff)" }}>
                        {KIND_TITLES[kind].title} ({rows.length})
                      </div>
                      <div style={{ ...LABEL, marginTop: 2 }}>{KIND_TITLES[kind].hint}</div>
                    </div>
                    {rows.map((row) => (
                      <div
                        key={row.device_pin}
                        style={{
                          display: "flex",
                          alignItems: "center",
                          gap: 12,
                          padding: "8px 12px",
                          background: "var(--c-0c0c0e)",
                          border: "1px solid var(--c-27272e)",
                          borderRadius: 6,
                        }}
                      >
                        <div style={{ display: "grid", gap: 2, minWidth: 0 }}>
                          <span style={{ fontSize: 13, fontWeight: 600, color: "var(--c-e2e8f0)" }}>
                            {row.name || "(no name)"}
                            <span style={{ ...LABEL, fontWeight: 400, marginLeft: 8 }}>
                              {row.subject_type === "day_pass" ? "day pass" : row.subject_type ?? "user"} · ID {row.device_pin}
                            </span>
                          </span>
                          <span style={{ fontSize: 12, color: "var(--c-fbbf24)" }}>{row.details.join(" · ")}</span>
                        </div>
                        <span style={{ marginLeft: "auto" }}>
                          {kind === "not_in_app" ? (
                            <button
                              className="button ghost"
                              disabled={busyKey !== null}
                              onClick={() => removeUnlinked(row)}
                              style={{ fontSize: 12, padding: "5px 12px", color: "var(--c-f87171)" }}
                            >
                              {busyKey === row.device_pin ? "Removing..." : "Remove from terminal"}
                            </button>
                          ) : (
                            <button
                              className="button ghost"
                              disabled={busyKey !== null}
                              onClick={() => resend(row)}
                              style={{ fontSize: 12, padding: "5px 12px" }}
                            >
                              {busyKey === row.device_pin ? "Sending..." : "Send again"}
                            </button>
                          )}
                        </span>
                      </div>
                    ))}
                  </div>
                );
              })}
            </>
          )}

          {result.other_users > 0 && (
            <div style={{ ...CARD, display: "grid", gap: 10 }}>
              <div style={{ display: "flex", alignItems: "flex-start", gap: 12, flexWrap: "wrap" }}>
                <div style={{ flex: 1, minWidth: 240 }}>
                  <div style={{ fontWeight: 600, fontSize: 14, color: "var(--c-ffffff)" }}>
                    {KIND_TITLES.other.title} ({result.other_users})
                  </div>
                  <div style={{ ...LABEL, marginTop: 2 }}>{KIND_TITLES.other.hint}</div>
                </div>
                <input
                  className="input"
                  value={otherFilter}
                  onChange={(e) => setOtherFilter(e.target.value)}
                  placeholder="Filter by name or ID"
                  style={{ width: 200, fontSize: 13 }}
                />
              </div>
              {others.length === 0 && <div style={LABEL}>No match.</div>}
              {others.map((row) => (
                <div
                  key={row.device_pin}
                  style={{
                    display: "flex",
                    alignItems: "center",
                    gap: 12,
                    padding: "8px 12px",
                    background: "var(--c-0c0c0e)",
                    border: "1px solid var(--c-27272e)",
                    borderRadius: 6,
                  }}
                >
                  <div style={{ display: "grid", gap: 2, minWidth: 0 }}>
                    <span style={{ fontSize: 13, fontWeight: 600, color: "var(--c-e2e8f0)" }}>
                      {row.name || "(no name)"}
                      <span style={{ ...LABEL, fontWeight: 400, marginLeft: 8 }}>ID {row.device_pin}</span>
                    </span>
                    <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>{row.details.join(" · ")}</span>
                  </div>
                  <span style={{ marginLeft: "auto", display: "flex", gap: 6 }}>
                    {!canRemove ? null : confirmPin === row.device_pin ? (
                      <>
                        <button
                          className="button ghost"
                          disabled={busyKey !== null}
                          onClick={() => removeOther(row)}
                          style={{ fontSize: 12, padding: "5px 12px", color: "var(--c-f87171)" }}
                        >
                          {busyKey === row.device_pin ? "Removing..." : "Yes, delete from terminal"}
                        </button>
                        <button
                          className="button ghost"
                          disabled={busyKey !== null}
                          onClick={() => setConfirmPin(null)}
                          style={{ fontSize: 12, padding: "5px 12px" }}
                        >
                          Keep
                        </button>
                      </>
                    ) : (
                      <button
                        className="button ghost"
                        disabled={busyKey !== null}
                        onClick={() => setConfirmPin(row.device_pin)}
                        title="Deletes this user from this terminal only. It cannot be undone."
                        style={{ fontSize: 12, padding: "5px 12px" }}
                      >
                        Remove
                      </button>
                    )}
                  </span>
                </div>
              ))}
            </div>
          )}
        </>
      )}

      {pending.length > 0 && (
        <div style={{ ...CARD, display: "grid", gap: 10 }}>
          <div>
            <div style={{ fontWeight: 600, fontSize: 14, color: "var(--c-ffffff)" }}>
              Waiting to be removed ({pending.length})
            </div>
            <div style={{ ...LABEL, marginTop: 2 }}>
              People deleted from the app who are still on a terminal: it was offline, or the removal failed. Until it
              goes through they may still be able to get in at that terminal. Queued removals are sent when the
              terminal is reachable.
            </div>
          </div>
          {pending.map((p) => (
            <div
              key={`${p.terminal_id}-${p.device_pin}-${p.queued_at}`}
              style={{
                display: "flex",
                alignItems: "center",
                gap: 12,
                padding: "8px 12px",
                background: "var(--c-0c0c0e)",
                border: "1px solid var(--c-27272e)",
                borderRadius: 6,
                fontSize: 13,
              }}
            >
              <div style={{ display: "grid", gap: 2, minWidth: 0 }}>
                <span style={{ fontWeight: 600, color: "var(--c-e2e8f0)" }}>
                  {p.name ?? `${p.subject_type === "day_pass" ? "Expired day pass" : `Deleted ${p.subject_type ?? "person"}`}${p.subject_id != null ? ` #${p.subject_id}` : ""}`}
                  <span style={{ ...LABEL, fontWeight: 400, marginLeft: 8 }}>
                    ID {p.device_pin} · {p.terminal_name}
                  </span>
                </span>
                <span style={{ fontSize: 12, color: p.state === "failed" ? "var(--c-f87171)" : "var(--c-fbbf24)" }}>
                  {p.state === "failed"
                    ? `Removal failed${p.last_error ? `: ${p.last_error}` : ""}`
                    : p.state === "sent"
                      ? "Sent, waiting for the terminal to confirm"
                      : "Waiting for the terminal to come online"}
                  {p.attempts > 0 ? ` · ${p.attempts} attempt${p.attempts === 1 ? "" : "s"}` : ""}
                </span>
              </div>
              <span style={{ ...LABEL, marginLeft: "auto" }}>since {new Date(p.queued_at.replace(" ", "T") + (p.queued_at.includes("Z") || p.queued_at.includes("+") ? "" : "Z")).toLocaleString()}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

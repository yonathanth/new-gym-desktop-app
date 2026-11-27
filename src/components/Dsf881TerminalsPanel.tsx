import { useCallback, useEffect, useState } from "react";
import {
  dsf881LoadTerminal,
  dsf881SetEnrollDefault,
  dsf881Unlock,
  dsf881TerminalRemove,
  dsf881TerminalSave,
  dsf881TerminalsList,
  dsf881TerminalTest,
  type Dsf881Terminal,
  type Dsf881TestResult,
} from "../api/tauri";

const CARD_STYLE: React.CSSProperties = {
  background: "var(--c-141417)",
  borderRadius: 10,
  padding: "20px 24px",
  border: "1px solid var(--c-27272e)",
  display: "grid",
  gap: 16,
  boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
};

const HINT_STYLE: React.CSSProperties = {
  fontSize: 12,
  color: "var(--c-94a3b8)",
  lineHeight: 1.5,
};

/** Secondary actions, kept quiet so the row reads as status first. */
const LINK_STYLE: React.CSSProperties = {
  background: "none",
  border: "none",
  padding: 0,
  fontSize: 12,
  color: "var(--c-94a3b8)",
  cursor: "pointer",
  textDecoration: "underline",
  textUnderlineOffset: 2,
};

const ROW_STYLE: React.CSSProperties = {
  background: "var(--c-0c0c0e)",
  border: "1px solid var(--c-27272e)",
  borderRadius: 8,
  padding: "12px 14px",
  display: "grid",
  gap: 8,
};

interface Draft {
  id?: number;
  name: string;
  ipAddress: string;
  port: string;
  password: string;
  hasPassword: boolean;
}

const EMPTY_DRAFT: Draft = { name: "", ipAddress: "", port: "80", password: "", hasPassword: false };

function getErrorMessage(e: unknown, fallback: string): string {
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && "message" in e) {
    const m = (e as { message?: unknown }).message;
    if (typeof m === "string" && m) return m;
  }
  return fallback;
}

function formatTimestamp(value: string | null): string | null {
  if (!value) return null;
  const parsed = new Date(value);
  return Number.isNaN(parsed.getTime()) ? value : parsed.toLocaleString();
}

/**
 * The gym's DS-F881 terminals. Every terminal listed here receives every registered
 * member, so a face enrolled at one works at all of them.
 */
export default function Dsf881TerminalsPanel({
  onShowToast,
  onChanged,
  enabled,
}: {
  /** The saved Enabled switch. While off, nothing is sent and no scans are collected. */
  enabled: boolean;
  onShowToast: (msg: string) => void;
  /** The first terminal is also the main device row, so the parent re-reads it. */
  onChanged: () => void;
}) {
  const [terminals, setTerminals] = useState<Dsf881Terminal[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState<number | null>(null);
  const [results, setResults] = useState<Record<number, Dsf881TestResult>>({});
  const [confirmRemove, setConfirmRemove] = useState<number | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setTerminals(await dsf881TerminalsList());
    } catch (e: unknown) {
      setError(getErrorMessage(e, "Failed to load terminals"));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
    // Reachability and queue counts change as the background worker runs.
    const timer = window.setInterval(load, 5000);
    return () => window.clearInterval(timer);
  }, [load]);

  const runAction = async (key: string, action: () => Promise<string>) => {
    setBusy(key);
    setError(null);
    try {
      onShowToast(await action());
      await load();
    } catch (e: unknown) {
      setError(getErrorMessage(e, "That did not work"));
    } finally {
      setBusy(null);
    }
  };

  const openDoor = (t: Dsf881Terminal) =>
    runAction(`door:${t.id}`, async () => `Opened ${await dsf881Unlock(t.id)}`);

  const makeDefault = (t: Dsf881Terminal) =>
    runAction(`default:${t.id}`, async () => {
      await dsf881SetEnrollDefault(t.id);
      return `${t.name} is now the enrolment default`;
    });

  const loadAll = (t: Dsf881Terminal) =>
    runAction(`load:${t.id}`, async () => {
      const n = await dsf881LoadTerminal(t.id);
      return n === 0 ? "Nobody is registered yet" : `Sending ${n} people to ${t.name}`;
    });

  const runTest = async (id: number) => {
    setTesting(id);
    setError(null);
    try {
      const result = await dsf881TerminalTest(id);
      setResults((r) => ({ ...r, [id]: result }));
      await load();
    } catch (e: unknown) {
      setError(getErrorMessage(e, "Connection test failed"));
    } finally {
      setTesting(null);
    }
  };

  const handleSave = async () => {
    if (!draft) return;
    setSaving(true);
    setError(null);
    try {
      const saved = await dsf881TerminalSave({
        id: draft.id,
        name: draft.name.trim(),
        ipAddress: draft.ipAddress.trim(),
        port: Number(draft.port) || 80,
        password: draft.password || undefined,
      });
      setDraft(null);
      onShowToast(`Saved ${saved.name}`);
      onChanged();
      await load();
      // Saving is when mistakes are made, so check the link straight away.
      await runTest(saved.id);
    } catch (e: unknown) {
      setError(getErrorMessage(e, "Failed to save terminal"));
    } finally {
      setSaving(false);
    }
  };

  const handleRemove = async (id: number) => {
    setError(null);
    try {
      await dsf881TerminalRemove(id);
      setConfirmRemove(null);
      onShowToast("Terminal removed");
      await load();
    } catch (e: unknown) {
      setError(getErrorMessage(e, "Failed to remove terminal"));
      setConfirmRemove(null);
    }
  };

  if (loading) {
    return <div style={{ color: "var(--c-94a3b8)", fontSize: 13 }}>Loading terminals...</div>;
  }

  return (
    <div style={CARD_STYLE}>
      <div style={{ display: "flex", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
        <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>Terminals</h4>
        <span style={{ ...HINT_STYLE, marginLeft: "auto" }}>
          {terminals.length} terminal{terminals.length === 1 ? "" : "s"}
        </span>
        {!draft && (
          <button
            className="button ghost"
            onClick={() => setDraft({ ...EMPTY_DRAFT, name: `Terminal ${terminals.length + 1}` })}
            style={{ fontSize: 12, padding: "6px 14px" }}
          >
            + Add terminal
          </button>
        )}
      </div>

      {!enabled && (
        <div
          style={{
            background: "rgba(var(--rgb-amber), 0.10)",
            border: "1px solid rgba(var(--rgb-amber), 0.35)",
            borderRadius: 8,
            padding: "10px 14px",
            color: "var(--c-fbbf24)",
            fontSize: 13,
            lineHeight: 1.5,
          }}
        >
          The terminals are switched off. Turn on <strong>Enabled</strong> at the top and save. Until then
          the app does not send anyone to the terminals or collect scans, and shows them as offline.
          Test and Open door still work.
        </div>
      )}

      <div style={HINT_STYLE}>
        This computer connects to each terminal over the network. Everyone registered here is written
        to every terminal, so a face enrolled at one works at all of them. Each terminal needs a fixed IP
        address and the admin password set at <code>http://&lt;terminal-ip&gt;</code>.
      </div>

      {error && (
        <div
          style={{
            background: "rgba(239, 68, 68, 0.12)",
            border: "1px solid var(--c-ef4444)",
            borderRadius: 8,
            padding: "10px 14px",
            color: "var(--c-fca5a5)",
            fontSize: 13,
          }}
        >
          {error}
        </div>
      )}

      {terminals.map((t) => {
        if (draft?.id === t.id) return null;
        const result = results[t.id];
        const lastSeen = formatTimestamp(t.last_seen_at);
        const failing = result ? !result.ok : !t.connected && !!t.last_error;
        const statusColor = failing ? "var(--c-ef4444)" : t.connected ? "var(--c-22c55e)" : "var(--c-6b7280)";
        const statusText = result
          ? result.message
          : t.connected
          ? "Connected"
          : t.last_error
          ? `Not reachable: ${t.last_error}`
          : lastSeen
          ? `Last contact ${lastSeen}`
          : "Not tested yet";

        return (
          <div key={t.id} style={ROW_STYLE}>
            <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
              <span style={{ width: 9, height: 9, borderRadius: "50%", background: statusColor, flexShrink: 0 }} />
              <strong style={{ color: "var(--c-ffffff)", fontSize: 14 }}>{t.name}</strong>
              {t.is_enroll_default && (
                <span
                  title="Offered first when registering a face or fingerprint"
                  style={{
                    fontSize: 10.5,
                    padding: "2px 8px",
                    borderRadius: 999,
                    border: "1px solid rgba(var(--rgb-green), 0.4)",
                    color: "var(--c-4ade80)",
                  }}
                >
                  Enrolment default
                </span>
              )}
              <code style={{ color: "var(--c-cbd5e1)", fontSize: 12 }}>
                {t.ip_address || "no address"}
                {t.port !== 80 ? `:${t.port}` : ""}
              </code>
              <div style={{ marginLeft: "auto", display: "flex", gap: 8 }}>
                <button
                  className="button ghost"
                  disabled={testing !== null}
                  onClick={() => runTest(t.id)}
                  style={{ fontSize: 12, padding: "5px 12px" }}
                >
                  {testing === t.id ? "Testing..." : "Test"}
                </button>
                <button
                  className="button ghost"
                  disabled={busy !== null}
                  onClick={() => openDoor(t)}
                  style={{ fontSize: 12, padding: "5px 12px" }}
                >
                  {busy === `door:${t.id}` ? "Opening..." : "Open door"}
                </button>
                <button
                  className="button ghost"
                  disabled={draft !== null}
                  onClick={() =>
                    setDraft({
                      id: t.id,
                      name: t.name,
                      ipAddress: t.ip_address,
                      port: String(t.port),
                      password: "",
                      hasPassword: t.has_password,
                    })
                  }
                  style={{ fontSize: 12, padding: "5px 12px" }}
                >
                  Edit
                </button>
              </div>
            </div>

            <div style={{ ...HINT_STYLE, color: failing ? "var(--c-fca5a5)" : HINT_STYLE.color }}>{statusText}</div>

            <div style={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: "4px 16px", fontSize: 12 }}>
              {t.serial_number && <span style={HINT_STYLE}>SN {t.serial_number}</span>}
              {!t.has_password && <span style={{ ...HINT_STYLE, color: "var(--c-fbbf24)" }}>No password saved</span>}
              {t.pending > 0 && (
                <span style={{ ...HINT_STYLE, color: "var(--c-fbbf24)" }}>
                  {t.pending} change{t.pending === 1 ? "" : "s"} waiting
                </span>
              )}
              {t.blocked > 0 && (
                <span style={{ ...HINT_STYLE, color: "var(--c-fca5a5)" }}>
                  {t.blocked} refused (see Terminal audit)
                </span>
              )}
              <span style={{ marginLeft: "auto", display: "flex", gap: 14 }}>
                {!t.is_enroll_default && (
                  <button style={LINK_STYLE} disabled={busy !== null} onClick={() => makeDefault(t)}>
                    Make enrolment default
                  </button>
                )}
                <button
                  style={LINK_STYLE}
                  disabled={busy !== null}
                  onClick={() => loadAll(t)}
                  title="Write everyone registered in the app to this terminal. For a new, replaced or reset terminal."
                >
                  {busy === `load:${t.id}` ? "Queuing..." : "Send everyone"}
                </button>
                {!t.is_primary &&
                  (confirmRemove === t.id ? (
                    <>
                      <button style={{ ...LINK_STYLE, color: "var(--c-f87171)" }} onClick={() => handleRemove(t.id)}>
                        Confirm remove
                      </button>
                      <button style={LINK_STYLE} onClick={() => setConfirmRemove(null)}>
                        Cancel
                      </button>
                    </>
                  ) : (
                    <button style={{ ...LINK_STYLE, color: "var(--c-f87171)" }} onClick={() => setConfirmRemove(t.id)}>
                      Remove
                    </button>
                  ))}
              </span>
            </div>
          </div>
        );
      })}

      {draft && (
        <div style={{ ...ROW_STYLE, borderColor: "var(--c-3f3f46, #3f3f46)" }}>
          <strong style={{ color: "var(--c-ffffff)", fontSize: 14 }}>
            {draft.id ? "Edit terminal" : "New terminal"}
          </strong>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
            <div>
              <label className="label" style={{ margin: "0 0 6px" }}>
                Name
              </label>
              <input
                className="input"
                type="text"
                placeholder="Main Entrance"
                value={draft.name}
                onChange={(e) => setDraft({ ...draft, name: e.target.value })}
              />
            </div>
            <div style={{ display: "grid", gridTemplateColumns: "2fr 1fr", gap: 8 }}>
              <div>
                <label className="label" style={{ margin: "0 0 6px" }}>
                  IP address
                </label>
                <input
                  className="input"
                  type="text"
                  placeholder="192.168.1.152"
                  value={draft.ipAddress}
                  onChange={(e) => setDraft({ ...draft, ipAddress: e.target.value })}
                />
              </div>
              <div>
                <label className="label" style={{ margin: "0 0 6px" }}>
                  Port
                </label>
                <input
                  className="input"
                  type="number"
                  placeholder="80"
                  value={draft.port}
                  onChange={(e) => setDraft({ ...draft, port: e.target.value })}
                />
              </div>
            </div>
          </div>
          <div>
            <label className="label" style={{ margin: "0 0 6px" }}>
              Admin password
            </label>
            <input
              className="input"
              type="password"
              autoComplete="new-password"
              placeholder={draft.hasPassword ? "Leave blank to keep the saved password" : "The password set on the terminal"}
              value={draft.password}
              onChange={(e) => setDraft({ ...draft, password: e.target.value })}
            />
            <div style={{ ...HINT_STYLE, marginTop: 6 }}>
              If you change the password on the terminal, update it here too. Several wrong passwords
              make the terminal lock logins for a while.
            </div>
          </div>
          <div style={{ display: "flex", gap: 10 }}>
            <button
              className="button"
              disabled={saving}
              onClick={handleSave}
              style={{ padding: "8px 16px", fontSize: 13 }}
            >
              {saving ? "Saving..." : "Save & test"}
            </button>
            <button
              className="button ghost"
              disabled={saving}
              onClick={() => setDraft(null)}
              style={{ padding: "8px 16px", fontSize: 13 }}
            >
              Cancel
            </button>
          </div>
        </div>
      )}
    </div>
  );
}

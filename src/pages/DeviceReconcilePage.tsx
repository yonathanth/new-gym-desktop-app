import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  deviceReconcileLists,
  deviceReadRoster,
  deviceRelinkAll,
  settingsGet,
  type RelinkResult,
  type DeviceAuditDifference,
  type DeviceAuditIssueKind,
  type DeviceReconcileLists,
  type DeviceSubjectType,
  type DeviceUnmatchedSubject,
} from "../api/tauri";
import RelinkResultPanel from "../components/RelinkResultPanel";
import Dsf881AuditPage from "./Dsf881AuditPage";
import { useActiveAccessDevice } from "../utils/accessDevice";

const CARD: React.CSSProperties = {
  background: "var(--c-141417)",
  border: "1px solid var(--c-27272e)",
  borderRadius: 10,
  padding: 16,
};

const LABEL: React.CSSProperties = { fontSize: 11, color: "var(--c-94a3b8)" };
const ROW: React.CSSProperties = {
  padding: "10px 12px",
  borderRadius: 8,
  background: "var(--c-0c0c0e)",
  border: "1px solid var(--c-27272e)",
  display: "grid",
  gap: 2,
};
const SMALL_BUTTON: React.CSSProperties = { fontSize: 11, padding: "4px 10px" };

/** The terminal sends its list in pages; this much quiet means the last page is in. */
const PAGES_SETTLED_MS = 2500;

/** How long to wait for the first page before saying the terminal has not answered. */
const ANSWER_TIMEOUT_MS = 30_000;

type Tab = "differences" | "app_only" | "device_only";
type IssueFilter = "all" | "name" | "dates" | "disabled" | "biometrics";

/** How each kind of difference is named, coloured, and what it means. */
const ISSUE_META: Record<
  DeviceAuditIssueKind,
  { label: string; color: string; filter: IssueFilter; hint: string }
> = {
  access: {
    label: "Access",
    color: "var(--c-f87171)",
    filter: "dates",
    hint: "The door and the app disagree on whether this person may enter today.",
  },
  expiry: {
    label: "Expiry",
    color: "var(--c-fbbf24)",
    filter: "dates",
    hint: "Both allow entry now, but the door will stop at a different date.",
  },
  name: {
    label: "Name",
    color: "var(--c-93c5fd)",
    filter: "name",
    hint: "The name on the terminal is not the one in the app, usually because it was edited at the device.",
  },
  disabled: {
    label: "Disabled",
    color: "var(--c-f87171)",
    filter: "disabled",
    hint: "Switched off at the terminal itself. The door refuses this person whatever the app says.",
  },
  bio_missing: {
    label: "Biometric missing",
    color: "var(--c-fbbf24)",
    filter: "biometrics",
    hint: "The app shows it registered, but the terminal no longer holds it, so it will not open the door.",
  },
  bio_extra: {
    label: "Biometric not in app",
    color: "var(--c-94a3b8)",
    filter: "biometrics",
    hint: "Registered at the terminal directly. It works at the door; the app has no record of it."
  },
};

const FILTER_LABELS: Record<IssueFilter, string> = {
  all: "All",
  dates: "Access & expiry",
  name: "Name",
  disabled: "Disabled",
  biometrics: "Biometrics",
};

/** `20261020` as the device stores it, or a marker for its unlimited ends. */
function deviceDate(raw: string | null, unlimited: string): string {
  if (!raw) return "—";
  if (raw === "0") return unlimited;
  const m = /^(\d{4})(\d{2})(\d{2})$/.exec(raw.trim());
  return m ? `${m[3]}/${m[2]}/${m[1]}` : raw;
}

/** SQLite `CURRENT_TIMESTAMP` (UTC, no zone) as "5m ago". */
function ageOf(sqliteUtc: string | null | undefined): string | null {
  if (!sqliteUtc) return null;
  const then = new Date(sqliteUtc.replace(" ", "T") + "Z").getTime();
  if (Number.isNaN(then)) return null;
  const secs = Math.max(0, Math.round((Date.now() - then) / 1000));
  if (secs < 60) return "just now";
  if (secs < 3600) return `${Math.round(secs / 60)}m ago`;
  if (secs < 86400) return `${Math.round(secs / 3600)}h ago`;
  return `${Math.round(secs / 86400)}d ago`;
}

/**
 * Only active people are supposed to get in, so only they are a problem when the
 * door does not hold them. Frozen, pending, inactive, suspended and terminated
 * records being absent is expected.
 */
function needsDoorAccess(row: DeviceUnmatchedSubject): boolean {
  return row.status === "active";
}

function subjectLabel(type: DeviceSubjectType, id: number): string {
  return `${type === "staff" ? "Staff" : "Member"} #${id}`;
}

function openProfile(type: DeviceSubjectType, id: number) {
  if (type !== "member") return;
  window.dispatchEvent(new CustomEvent("app:navigate", { detail: { route: "member_detail", id } }));
}

function Tile({
  label,
  value,
  tone,
  detail,
  active,
  onClick,
}: {
  label: string;
  value: number;
  tone: "good" | "warn" | "muted";
  /** A second line under the label, for a breakdown. */
  detail?: string;
  active?: boolean;
  onClick?: () => void;
}) {
  const color = tone === "good" ? "var(--c-4ade80)" : tone === "warn" && value > 0 ? "var(--c-fbbf24)" : "var(--c-e2e8f0)";
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={!onClick}
      style={{
        ...CARD,
        padding: "12px 14px",
        textAlign: "left",
        cursor: onClick ? "pointer" : "default",
        borderColor: active ? "rgba(var(--rgb-ov), 0.3)" : "var(--c-27272e)",
        display: "grid",
        gap: 4,
      }}
    >
      <span style={{ fontSize: 22, fontWeight: 700, color }}>{value}</span>
      <span style={LABEL}>{label}</span>
      {detail && <span style={{ fontSize: 10.5, color: "var(--c-64748b)" }}>{detail}</span>}
    </button>
  );
}

function TabButton({
  active,
  label,
  count,
  onClick,
}: {
  active: boolean;
  label: string;
  count: number;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      style={{
        background: active ? "rgba(var(--rgb-ov), 0.08)" : "transparent",
        border: `1px solid ${active ? "rgba(var(--rgb-ov), 0.25)" : "transparent"}`,
        borderRadius: 8,
        padding: "7px 12px",
        fontSize: 13,
        fontWeight: 600,
        color: active ? "var(--c-ffffff)" : "var(--c-94a3b8)",
        cursor: "pointer",
      }}
    >
      {label} <span style={{ color: "var(--c-64748b)", fontWeight: 500 }}>{count}</span>
    </button>
  );
}

function AppOnlyRow({ row }: { row: DeviceUnmatchedSubject }) {
  return (
    <div style={{ ...ROW, display: "flex", alignItems: "center", gap: 10 }}>
      <div style={{ display: "grid", gap: 2, minWidth: 0 }}>
        <span style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>{row.full_name}</span>
        <span style={LABEL}>
          {subjectLabel(row.subject_type, row.subject_id)}
          {row.status ? ` · ${row.status}` : ""}
          {row.device_pin ? ` · linked to ID ${row.device_pin}` : " · not linked"}
          {row.push_failures > 0 ? ` · refused by the terminal ${row.push_failures}×` : ""}
        </span>
      </div>
      {row.subject_type === "member" && (
        <button
          type="button"
          className="button ghost"
          onClick={() => openProfile(row.subject_type, row.subject_id)}
          style={{ ...SMALL_BUTTON, marginLeft: "auto", flexShrink: 0 }}
        >
          Open profile
        </button>
      )}
    </div>
  );
}

function DifferenceRow({ diff, filter }: { diff: DeviceAuditDifference; filter: IssueFilter }) {
  const issues =
    filter === "all" ? diff.issues : diff.issues.filter((i) => ISSUE_META[i.kind].filter === filter);

  return (
    <div style={{ ...ROW, gap: 10 }}>
      <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
        <div style={{ display: "grid", gap: 2, minWidth: 0 }}>
          <span style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>{diff.full_name}</span>
          <span style={LABEL}>
            {subjectLabel(diff.subject_type, diff.subject_id)} · terminal ID {diff.device_pin}
            {diff.status ? ` · ${diff.status}` : ""}
          </span>
        </div>
        <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
          {diff.issues.map((i, idx) => (
            <span
              key={idx}
              style={{
                fontSize: 10.5,
                fontWeight: 700,
                color: ISSUE_META[i.kind].color,
                border: `1px solid color-mix(in srgb, ${ISSUE_META[i.kind].color} 33%, transparent)`,
                borderRadius: 999,
                padding: "1px 8px",
              }}
            >
              {ISSUE_META[i.kind].label}
            </span>
          ))}
        </div>
        <div style={{ marginLeft: "auto", display: "flex", gap: 6 }}>
          {diff.subject_type === "member" && (
            <button
              type="button"
              className="button ghost"
              onClick={() => openProfile(diff.subject_type, diff.subject_id)}
              style={SMALL_BUTTON}
            >
              Open profile
            </button>
          )}
        </div>
      </div>

      {/* Field | App | Terminal, one line per difference. */}
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "minmax(110px, auto) 1fr 1fr",
          columnGap: 12,
          rowGap: 4,
          fontSize: 12,
          alignItems: "baseline",
        }}
      >
        <span style={LABEL}>Field</span>
        <span style={LABEL}>App</span>
        <span style={LABEL}>Terminal</span>
        {issues.map((i, idx) => (
          <div key={idx} style={{ display: "contents" }}>
            <span style={{ color: ISSUE_META[i.kind].color, fontWeight: 600 }} title={ISSUE_META[i.kind].hint}>
              {ISSUE_META[i.kind].label}
            </span>
            <span style={{ color: "var(--c-e2e8f0)" }}>{i.app}</span>
            <span style={{ color: "var(--c-e2e8f0)" }}>{i.device}</span>
          </div>
        ))}
      </div>

      {/* One line per kind shown, saying what the difference means at the door. */}
      <div style={{ display: "grid", gap: 2 }}>
        {Array.from(new Set(issues.map((i) => i.kind))).map((k) => (
          <span key={k} style={{ ...LABEL, lineHeight: 1.5 }}>
            {ISSUE_META[k].label}: {ISSUE_META[k].hint}
          </span>
        ))}
      </div>
    </div>
  );
}

/**
 * Terminal audit: checks every person's door record against the app.
 *
 * Look, never touch. Nothing on this page changes the app or the terminal; even
 * reading asks only for the terminal's records. Corrections are made where the
 * record lives (the member's profile, the terminal itself), so an audit can be
 * opened by anyone without risk.
 *
 * Three questions, one per tab: whose records disagree (name, access, expiry,
 * disabled, biometrics), who the app has that the door does not, and who the door
 * has that the app does not. Everything is compared against the terminal's own
 * answer to "what do you hold", never against what the app believes it sent.
 */
function SenseFaceReconcilePage({ onBack }: { onBack: () => void }) {
  const [data, setData] = useState<DeviceReconcileLists | null>(null);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [tab, setTab] = useState<Tab>("differences");
  const [issueFilter, setIssueFilter] = useState<IssueFilter>("all");
  const [search, setSearch] = useState("");
  const [showInactive, setShowInactive] = useState(false);
  // "waiting": asked, nothing back yet. "receiving": pages are arriving.
  const [relinked, setRelinked] = useState<RelinkResult | null>(null);
  // Offered only while a manager has it switched on in Settings.
  const [relinkEnabled, setRelinkEnabled] = useState(false);
  useEffect(() => {
    settingsGet()
      .then((s) => setRelinkEnabled(Boolean(s.relink_enabled)))
      .catch(() => setRelinkEnabled(false));
  }, []);
  const [refreshState, setRefreshState] = useState<"idle" | "waiting" | "receiving">("idle");
  const settleTimer = useRef<number | undefined>(undefined);
  const answerTimer = useRef<number | undefined>(undefined);
  const confirmTimer = useRef<number | undefined>(undefined);

  const load = useCallback(async () => {
    try {
      setData(await deviceReconcileLists());
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  // Reload once the terminal's pages stop arriving, rather than after a guessed
  // delay. Also catches answers nobody here asked for, such as a refresh started
  // from another screen.
  useEffect(() => {
    let cancelled = false;
    const unlisteners: Array<() => void> = [];
    const on = (evt: string, handler: () => void) =>
      listen(evt, handler)
        .then((fn) => (cancelled ? fn() : unlisteners.push(fn)))
        .catch(() => {});

    on("device:roster", () => {
      window.clearTimeout(answerTimer.current);
      setRefreshState((st) => (st === "idle" ? st : "receiving"));
      window.clearTimeout(settleTimer.current);
      settleTimer.current = window.setTimeout(async () => {
        await load();
        setRefreshState((st) => {
          if (st !== "idle") {
            setError(null);
            setNotice("Updated from the terminal.");
          }
          return "idle";
        });
      }, PAGES_SETTLED_MS);
    });
    // Connection changes decide whether a pending request can be answered at all.
    on("device:online", () => load());
    on("device:offline", () => load());
    // Each confirmed user, deletion or biometric changes what the terminal holds.
    // A sync can confirm dozens in a row, so wait for a quiet second and reload once.
    on("device:command_result", () => {
      window.clearTimeout(confirmTimer.current);
      confirmTimer.current = window.setTimeout(() => load(), 1000);
    });

    return () => {
      cancelled = true;
      unlisteners.forEach((fn) => fn());
      window.clearTimeout(settleTimer.current);
      window.clearTimeout(answerTimer.current);
      window.clearTimeout(confirmTimer.current);
    };
  }, [load]);

  const q = search.trim().toLowerCase();

  const differences = useMemo(() => {
    const rows = data?.audit?.differences ?? [];
    return rows.filter((d) => {
      if (issueFilter !== "all" && !d.issues.some((i) => ISSUE_META[i.kind].filter === issueFilter)) {
        return false;
      }
      return !q || d.full_name.toLowerCase().includes(q) || String(d.subject_id) === q || d.device_pin === q;
    });
  }, [data, issueFilter, q]);

  const filterCounts = useMemo(() => {
    const counts: Record<IssueFilter, number> = { all: 0, name: 0, dates: 0, disabled: 0, biometrics: 0 };
    for (const d of data?.audit?.differences ?? []) {
      counts.all += 1;
      const kinds = new Set(d.issues.map((i) => ISSUE_META[i.kind].filter));
      kinds.forEach((k) => (counts[k] += 1));
    }
    return counts;
  }, [data]);

  const appOnly = useMemo(() => {
    const rows = data?.app_only ?? [];
    return q ? rows.filter((r) => r.full_name.toLowerCase().includes(q) || String(r.subject_id) === q) : rows;
  }, [data, q]);
  const appOnlyActive = useMemo(() => appOnly.filter(needsDoorAccess), [appOnly]);
  const appOnlyOther = useMemo(() => appOnly.filter((r) => !needsDoorAccess(r)), [appOnly]);

  const deviceOnly = useMemo(() => {
    const rows = data?.device_only ?? [];
    return q
      ? rows.filter((r) => (r.device_name ?? "").toLowerCase().includes(q) || r.device_pin.includes(q))
      : rows;
  }, [data, q]);

  const readTerminal = async () => {
    setBusy(true);
    setError(null);
    try {
      // Read-only: asks for the records and nothing else. The full reconcile also sets
      // the clock and removes orphaned users, which is not this page's business.
      await deviceReadRoster();
      setRefreshState("waiting");
      setNotice(
        data?.connected
          ? "Asked the terminal for its records. Waiting for it to answer…"
          : "Request queued. The terminal is offline, so it will be sent when it reconnects."
      );
      await load();
      window.clearTimeout(answerTimer.current);
      answerTimer.current = window.setTimeout(() => {
        setRefreshState((st) => {
          if (st !== "waiting") return st;
          setNotice(null);
          setError(
            "The terminal has not answered in 30 seconds. What is shown is the previous read; it will update by itself when the answer arrives."
          );
          return "idle";
        });
      }, ANSWER_TIMEOUT_MS);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  // Links device users to the records their IDs belong to. App records only.
  const relinkAll = async () => {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      setRelinked(await deviceRelinkAll());
      await load();
    } catch (e: any) {
      setError(e?.message || String(e));
    } finally {
      setBusy(false);
    }
  };

  if (loading) return <div style={{ padding: 24, color: "var(--c-94a3b8)" }}>Loading…</div>;

  if (!data?.configured) {
    return (
      <div style={{ padding: 24 }}>
        <button type="button" className="button ghost" onClick={onBack} style={{ marginBottom: 16 }}>
          ← Back
        </button>
        <div style={CARD}>No access terminal is configured.</div>
      </div>
    );
  }

  const neverAnswered = (data.roster_size ?? 0) === 0;
  const audit = data.audit;
  const activeMissing = data.app_only.filter(needsDoorAccess).length;
  const readAge = ageOf(data.roster_answered_at);

  return (
    <div style={{ display: "grid", gap: 16, padding: 24, width: "100%", boxSizing: "border-box" }}>
      {/* Header */}
      <div style={{ display: "flex", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
        <button type="button" className="button ghost" onClick={onBack}>
          ← Back
        </button>
        <div style={{ display: "grid", gap: 2 }}>
          <h2 style={{ margin: 0, fontSize: 18, fontWeight: 700, color: "var(--c-ffffff)" }}>Terminal audit</h2>
          <span style={LABEL}>
            {data.terminal_name} · {data.connected ? "connected" : "offline"}
            {data.roster_size ? ` · holds ${data.roster_size} user(s)` : ""}
            {readAge ? ` · last read ${readAge}` : ""}
          </span>
        </div>
        {relinkEnabled && (
        <button
          type="button"
          className="button ghost"
          onClick={relinkAll}
          disabled={busy || refreshState !== "idle"}
          title="Link terminal users to the members and staff their IDs belong to, where the names match. Only changes the app; nothing is sent to the terminal."
          style={{ marginLeft: "auto", fontSize: 13 }}
        >
          Relink all
        </button>
        )}
        <button
          type="button"
          className="button"
          onClick={readTerminal}
          disabled={busy || refreshState !== "idle"}
          style={{ marginLeft: relinkEnabled ? undefined : "auto", fontSize: 13 }}
        >
          {refreshState === "waiting"
            ? "Waiting for terminal…"
            : refreshState === "receiving"
            ? "Receiving records…"
            : "Read terminal again"}
        </button>
      </div>

      {/* Status */}
      {error && (
        <div style={{ ...CARD, borderColor: "rgba(239,68,68,0.4)", color: "var(--c-fca5a5)", fontSize: 13 }}>{error}</div>
      )}
      {notice && !error && (
        <div style={{ ...CARD, borderColor: "rgba(var(--rgb-green), 0.35)", color: "var(--c-86efac)", fontSize: 13 }}>
          {notice}
        </div>
      )}
      {data.awaiting_roster && refreshState === "idle" && !neverAnswered && (
        <div style={{ ...CARD, borderColor: "rgba(var(--rgb-amber), 0.4)", color: "var(--c-fbbf24)", fontSize: 13 }}>
          A fresh read was requested but the terminal has not answered yet
          {data.connected ? "" : " (it is offline)"}. Showing the previous read; this page updates by
          itself when the answer arrives.
        </div>
      )}
      {neverAnswered && (
        <div style={{ ...CARD, borderColor: "rgba(var(--rgb-amber), 0.4)", color: "var(--c-fbbf24)", fontSize: 13, lineHeight: 1.6 }}>
          The terminal has not sent its records yet, so nothing can be compared. Press{" "}
          <strong>Read terminal again</strong> and give it a few seconds.
        </div>
      )}

      {relinked && <RelinkResultPanel result={relinked} onClose={() => setRelinked(null)} />}

      {/* Summary: each tile opens the list behind it. */}
      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(150px, 1fr))", gap: 12 }}>
        {/* Everyone in the app, active or not: what the other cards are measured against. */}
        <Tile
          label="In the app"
          value={(data.in_app?.members ?? 0) + (data.in_app?.staff ?? 0)}
          tone="muted"
          detail={`${data.in_app?.members ?? 0} members · ${data.in_app?.staff ?? 0} staff`}
        />
        <Tile label="In sync" value={audit?.in_sync ?? 0} tone="good" />
        <Tile
          label="Records differ"
          value={audit?.differences.length ?? 0}
          tone="warn"
          active={tab === "differences"}
          onClick={() => setTab("differences")}
        />
        <Tile
          label="Active, not on terminal"
          value={activeMissing}
          tone="warn"
          active={tab === "app_only"}
          onClick={() => setTab("app_only")}
        />
        <Tile
          label="Only on terminal"
          value={data.device_only.length}
          tone="muted"
          active={tab === "device_only"}
          onClick={() => setTab("device_only")}
        />
      </div>

      {/* Tabs and search */}
      <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
        <TabButton
          active={tab === "differences"}
          label="Records differ"
          count={audit?.differences.length ?? 0}
          onClick={() => setTab("differences")}
        />
        <TabButton
          active={tab === "app_only"}
          label="Not on terminal"
          count={data.app_only.length}
          onClick={() => setTab("app_only")}
        />
        <TabButton
          active={tab === "device_only"}
          label="Only on terminal"
          count={data.device_only.length}
          onClick={() => setTab("device_only")}
        />
        <input
          className="input"
          placeholder="Search name or ID…"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          style={{ marginLeft: "auto", width: 220, fontSize: 13 }}
        />
      </div>

      {/* Records differ */}
      {tab === "differences" && (
        <div style={{ ...CARD, display: "grid", gap: 10 }}>
          <p style={{ ...LABEL, margin: 0, lineHeight: 1.6 }}>
            People on both sides whose terminal record does not match the app: name, whether the
            door lets them in, expiry date, disabled at the terminal
            {audit?.biometrics_compared ? ", and faces and fingerprints." : "."}
          </p>
          {audit && !audit.biometrics_compared && !neverAnswered && (
            <div style={{ ...LABEL, color: "var(--c-fbbf24)" }}>
              Biometrics were not compared: the terminal did not report any faces or fingerprints in
              its last answer.
            </div>
          )}

          <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
            {(Object.keys(FILTER_LABELS) as IssueFilter[])
              .filter((f) => f === "all" || filterCounts[f] > 0)
              .map((f) => (
                <button
                  key={f}
                  type="button"
                  onClick={() => setIssueFilter(f)}
                  style={{
                    fontSize: 12,
                    padding: "4px 10px",
                    borderRadius: 999,
                    border: `1px solid ${issueFilter === f ? "rgba(var(--rgb-ov), 0.3)" : "var(--c-27272e)"}`,
                    background: issueFilter === f ? "rgba(var(--rgb-ov), 0.08)" : "transparent",
                    color: issueFilter === f ? "var(--c-ffffff)" : "var(--c-94a3b8)",
                    cursor: "pointer",
                  }}
                >
                  {FILTER_LABELS[f]} · {filterCounts[f]}
                </button>
              ))}
          </div>

          <div style={{ display: "grid", gap: 8, maxHeight: 560, overflowY: "auto" }}>
            {differences.length === 0 ? (
              <div style={{ ...LABEL, padding: 12 }}>
                {(audit?.differences.length ?? 0) === 0
                  ? neverAnswered
                    ? "Nothing to compare until the terminal sends its records."
                    : "Every person on the terminal matches the app."
                  : "No match."}
              </div>
            ) : (
              differences.map((d) => (
                <DifferenceRow key={`${d.subject_type}-${d.subject_id}`} diff={d} filter={issueFilter} />
              ))
            )}
          </div>
        </div>
      )}

      {/* Not on terminal */}
      {tab === "app_only" && (
        <div style={{ ...CARD, display: "grid", gap: 8 }}>
          <p style={{ ...LABEL, margin: 0, lineHeight: 1.6 }}>
            In the app, but the terminal does not report holding them, so they cannot get in.
          </p>
          <div style={{ display: "grid", gap: 6, maxHeight: 560, overflowY: "auto" }}>
            <div
              style={{
                fontSize: 12,
                fontWeight: 700,
                color: appOnlyActive.length ? "var(--c-fbbf24)" : "var(--c-94a3b8)",
                padding: "2px 2px 0",
              }}
            >
              Active, not on the door · {appOnlyActive.length}
            </div>
            {appOnlyActive.length === 0 ? (
              <div style={{ ...LABEL, padding: "4px 2px 8px" }}>
                {q ? "No match." : "Every active member and staff member is on the terminal."}
              </div>
            ) : (
              appOnlyActive.map((row) => (
                <AppOnlyRow key={`${row.subject_type}-${row.subject_id}`} row={row} />
              ))
            )}

            {appOnlyOther.length > 0 && (
              <>
                <button
                  type="button"
                  onClick={() => setShowInactive((v) => !v)}
                  style={{
                    background: "none",
                    border: "none",
                    padding: "8px 2px 2px",
                    textAlign: "left",
                    cursor: "pointer",
                    fontSize: 12,
                    fontWeight: 600,
                    color: "var(--c-94a3b8)",
                  }}
                >
                  {showInactive ? "▾" : "▸"} Not active, no action needed · {appOnlyOther.length}
                </button>
                {showInactive &&
                  appOnlyOther.map((row) => (
                    <AppOnlyRow key={`${row.subject_type}-${row.subject_id}`} row={row} />
                  ))}
              </>
            )}
          </div>
        </div>
      )}

      {/* Only on terminal */}
      {tab === "device_only" && (
        <div style={{ ...CARD, display: "grid", gap: 8 }}>
          <p style={{ ...LABEL, margin: 0, lineHeight: 1.6 }}>
            Users the terminal holds that no app record claims, usually enrolled at the device by hand.
            They can still get in. Nothing here is ever deleted automatically.
          </p>
          <div style={{ display: "grid", gap: 6, maxHeight: 560, overflowY: "auto" }}>
            {deviceOnly.length === 0 ? (
              <div style={{ ...LABEL, padding: 12 }}>
                {data.device_only.length === 0
                  ? "Every user on the terminal belongs to someone in the app."
                  : "No match."}
              </div>
            ) : (
              deviceOnly.map((row) => (
                <div key={row.device_pin} style={ROW}>
                  <span style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>
                    {row.device_name || "(no name on device)"}
                  </span>
                  <span style={LABEL}>
                    Terminal ID {row.device_pin} · {deviceDate(row.start_time, "no limit")} →{" "}
                    {deviceDate(row.end_time, "no expiry")}
                    {row.disabled ? " · disabled" : ""}
                  </span>
                </div>
              ))
            )}
          </div>
        </div>
      )}
    </div>
  );
}

/** The terminal audit for whichever networked terminal the gym runs. */
export default function DeviceReconcilePage({ onBack }: { onBack: () => void }) {
  const { isDsf881, loading } = useActiveAccessDevice();
  if (loading) return null;
  return isDsf881 ? <Dsf881AuditPage onBack={onBack} /> : <SenseFaceReconcilePage onBack={onBack} />;
}

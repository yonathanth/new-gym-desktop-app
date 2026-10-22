import { useEffect, useState } from "react";
import { freezeCheck, type FreezeCheckDto, type FreezeHistoryDto, type FreezeRule } from "../api/tauri";
import { useCalendar } from "../CalendarContext";
import { formatDate, parseInputToISO } from "../utils/date";

/**
 * Days a freeze form is asking for: the typed period, the length of a date range,
 * or null for an open-ended freeze.
 */
export function plannedFreezeDays(
  mode: "period" | "date_range" | "indefinite" | string,
  durationDays: string,
  startInput: string,
  endInput: string,
  calendar: { calendar: "gc" | "et" }
): number | null {
  if (mode === "period") {
    const d = parseInt(durationDays, 10);
    return Number.isFinite(d) && d > 0 ? d : null;
  }
  if (mode === "date_range") {
    const s = startInput ? parseInputToISO(startInput, calendar) : new Date().toISOString();
    const e = parseInputToISO(endInput, calendar);
    if (!s || !e) return null;
    const days = Math.round((new Date(e).getTime() - new Date(s).getTime()) / 86400000);
    return days > 0 ? days : null;
  }
  return null;
}

export function describeRule(rule: FreezeRule): string | null {
  const parts: string[] = [];
  if (rule.max_days != null) parts.push(`${rule.max_days} days`);
  if (rule.max_count != null) parts.push(`${rule.max_count} freeze${rule.max_count === 1 ? "" : "s"}`);
  const totals = parts.length > 0 ? parts.join(rule.mode === "all" ? " and " : " or ") + " per subscription period" : null;
  const min = rule.min_days != null ? `at least ${rule.min_days} day${rule.min_days === 1 ? "" : "s"} per freeze` : null;
  if (!totals && !min) return null;
  return [min, totals].filter(Boolean).join("; ");
}

/**
 * Warns, before an unfreeze, when the running freeze has not yet lasted the plan's
 * minimum. Renders nothing otherwise. Advisory only; the unfreeze can go ahead.
 */
export function EarlyUnfreezeNote({
  memberId,
  subscriptionId,
  label,
}: {
  memberId: number;
  /** The add-on subscription being unfrozen; omit for the membership. */
  subscriptionId?: number | null;
  /** Names what is being unfrozen, e.g. the add-on's name. */
  label?: string;
}) {
  const [data, setData] = useState<FreezeCheckDto | null>(null);
  useEffect(() => {
    let cancelled = false;
    freezeCheck(memberId, subscriptionId ?? null, null)
      .then((d) => !cancelled && setData(d))
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [memberId, subscriptionId]);

  if (!data?.early_unfreeze) return null;
  const days = data.current_frozen_days ?? 0;
  return (
    <div
      style={{
        background: "rgba(var(--rgb-amber), 0.08)",
        border: "1px solid rgba(var(--rgb-amber), 0.35)",
        borderRadius: 8,
        padding: "10px 12px",
        display: "grid",
        gap: 4,
      }}
    >
      <span style={{ fontSize: 12.5, fontWeight: 700, color: "var(--c-fbbf24)" }}>
        {label ? `${label}: ` : ""}unfreezing before the minimum
      </span>
      <span style={{ fontSize: 12, color: "var(--c-fde68a)" }}>
        Frozen {days} day{days === 1 ? "" : "s"}; the minimum for one freeze is {data.rule.min_days}.
      </span>
      <span style={{ fontSize: 11.5, color: "var(--c-94a3b8)" }}>This is a warning only; you can still unfreeze.</span>
    </div>
  );
}

/** Past freezes as compact rows: when, how long, ongoing or not, why. */
export function FreezeHistoryList({
  history,
  showPlan,
  calendar,
  empty = "No freezes yet.",
}: {
  history: FreezeHistoryDto[];
  showPlan?: boolean;
  calendar: { calendar: "gc" | "et" };
  empty?: string;
}) {
  if (history.length === 0) return <div style={{ fontSize: 12, color: "var(--c-64748b)" }}>{empty}</div>;
  return (
    <div style={{ display: "grid", gap: 6 }}>
      {history.map((h) => (
        <div
          key={h.id}
          style={{
            display: "grid",
            gridTemplateColumns: "1fr auto",
            gap: 8,
            alignItems: "center",
            padding: "7px 10px",
            borderRadius: 8,
            background: "var(--c-0c0c0e)",
            border: `1px solid ${h.ongoing ? "rgba(var(--rgb-blue-soft), 0.35)" : "var(--c-27272e)"}`,
          }}
        >
          <div style={{ display: "grid", gap: 2, minWidth: 0 }}>
            <span style={{ fontSize: 12.5, color: "var(--c-e2e8f0)", fontWeight: 600 }}>
              {formatDate(h.start_date, calendar)} → {h.ongoing ? "now" : h.ended_at ? formatDate(h.ended_at, calendar) : "—"}
              {showPlan && h.plan_name && (
                <span style={{ color: "var(--c-94a3b8)", fontWeight: 500 }}>
                  {" "}
                  · {h.kind === "addon" ? "Add-on: " : ""}
                  {h.plan_name}
                </span>
              )}
            </span>
            {h.reason && (
              <span style={{ fontSize: 11, color: "var(--c-64748b)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {h.reason}
              </span>
            )}
          </div>
          <span style={{ fontSize: 11.5, fontWeight: 700, color: h.ongoing ? "var(--c-93c5fd)" : "var(--c-cbd5e1)", whiteSpace: "nowrap" }}>
            {h.days_used}d{h.ongoing ? " · frozen" : ""}
          </span>
        </div>
      ))}
    </div>
  );
}

/**
 * Shown in a freeze dialog before confirming: this membership's or add-on's
 * freeze rule, what has been used this period, whether this freeze would pass the
 * rule, and the history. Advisory only; the freeze can still go ahead.
 */
export default function FreezeAdvisory({
  memberId,
  subscriptionId,
  plannedDays,
  label,
  warningOnly,
}: {
  memberId: number;
  /** The add-on subscription being frozen; omit for the membership. */
  subscriptionId?: number | null;
  plannedDays: number | null;
  /** Names what the warning is about, e.g. the add-on's name. */
  label?: string;
  /** Render nothing unless the freeze would break the rule; no history. */
  warningOnly?: boolean;
}) {
  const [data, setData] = useState<FreezeCheckDto | null>(null);
  const [showHistory, setShowHistory] = useState(false);
  const { mode } = useCalendar();
  const calendar = { calendar: mode as "gc" | "et" };

  // Re-checked as the length is edited, debounced so typing is one query.
  useEffect(() => {
    let cancelled = false;
    const t = window.setTimeout(() => {
      freezeCheck(memberId, subscriptionId ?? null, plannedDays)
        .then((d) => !cancelled && setData(d))
        .catch(() => {});
    }, 200);
    return () => {
      cancelled = true;
      window.clearTimeout(t);
    };
  }, [memberId, subscriptionId, plannedDays]);

  if (!data) return null;
  if (warningOnly && !data.over_limit) return null;
  const rule = describeRule(data.rule);

  return (
    <div style={{ display: "grid", gap: 8 }}>
      {data.over_limit ? (
        <div
          style={{
            background: "rgba(var(--rgb-amber), 0.08)",
            border: "1px solid rgba(var(--rgb-amber), 0.35)",
            borderRadius: 8,
            padding: "10px 12px",
            display: "grid",
            gap: 4,
          }}
        >
          <span style={{ fontSize: 12.5, fontWeight: 700, color: "var(--c-fbbf24)" }}>
            {label ? `${label}: outside the freeze rule` : "Outside the freeze rule"}
          </span>
          {data.warnings.map((w, i) => (
            <span key={i} style={{ fontSize: 12, color: "var(--c-fde68a)" }}>
              {w}
            </span>
          ))}
          <span style={{ fontSize: 11.5, color: "var(--c-94a3b8)" }}>
            Rule: {rule}. This is a warning only; you can still freeze.
          </span>
        </div>
      ) : (
        <div style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
          {rule ? (
            <>
              Rule: {rule}. Used this period: <strong style={{ color: "var(--c-e2e8f0)" }}>{data.used_days} days</strong> in{" "}
              <strong style={{ color: "var(--c-e2e8f0)" }}>{data.used_count}</strong> freeze{data.used_count === 1 ? "" : "s"}.
            </>
          ) : (
            <>No freeze limit set. Used this period: {data.used_days} days in {data.used_count} freeze{data.used_count === 1 ? "" : "s"}.</>
          )}
        </div>
      )}

      {!warningOnly && (
      <button
        type="button"
        onClick={() => setShowHistory((v) => !v)}
        style={{ background: "none", border: "none", padding: 0, textAlign: "left", cursor: "pointer", fontSize: 12, fontWeight: 600, color: "var(--c-cbd5e1)" }}
      >
        {showHistory ? "▾" : "▸"} Freeze history ({data.history.length})
      </button>
      )}
      {!warningOnly && showHistory && <FreezeHistoryList history={data.history} calendar={calendar} />}
    </div>
  );
}

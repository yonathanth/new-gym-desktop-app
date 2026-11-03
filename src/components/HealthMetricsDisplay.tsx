import { useCallback, useEffect, useMemo, useState } from "react";
import type { HealthMetricHistoryDto } from "../api/tauri";
import { healthMetricGetHistory, healthMetricGetLatest } from "../api/tauri";
import HealthMetricModal from "./HealthMetricModal";
import {
  formatMetric,
  HEADLINE,
  METRICS,
  toDisplay,
  useRecordedMetrics,
  type MetricDef,
} from "../utils/progressMetrics";

/** Status from the gym's healthy ranges (Settings → Health metrics). */
const STATUS: Record<string, { color: string; bg: string; label: string }> = {
  LOW: { color: "var(--c-fbbf24)", bg: "rgba(251, 191, 36, 0.12)", label: "Low" },
  STANDARD: { color: "var(--c-4ade80)", bg: "rgba(74, 222, 128, 0.12)", label: "Healthy" },
  HIGH: { color: "var(--c-fbbf24)", bg: "rgba(251, 191, 36, 0.12)", label: "High" },
  EXCELLENT: { color: "var(--c-38bdf8)", bg: "rgba(56, 189, 248, 0.12)", label: "Excellent" },
};

/** A small line of the values over time, oldest to newest. */
function Sparkline({ values, color }: { values: number[]; color: string }) {
  if (values.length < 2) return <div style={{ height: 28 }} />;
  const min = Math.min(...values);
  const max = Math.max(...values);
  const span = max - min || 1;
  const w = 120;
  const h = 28;
  const points = values
    .map((v, i) => `${((i / (values.length - 1)) * w).toFixed(1)},${(h - 3 - ((v - min) / span) * (h - 6)).toFixed(1)}`)
    .join(" ");
  return (
    <svg width="100%" height={h} viewBox={`0 0 ${w} ${h}`} preserveAspectRatio="none" aria-hidden="true">
      <polyline points={points} fill="none" stroke={color} strokeWidth="2" strokeLinejoin="round" strokeLinecap="round" />
    </svg>
  );
}

function Change({ label, def, from, to }: { label: string; def: MetricDef; from: number | null; to: number | null }) {
  if (from == null || to == null) return null;
  const diff = Math.round((to - from) * 10 ** def.decimals) / 10 ** def.decimals;
  const sign = diff > 0 ? "+" : diff < 0 ? "−" : "±";
  return (
    <span style={{ fontSize: 11.5, color: "var(--c-94a3b8)" }}>
      {label}{" "}
      <strong style={{ color: "var(--c-e2e8f0)", fontWeight: 600 }}>
        {sign}
        {formatMetric(def, Math.abs(diff))}
      </strong>
    </span>
  );
}

function HeadlineCard({
  def,
  history,
  status,
}: {
  def: MetricDef;
  /** Oldest first */
  history: HealthMetricHistoryDto[];
  status?: string;
}) {
  const series = history
    .map((m) => toDisplay(def, m[def.key] as number | null | undefined))
    .filter((v): v is number => v != null);
  const current = series.at(-1) ?? null;
  const st = status ? STATUS[status] : undefined;
  return (
    <div
      style={{
        background: "var(--c-0c0c0e)",
        border: "1px solid var(--c-27272e)",
        borderRadius: 10,
        padding: "12px 14px",
        display: "grid",
        gap: 6,
      }}
    >
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
        <span style={{ fontSize: 12, fontWeight: 600, color: "var(--c-94a3b8)" }}>{def.label}</span>
        {st && (
          <span style={{ fontSize: 11, fontWeight: 600, color: st.color, background: st.bg, borderRadius: 999, padding: "1px 8px" }}>
            {st.label}
          </span>
        )}
      </div>
      <div style={{ fontSize: 22, fontWeight: 700, color: "var(--c-ffffff)" }}>{formatMetric(def, current)}</div>
      <Sparkline values={series} color={st?.color ?? "var(--c-94a3b8)"} />
      <div style={{ display: "flex", gap: 12, flexWrap: "wrap" }}>
        <Change label="Since last" def={def} from={series.at(-2) ?? null} to={current} />
        {series.length > 2 && <Change label="Since start" def={def} from={series[0]} to={current} />}
      </div>
    </div>
  );
}

/** A member's progress: headline measures with their trend, and the rest on request. */
export default function HealthMetricsDisplay({ memberId }: { memberId: number }) {
  const recorded = useRecordedMetrics();
  const [history, setHistory] = useState<HealthMetricHistoryDto[]>([]);
  const [statuses, setStatuses] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [showModal, setShowModal] = useState(false);
  const [showMore, setShowMore] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [rows, latest] = await Promise.all([
        healthMetricGetHistory({ member_id: memberId, limit: 200, offset: 0 }),
        healthMetricGetLatest(memberId),
      ]);
      setHistory(
        [...rows].sort((a, b) => new Date(a.measured_at).getTime() - new Date(b.measured_at).getTime()),
      );
      setStatuses(latest?.statuses ?? {});
    } catch (e) {
      setError((e as { message?: string })?.message || "Failed to load measurements");
    } finally {
      setLoading(false);
    }
  }, [memberId]);

  useEffect(() => {
    load();
  }, [load]);

  const latest = history.at(-1) ?? null;
  const hasValue = (key: MetricDef["key"]) => history.some((m) => m[key] != null);
  const headline = useMemo(
    () => METRICS.filter((m) => HEADLINE.includes(m.key) && (recorded.includes(m.key) || hasValue(m.key))).slice(0, 4),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [recorded, history],
  );
  const others = METRICS.filter((m) => !headline.includes(m) && latest?.[m.key] != null);

  if (loading) {
    return (
      <div className="card" style={{ padding: 16 }}>
        <div className="label">Loading measurements…</div>
      </div>
    );
  }
  if (error) {
    return (
      <div className="card" style={{ padding: 16 }}>
        <div className="label" style={{ color: "var(--c-ff6b6b)" }}>{error}</div>
      </div>
    );
  }

  return (
    <>
      <div className="card" style={{ padding: 16, display: "grid", gap: 14 }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
          <div>
            <h4 style={{ margin: 0 }}>Progress</h4>
            {latest && (
              <div className="label" style={{ fontSize: 12, opacity: 0.75, margin: "2px 0 0" }}>
                {history.length} measurement{history.length === 1 ? "" : "s"} · last on{" "}
                {new Date(latest.measured_at).toLocaleDateString()}
              </div>
            )}
          </div>
          <div style={{ display: "flex", gap: 8 }}>
            {latest && (
              <button
                className="button ghost"
                onClick={() =>
                  window.dispatchEvent(
                    new CustomEvent("app:navigate", { detail: { route: "health_metrics_history", memberId } }),
                  )
                }
              >
                History
              </button>
            )}
            <button className="button" onClick={() => setShowModal(true)}>
              {latest ? "Add measurement" : "Add first measurement"}
            </button>
          </div>
        </div>

        {!latest ? (
          <div className="label">No measurements yet.</div>
        ) : (
          <>
            <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(160px, 1fr))", gap: 10 }}>
              {headline.map((def) => (
                <HeadlineCard key={def.key} def={def} history={history} status={statuses[def.key]} />
              ))}
            </div>

            {(others.length > 0 || latest.body_type) && (
              <div>
                <button
                  className="button ghost"
                  onClick={() => setShowMore((v) => !v)}
                  aria-expanded={showMore}
                  style={{ fontSize: 12.5, padding: "5px 10px" }}
                >
                  {showMore ? "Hide" : "More measurements"} ({others.length + (latest.body_type ? 1 : 0)})
                </button>
                {showMore && (
                  <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(150px, 1fr))", gap: 8, marginTop: 10 }}>
                    {others.map((def) => {
                      const st = STATUS[statuses[def.key] ?? ""];
                      return (
                        <div key={def.key} style={{ padding: "8px 10px", border: "1px solid var(--c-27272e)", borderRadius: 8 }}>
                          <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)" }}>{def.label}</div>
                          <div style={{ fontSize: 15, fontWeight: 600, color: st?.color ?? "var(--c-ffffff)" }}>
                            {formatMetric(def, toDisplay(def, latest[def.key] as number | null | undefined))}
                          </div>
                        </div>
                      );
                    })}
                    {latest.body_type && (
                      <div style={{ padding: "8px 10px", border: "1px solid var(--c-27272e)", borderRadius: 8 }}>
                        <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)" }}>Body type</div>
                        <div style={{ fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>{latest.body_type}</div>
                      </div>
                    )}
                  </div>
                )}
              </div>
            )}
          </>
        )}
      </div>

      <HealthMetricModal
        open={showModal}
        onClose={() => setShowModal(false)}
        memberId={memberId}
        onSaved={() => {
          load();
          setShowModal(false);
        }}
      />
    </>
  );
}

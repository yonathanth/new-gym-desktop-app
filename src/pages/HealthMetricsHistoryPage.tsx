import { useEffect, useMemo, useState } from "react";
import type { HealthMetricHistoryDto, MemberDto } from "../api/tauri";
import { healthMetricGetHistory, memberGetById } from "../api/tauri";
import { METRICS, toDisplay } from "../utils/progressMetrics";

type MetricKey =
  | "weight"
  | "body_fat_percent"
  | "bmi"
  | "muscle_mass";

function metricLabel(k: MetricKey) {
  switch (k) {
    case "weight":
      return "Weight (kg)";
    case "body_fat_percent":
      return "Body Fat (%)";
    case "bmi":
      return "BMI";
    case "muscle_mass":
      return "Muscle Mass (kg)";
  }
}

function metricColor(k: MetricKey) {
  switch (k) {
    case "weight":
      return "var(--c-4ade80)";
    case "body_fat_percent":
      return "var(--c-f87171)";
    case "bmi":
      return "var(--c-60a5fa)";
    case "muscle_mass":
      return "var(--c-f59e0b)";
  }
}

/** Masses are stored in pounds and shown in kilograms. */
function shown(key: string, v: unknown): unknown {
  const def = METRICS.find((m) => m.key === key);
  return def && typeof v === "number" ? toDisplay(def, v) : v;
}

function fmt(v: any) {
  if (v == null) return "—";
  if (typeof v === "number") return Number.isFinite(v) ? String(v) : "—";
  if (typeof v === "string" && v.trim() === "") return "—";
  return String(v);
}

function Sparkline({
  values,
  color,
  height = 90,
  width = 260,
}: {
  values: { x: number; y: number }[];
  color: string;
  height?: number;
  width?: number;
}) {
  const w = width ?? 260;
  if (values.length < 2) {
    return (
      <div className="label" style={{ opacity: 0.7 }}>
        Not enough data
      </div>
    );
  }

  const xs = values.map((p) => p.x);
  const ys = values.map((p) => p.y);
  const minX = Math.min(...xs);
  const maxX = Math.max(...xs);
  const minY = Math.min(...ys);
  const maxY = Math.max(...ys);
  const spanX = Math.max(1, maxX - minX);
  const spanY = Math.max(1e-9, maxY - minY);

  // Inset so the highest point and the end dot are not cut off at the edges.
  const pad = 6;
  const px = (x: number) => pad + ((x - minX) / spanX) * (w - pad * 2);
  const py = (y: number) => height - pad - ((y - minY) / spanY) * (height - pad * 2);

  const pts = values.map((p) => `${px(p.x).toFixed(1)},${py(p.y).toFixed(1)}`).join(" ");

  const areaPts = `${px(maxX)},${height} ${px(minX)},${height} ${pts}`;
  const last = values[values.length - 1];
  const lastX = px(last.x);
  const lastY = py(last.y);

  return (
    <div style={{ width: "100%", maxWidth: w }}>
      <svg width="100%" height={height} viewBox={`0 0 ${w} ${height}`} style={{ display: "block" }}>
        <defs>
          <linearGradient id={`grad-${color.replace(/[^a-z0-9]/gi, "")}`} x1="0" x2="0" y1="0" y2="1">
            <stop offset="0%" stopColor={color} stopOpacity={0.25} />
            <stop offset="100%" stopColor={color} stopOpacity={0.02} />
          </linearGradient>
        </defs>
        <polyline
          points={areaPts}
          fill={`url(#grad-${color.replace(/[^a-z0-9]/gi, "")})`}
          stroke="none"
        />
        <polyline
          points={pts}
          fill="none"
          stroke={color}
          strokeWidth={2.5}
          strokeLinejoin="round"
          strokeLinecap="round"
        />
        <circle
          cx={lastX}
          cy={lastY}
          r={4}
          fill={color}
          stroke="var(--color-surface)"
          strokeWidth={1.5}
        />
      </svg>
    </div>
  );
}

function TrendCard({
  title,
  values,
  color,
  latestLabel,
}: {
  title: string;
  values: { x: number; y: number }[];
  color: string;
  latestLabel: string;
}) {
  const latest = values.length ? values[values.length - 1].y : null;
  const first = values.length ? values[0].y : null;
  const delta =
    latest != null && first != null ? (latest as number) - (first as number) : null;
  const min = values.length ? Math.min(...values.map((v) => v.y)) : null;
  const max = values.length ? Math.max(...values.map((v) => v.y)) : null;

  return (
    <div className="card" style={{ padding: 12, gap: 8, border: `1px solid color-mix(in srgb, ${color} 13%, transparent)`, minWidth: 0 }}>
      <div style={{ display: "flex", justifyContent: "space-between", gap: 12 }}>
        <div style={{ minWidth: 0 }}>
          <div className="label" style={{ fontSize: 12, opacity: 0.7 }}>
            {title}
          </div>
          <div style={{ fontSize: 18, fontWeight: 700 }}>
            {latest != null ? latest : "—"}{" "}
            <span className="label" style={{ fontSize: 12, opacity: 0.7 }}>
              {latestLabel}
            </span>
          </div>
        </div>
        <div
          className="label"
          style={{
            fontSize: 12,
            opacity: 0.9,
            whiteSpace: "nowrap",
            alignSelf: "flex-start",
            textAlign: "right",
          }}
        >
          <div>{delta == null ? "—" : `${delta >= 0 ? "+" : ""}${delta.toFixed(1)}`}</div>
          <div style={{ opacity: 0.7 }}>Δ overall</div>
        </div>
      </div>
      <div style={{ width: "100%", minWidth: 0 }}>
        <Sparkline values={values} color={color} />
      </div>
      <div className="label" style={{ display: "flex", gap: 12, fontSize: 12, opacity: 0.8 }}>
        <span>Min: {min ?? "—"}</span>
        <span>Max: {max ?? "—"}</span>
      </div>
    </div>
  );
}

export default function HealthMetricsHistoryPage({
  memberId,
  onBack,
}: {
  memberId: number | null | undefined;
  onBack: () => void;
}) {
  const [member, setMember] = useState<MemberDto | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [history, setHistory] = useState<HealthMetricHistoryDto[]>([]);

  useEffect(() => {
    if (!memberId) {
      setError("Missing member id");
      setLoading(false);
      return;
    }
    let alive = true;
    (async () => {
      setLoading(true);
      setError(null);
      try {
        const [m, data] = await Promise.all([
          memberGetById(memberId),
          healthMetricGetHistory({ member_id: memberId, limit: 5000, offset: 0 }),
        ]);
        if (!alive) return;
        setMember(m);
        // Sort ascending by measured_at for clean charts
        const sorted = [...data].sort(
          (a, b) =>
            new Date(a.measured_at).getTime() - new Date(b.measured_at).getTime()
        );
        setHistory(sorted);
      } catch (e: any) {
        console.error("Failed to load health metrics history page", e);
        if (!alive) return;
        setError(e?.message || "Failed to load history");
      } finally {
        if (!alive) return;
        setLoading(false);
      }
    })();
    return () => {
      alive = false;
    };
  }, [memberId]);

  const chartData = useMemo(() => {
    const keys: MetricKey[] = ["weight", "body_fat_percent", "bmi", "muscle_mass"];
    const out: Record<MetricKey, { x: number; y: number }[]> = {
      weight: [],
      body_fat_percent: [],
      bmi: [],
      muscle_mass: [],
    };
    for (const e of history) {
      const t = new Date(e.measured_at).getTime();
      for (const k of keys) {
        const v = shown(k, (e as any)[k]);
        if (typeof v === "number" && Number.isFinite(v)) out[k].push({ x: t, y: v });
      }
    }
    return out;
  }, [history]);

  const columns = useMemo(
    () =>
      [
        { key: "measured_at", label: "Measured At" },
        { key: "weight", label: "Weight (kg)" },
        { key: "body_fat_percent", label: "Body Fat (%)" },
        { key: "bmi", label: "BMI" },
        { key: "muscle_mass", label: "Muscle Mass (kg)" },
        { key: "lean_body_mass", label: "Lean Body Mass (kg)" },
        { key: "bone_mass", label: "Bone Mass (kg)" },
        { key: "skeletal_muscle_mass", label: "Skeletal Muscle Mass (kg)" },
        { key: "visceral_fat", label: "Visceral Fat" },
        { key: "subcutaneous_fat_percent", label: "Subcutaneous Fat (%)" },
        { key: "protein_percent", label: "Protein (%)" },
        { key: "bmr", label: "BMR (kcal)" },
        { key: "heart_rate", label: "Heart Rate (bpm)" },
        { key: "body_age", label: "Body Age" },
        { key: "body_type", label: "Body Type" },
      ] as const,
    []
  );

  return (
    <div className="panel" style={{ height: "100%", display: "flex", flexDirection: "column" }}>
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "flex-start",
          gap: 12,
          marginBottom: 12,
          flexWrap: "wrap",
        }}
      >
        <div style={{ minWidth: 0 }}>
          <div className="label" style={{ textTransform: "uppercase", letterSpacing: "0.05em", opacity: 0.8 }}>
            Progress Report
          </div>
          <h2 style={{ margin: "4px 0 8px 0" }}>
            {member ? member.full_name : "Member"}
          </h2>
          {member && member.blood_type ? (
            <div
              style={{
                display: "flex",
                gap: 16,
                flexWrap: "wrap",
                fontSize: 13,
                color: "var(--color-muted)",
              }}
            >
              {member.blood_type ? (
                <span><strong style={{ color: "var(--color-text)", fontWeight: 500 }}>Blood type:</strong> {member.blood_type}</span>
              ) : null}
            </div>
          ) : null}
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button className="button ghost" onClick={onBack}>
            Back
          </button>
        </div>
      </div>

      {error ? (
        <div className="label" style={{ color: "var(--c-ff6b6b)", marginBottom: 12 }}>
          {error}
        </div>
      ) : null}

      {loading ? (
        <div className="label">Loading...</div>
      ) : history.length === 0 ? (
        <div className="label" style={{ opacity: 0.7 }}>
          No health metrics recorded yet
        </div>
      ) : (
        <>
          <div className="health-metrics-summary-cards">
            {(["weight", "body_fat_percent", "bmi", "muscle_mass"] as MetricKey[]).map(
              (k) => (
                <TrendCard
                  key={k}
                  title={metricLabel(k)}
                  values={chartData[k]}
                  color={metricColor(k)}
                  latestLabel="latest"
                />
              )
            )}
          </div>

          <div
            className="card"
            style={{
              padding: 0,
              overflow: "hidden",
              display: "flex",
              flexDirection: "column",
              flex: 1,
              minHeight: 300,
            }}
          >
            <div
              style={{
                padding: 12,
                borderBottom: "1px solid var(--c-2b2b2b)",
                display: "flex",
                justifyContent: "space-between",
                gap: 12,
              }}
            >
              <div>
                <div style={{ fontWeight: 700 }}>All Metrics</div>
                <div className="label" style={{ fontSize: 12, opacity: 0.7 }}>
                  Showing {history.length} entries
                </div>
              </div>
            </div>

            {/* Card layout for narrow screens */}
            <div className="health-metrics-table-cards" style={{ overflow: "auto", flex: 1 }}>
              {history
                .slice()
                .reverse()
                .map((e) => (
                  <div key={e.id} className="health-metrics-card-entry">
                    <div className="entry-date">
                      {new Date(e.measured_at).toLocaleString()}
                    </div>
                    <div className="health-metrics-card-grid">
                      {columns
                        .filter((c) => c.key !== "measured_at")
                        .map((c) => (
                          <div key={c.key} className="metric-item">
                            <span className="metric-label">{c.label}</span>
                            <span className="metric-value">{fmt(shown(c.key, (e as any)[c.key]))}</span>
                          </div>
                        ))}
                    </div>
                  </div>
                ))}
            </div>

            {/* Table layout for wide screens */}
            <div className="health-metrics-table-desktop" style={{ overflow: "auto", flex: 1 }}>
              <table style={{ width: "100%", borderCollapse: "collapse", fontSize: 12, minWidth: 900 }}>
                <thead>
                  <tr>
                    {columns.map((c, idx) => (
                      <th
                        key={c.key}
                        style={{
                          position: "sticky",
                          top: 0,
                          left: idx === 0 ? 0 : undefined,
                          background: "var(--color-surface)",
                          borderBottom: "1px solid var(--c-2b2b2b)",
                          textAlign: "left",
                          padding: "10px 12px",
                          whiteSpace: "normal",
                          minWidth: idx === 0 ? 140 : 100,
                          zIndex: idx === 0 ? 2 : 1,
                        }}
                      >
                        {c.label}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {history
                    .slice()
                    .reverse()
                    .map((e) => (
                      <tr key={e.id} style={{ borderBottom: "1px solid var(--c-1f1f1f)" }}>
                        {columns.map((c, idx) => (
                          <td
                            key={c.key}
                            style={{
                              padding: "10px 12px",
                              whiteSpace: "nowrap",
                              minWidth: idx === 0 ? 140 : 100,
                              position: idx === 0 ? "sticky" : undefined,
                              left: idx === 0 ? 0 : undefined,
                              background: idx === 0 ? "var(--color-surface)" : undefined,
                              zIndex: idx === 0 ? 1 : undefined,
                              opacity: c.key === "measured_at" ? 0.9 : 1,
                            }}
                          >
                            {c.key === "measured_at"
                              ? new Date(e.measured_at).toLocaleString()
                              : fmt(shown(c.key, (e as any)[c.key]))}
                          </td>
                        ))}
                      </tr>
                    ))}
                </tbody>
              </table>
            </div>
          </div>
        </>
      )}
    </div>
  );
}



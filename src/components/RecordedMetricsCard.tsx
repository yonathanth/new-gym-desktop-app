import { METRICS, setRecordedMetrics, useRecordedMetrics, type MetricKey } from "../utils/progressMetrics";

/**
 * Settings → Health metrics: the measurements this gym's scale records. The entry
 * form asks only for these, grouped, and progress shows them.
 */
export default function RecordedMetricsCard() {
  const recorded = useRecordedMetrics();
  const toggle = (key: MetricKey) =>
    setRecordedMetrics(recorded.includes(key) ? recorded.filter((k) => k !== key) : [...recorded, key]);
  return (
    <div
      style={{
        background: "var(--c-141417)",
        borderRadius: 10,
        padding: "20px 24px",
        border: "1px solid var(--c-27272e)",
        marginBottom: 18,
      }}
    >
      <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>Measurements your gym records</h4>
      <p style={{ margin: "4px 0 14px", fontSize: 13, color: "var(--c-94a3b8)", lineHeight: 1.45 }}>
        The measurement form asks only for these. Masses are entered in kilograms.
      </p>
      {(["Body", "Composition", "Metabolic"] as const).map((group) => (
        <div key={group} style={{ marginBottom: 10 }}>
          <div style={{ fontSize: 11.5, fontWeight: 700, color: "var(--c-64748b)", textTransform: "uppercase", letterSpacing: "0.06em", marginBottom: 6 }}>
            {group}
          </div>
          <div style={{ display: "flex", flexWrap: "wrap", gap: "6px 18px" }}>
            {METRICS.filter((m) => m.group === group).map((m) => (
              <label key={m.key} style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 13, color: "var(--c-e2e8f0)", cursor: "pointer" }}>
                <input
                  type="checkbox"
                  checked={recorded.includes(m.key)}
                  onChange={() => toggle(m.key)}
                  style={{ accentColor: "var(--c-ffffff)" }}
                />
                {m.label}
              </label>
            ))}
          </div>
        </div>
      ))}
    </div>
  );
}

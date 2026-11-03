import { useEffect, useState } from "react";
import type { HealthMetricHistoryDto } from "../api/tauri";
import { healthMetricGetHistory } from "../api/tauri";
import { METRICS, toDisplay, type MetricKey } from "../utils/progressMetrics";

/** Masses are stored in pounds and shown in kilograms. */
function kg(key: MetricKey, v: number | null | undefined) {
  const def = METRICS.find((m) => m.key === key);
  return def ? toDisplay(def, v) : v;
}

export default function HealthMetricsHistory({
  memberId,
  onClose,
}: {
  memberId: number;
  onClose: () => void;
}) {
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [history, setHistory] = useState<HealthMetricHistoryDto[]>([]);

  useEffect(() => {
    loadHistory();
  }, [memberId]);

  async function loadHistory() {
    setLoading(true);
    setError(null);
    try {
      const data = await healthMetricGetHistory({
        member_id: memberId,
        limit: 100,
        offset: 0,
      });
      setHistory(data);
    } catch (e: any) {
      console.error("Failed to load health metrics history", e);
      setError(e?.message || "Failed to load history");
    } finally {
      setLoading(false);
    }
  }

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal"
        onClick={(e) => e.stopPropagation()}
        style={{ maxHeight: "90vh", overflowY: "auto", maxWidth: "800px" }}
      >
        <h3 style={{ marginTop: 0 }}>Health Metrics History</h3>
        {error ? (
          <div className="label" style={{ color: "var(--c-ff6b6b)", marginBottom: 8 }}>
            {error}
          </div>
        ) : null}

        {loading ? (
          <div className="label">Loading history...</div>
        ) : history.length === 0 ? (
          <div className="label" style={{ opacity: 0.7 }}>
            No history available
          </div>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            {history.map((entry) => (
              <div
                key={entry.id}
                className="card"
                style={{ padding: 12, gap: 8 }}
              >
                <div
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    marginBottom: 8,
                  }}
                >
                  <div className="label" style={{ fontSize: 12, opacity: 0.7 }}>
                    {new Date(entry.measured_at).toLocaleString()}
                  </div>
                </div>
                <div
                  style={{
                    display: "grid",
                    gridTemplateColumns: "repeat(2, 1fr)",
                    gap: 8,
                    fontSize: 14,
                  }}
                >
                  {entry.weight != null && (
                    <div>
                      <span style={{ opacity: 0.7 }}>Weight: </span>
                      <strong>{kg("weight", entry.weight)} kg</strong>
                    </div>
                  )}
                  {entry.bmi != null && (
                    <div>
                      <span style={{ opacity: 0.7 }}>BMI: </span>
                      <strong>{entry.bmi}</strong>
                    </div>
                  )}
                  {entry.body_fat_percent != null && (
                    <div>
                      <span style={{ opacity: 0.7 }}>Body Fat: </span>
                      <strong>{entry.body_fat_percent}%</strong>
                    </div>
                  )}
                  {entry.muscle_mass != null && (
                    <div>
                      <span style={{ opacity: 0.7 }}>Muscle Mass: </span>
                      <strong>{kg("muscle_mass", entry.muscle_mass)} kg</strong>
                    </div>
                  )}
                  {entry.lean_body_mass != null && (
                    <div>
                      <span style={{ opacity: 0.7 }}>Lean Body Mass: </span>
                      <strong>{kg("lean_body_mass", entry.lean_body_mass)} kg</strong>
                    </div>
                  )}
                  {entry.bone_mass != null && (
                    <div>
                      <span style={{ opacity: 0.7 }}>Bone Mass: </span>
                      <strong>{kg("bone_mass", entry.bone_mass)} kg</strong>
                    </div>
                  )}
                  {entry.visceral_fat != null && (
                    <div>
                      <span style={{ opacity: 0.7 }}>Visceral Fat: </span>
                      <strong>{entry.visceral_fat}</strong>
                    </div>
                  )}
                  {entry.bmr != null && (
                    <div>
                      <span style={{ opacity: 0.7 }}>BMR: </span>
                      <strong>{entry.bmr} kcal</strong>
                    </div>
                  )}
                </div>
              </div>
            ))}
          </div>
        )}

        <div
          style={{
            marginTop: 16,
            display: "flex",
            justifyContent: "flex-end",
          }}
        >
          <button className="button ghost" onClick={onClose}>
            Close
          </button>
        </div>
      </div>
    </div>
  );
}







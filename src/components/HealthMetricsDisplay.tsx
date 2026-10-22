import { useEffect, useState } from "react";
import type { HealthMetricWithStatusDto } from "../api/tauri";
import { healthMetricGetLatest } from "../api/tauri";
import HealthMetricModal from "./HealthMetricModal";

function getStatusColor(status: string): string {
  switch (status) {
    case "LOW":
      return "var(--c-f39c12)"; // Yellow
    case "STANDARD":
      return "var(--c-27ae60)"; // Green
    case "HIGH":
      return "var(--c-f39c12)"; // Yellow
    case "EXCELLENT":
      return "var(--c-3498db)"; // Blue
    default:
      return "var(--c-95a5a6)"; // Gray for N/A
  }
}

function getStatusLabel(status: string): string {
  if (status === "N/A" || !status) return "N/A";
  return status;
}

interface MetricCardProps {
  label: string;
  value: string | number | null | undefined;
  unit?: string;
  status: string;
}

function MetricCard({ label, value, unit, status }: MetricCardProps) {
  const statusColor = getStatusColor(status);
  const displayValue = value != null ? `${value}${unit || ""}` : "—";
  const hasStatus = status && status !== "N/A";
  
  // Get background color for status badge
  const getStatusBgColor = (s: string): string => {
    switch (s) {
      case "LOW":
        return "rgba(243, 156, 18, 0.15)";
      case "STANDARD":
        return "rgba(39, 174, 96, 0.15)";
      case "HIGH":
        return "rgba(243, 156, 18, 0.15)";
      case "EXCELLENT":
        return "rgba(52, 152, 219, 0.15)";
      default:
        return "rgba(149, 165, 166, 0.1)";
    }
  };
  
  return (
    <div
      className="card"
      style={{
        padding: 12,
        display: "flex",
        flexDirection: "column",
        gap: 6,
        position: "relative",
      }}
    >
      <div className="label" style={{ fontSize: 12, opacity: 0.7 }}>
        {label}
      </div>
      <div style={{ fontSize: 18, fontWeight: 600 }}>
        {displayValue}
      </div>
      {hasStatus && (
        <div
          style={{
            fontSize: 10,
            color: statusColor,
            fontWeight: 600,
            padding: "4px 8px",
            borderRadius: 4,
            background: getStatusBgColor(status),
            border: `1px solid ${statusColor}`,
            display: "inline-block",
            alignSelf: "flex-start",
            marginTop: 2,
            textTransform: "uppercase",
            letterSpacing: 0.5,
          }}
        >
          {getStatusLabel(status)}
        </div>
      )}
      {!hasStatus && (
        <div
          style={{
            fontSize: 10,
            color: "var(--c-95a5a6)",
            opacity: 0.6,
            marginTop: 2,
          }}
        >
          No standard
        </div>
      )}
    </div>
  );
}

export default function HealthMetricsDisplay({
  memberId,
}: {
  memberId: number;
}) {
  const [error, setError] = useState<string | null>(null);
  const [latest, setLatest] = useState<HealthMetricWithStatusDto | null>(null);
  const [loading, setLoading] = useState(true);
  const [showModal, setShowModal] = useState(false);

  useEffect(() => {
    loadLatest();
  }, [memberId]);

  async function loadLatest() {
    setLoading(true);
    setError(null);
    try {
      const data = await healthMetricGetLatest(memberId);
      setLatest(data);
    } catch (e: any) {
      console.error("Failed to load health metrics", e);
      setError(e?.message || "Failed to load health metrics");
    } finally {
      setLoading(false);
    }
  }

  if (loading) {
    return (
      <div className="card" style={{ padding: 16 }}>
        <div className="label">Loading health metrics...</div>
      </div>
    );
  }

  if (error) {
    return (
      <div className="card" style={{ padding: 16 }}>
        <div className="label" style={{ color: "var(--c-ff6b6b)" }}>
          {error}
        </div>
      </div>
    );
  }

  return (
    <>
      {!latest ? (
        <div className="card" style={{ padding: 16 }}>
          <div className="label" style={{ marginBottom: 8 }}>
            No health metrics recorded yet
          </div>
          <button className="button" onClick={() => setShowModal(true)}>
            Add First Measurement
          </button>
        </div>
      ) : (
        <div className="card" style={{ padding: 16, gap: 16 }}>
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
            }}
          >
            <h4 style={{ margin: 0 }}>Health Metrics</h4>
            <div style={{ display: "flex", gap: 8 }}>
              <button
                className="button ghost"
                onClick={() => {
                  window.dispatchEvent(
                    new CustomEvent("app:navigate", {
                      detail: { route: "health_metrics_history", memberId },
                    })
                  );
                }}
              >
                History
              </button>
              <button className="button" onClick={() => setShowModal(true)}>
                Add Measurement
              </button>
            </div>
          </div>

          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(2, 1fr)",
              gap: 12,
            }}
          >
            <MetricCard
              label="Weight"
              value={latest.metric.weight}
              unit=" lbs"
              status="N/A"
            />
            <MetricCard
              label="BMI"
              value={latest.metric.bmi}
              status={latest.statuses.bmi || "N/A"}
            />
            <MetricCard
              label="Body Fat %"
              value={latest.metric.body_fat_percent}
              unit="%"
              status={latest.statuses.body_fat_percent || "N/A"}
            />
            <MetricCard
              label="Muscle Mass"
              value={latest.metric.muscle_mass}
              unit=" lbs"
              status={latest.statuses.muscle_mass || "N/A"}
            />
            <MetricCard
              label="Lean Body Mass"
              value={latest.metric.lean_body_mass}
              unit=" lbs"
              status={latest.statuses.lean_body_mass || "N/A"}
            />
            <MetricCard
              label="Bone Mass"
              value={latest.metric.bone_mass}
              unit=" lbs"
              status={latest.statuses.bone_mass || "N/A"}
            />
            <MetricCard
              label="Skeletal Muscle Mass"
              value={latest.metric.skeletal_muscle_mass}
              unit=" lbs"
              status={latest.statuses.skeletal_muscle_mass || "N/A"}
            />
            <MetricCard
              label="Visceral Fat"
              value={latest.metric.visceral_fat}
              status={latest.statuses.visceral_fat || "N/A"}
            />
            <MetricCard
              label="Subcutaneous Fat %"
              value={latest.metric.subcutaneous_fat_percent}
              unit="%"
              status={latest.statuses.subcutaneous_fat_percent || "N/A"}
            />
            <MetricCard
              label="Protein %"
              value={latest.metric.protein_percent}
              unit="%"
              status={latest.statuses.protein_percent || "N/A"}
            />
            <MetricCard
              label="BMR"
              value={latest.metric.bmr}
              unit=" kcal"
              status="N/A"
            />
            <MetricCard
              label="Body Age"
              value={latest.metric.body_age}
              status="N/A"
            />
            {latest.metric.body_type && (
              <MetricCard
                label="Body Type"
                value={latest.metric.body_type}
                status="N/A"
              />
            )}
            {latest.metric.heart_rate && (
              <MetricCard
                label="Heart Rate"
                value={latest.metric.heart_rate}
                unit=" bpm"
                status={latest.statuses.heart_rate || "N/A"}
              />
            )}
          </div>

          {latest.metric.measured_at && (
            <div className="label" style={{ fontSize: 12, opacity: 0.7 }}>
              Last measured: {new Date(latest.metric.measured_at).toLocaleString()}
            </div>
          )}
        </div>
      )}

      <HealthMetricModal
        open={showModal}
        onClose={() => setShowModal(false)}
        memberId={memberId}
        onSaved={() => {
          loadLatest();
          setShowModal(false);
        }}
      />
    </>
  );
}


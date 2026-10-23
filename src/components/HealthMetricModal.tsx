import { useEffect, useState } from "react";
import type {
  HealthMetricHistoryDto,
  CreateHealthMetricInput,
} from "../api/tauri";
import { healthMetricCreate, healthMetricGetHistory, smsSendMeasurementProgress } from "../api/tauri";
import { useSmsOptions } from "../hooks/useSmsOptions";

export default function HealthMetricModal({
  open,
  onClose,
  memberId,
  initial,
  onSaved,
}: {
  open: boolean;
  onClose: () => void;
  memberId: number;
  initial?: HealthMetricHistoryDto | null;
  onSaved?: () => void;
}) {
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [hasPriorHistory, setHasPriorHistory] = useState(false);
  const smsOptions = useSmsOptions(open);
  const [sendProgressSms, setSendProgressSms] = useState(false);
  // Settings → SMS decides whether the box shows; when it does, it starts ticked.
  useEffect(() => {
    if (open) setSendProgressSms(smsOptions.progress);
  }, [open, smsOptions.progress]);

  // Core metrics
  const [weight, setWeight] = useState<string>("");
  const [bmi, setBmi] = useState<string>("");
  const [bodyFatPercent, setBodyFatPercent] = useState<string>("");
  const [heartRate, setHeartRate] = useState<string>("");
  
  // Body composition
  const [muscleMass, setMuscleMass] = useState<string>("");
  const [leanBodyMass, setLeanBodyMass] = useState<string>("");
  const [boneMass, setBoneMass] = useState<string>("");
  const [skeletalMuscleMass, setSkeletalMuscleMass] = useState<string>("");
  const [visceralFat, setVisceralFat] = useState<string>("");
  const [subcutaneousFatPercent, setSubcutaneousFatPercent] = useState<string>("");
  const [proteinPercent, setProteinPercent] = useState<string>("");
  
  // Metabolic and other
  const [bmr, setBmr] = useState<string>("");
  const [bodyAge, setBodyAge] = useState<string>("");
  const [bodyType, setBodyType] = useState<string>("");
  const [measuredAt, setMeasuredAt] = useState<string>("");

  useEffect(() => {
    if (!open) return;
    if (!initial) {
      healthMetricGetHistory({ member_id: memberId, limit: 1, offset: 0 })
        .then((h) => setHasPriorHistory(h.length > 0))
        .catch(() => setHasPriorHistory(false));
    }
    if (initial) {
      setWeight(initial.weight?.toString() ?? "");
      setBmi(initial.bmi?.toString() ?? "");
      setBodyFatPercent(initial.body_fat_percent?.toString() ?? "");
      setHeartRate(initial.heart_rate?.toString() ?? "");
      setMuscleMass(initial.muscle_mass?.toString() ?? "");
      setLeanBodyMass(initial.lean_body_mass?.toString() ?? "");
      setBoneMass(initial.bone_mass?.toString() ?? "");
      setSkeletalMuscleMass(initial.skeletal_muscle_mass?.toString() ?? "");
      setVisceralFat(initial.visceral_fat?.toString() ?? "");
      setSubcutaneousFatPercent(initial.subcutaneous_fat_percent?.toString() ?? "");
      setProteinPercent(initial.protein_percent?.toString() ?? "");
      setBmr(initial.bmr?.toString() ?? "");
      setBodyAge(initial.body_age?.toString() ?? "");
      setBodyType(initial.body_type ?? "");
      const measuredDate = initial.measured_at 
        ? new Date(initial.measured_at).toISOString().slice(0, 16)
        : "";
      setMeasuredAt(measuredDate);
    } else {
      // Reset all fields
      setWeight("");
      setBmi("");
      setBodyFatPercent("");
      setHeartRate("");
      setMuscleMass("");
      setLeanBodyMass("");
      setBoneMass("");
      setSkeletalMuscleMass("");
      setVisceralFat("");
      setSubcutaneousFatPercent("");
      setProteinPercent("");
      setBmr("");
      setBodyAge("");
      setBodyType("");
      setMeasuredAt("");
    }
    setError(null);
  }, [open, initial]);

  function hasAtLeastOneMeasurement(): boolean {
    const fields = [weight, bmi, bodyFatPercent, muscleMass];
    return fields.some((v) => v.trim() !== "");
  }

  async function handleSave() {
    setSaving(true);
    setError(null);

    if (!hasAtLeastOneMeasurement()) {
      setError("Please enter at least one measurement (weight, BMI, body fat %, or muscle mass).");
      setSaving(false);
      return;
    }

    try {
      const input: CreateHealthMetricInput = {
        member_id: memberId,
        measured_at: measuredAt ? new Date(measuredAt).toISOString() : null,
        weight: weight ? parseFloat(weight) : null,
        bmi: bmi ? parseFloat(bmi) : null,
        body_fat_percent: bodyFatPercent ? parseFloat(bodyFatPercent) : null,
        heart_rate: heartRate ? parseInt(heartRate, 10) : null,
        muscle_mass: muscleMass ? parseFloat(muscleMass) : null,
        lean_body_mass: leanBodyMass ? parseFloat(leanBodyMass) : null,
        bone_mass: boneMass ? parseFloat(boneMass) : null,
        skeletal_muscle_mass: skeletalMuscleMass ? parseFloat(skeletalMuscleMass) : null,
        visceral_fat: visceralFat ? parseInt(visceralFat, 10) : null,
        subcutaneous_fat_percent: subcutaneousFatPercent ? parseFloat(subcutaneousFatPercent) : null,
        protein_percent: proteinPercent ? parseFloat(proteinPercent) : null,
        bmr: bmr ? parseInt(bmr, 10) : null,
        body_age: bodyAge ? parseInt(bodyAge, 10) : null,
        body_type: bodyType || null,
      };

      await healthMetricCreate(input);
      if (!initial && hasPriorHistory && smsOptions.progress && sendProgressSms) {
        try {
          await smsSendMeasurementProgress(memberId);
        } catch (e: unknown) {
          const err = e as { message?: string; data?: unknown };
          const msg = err?.message ?? (typeof err?.data === "string" ? err.data : JSON.stringify(err?.data ?? e));
          console.error("[SMS] Measurement progress send failed:", msg, "raw:", e);
        }
      }
      onSaved?.();
      onClose();
    } catch (e: any) {
      console.error("Failed to save health metric", e);
      setError(e?.message || "Failed to save health metric");
    } finally {
      setSaving(false);
    }
  }

  if (!open) return null;

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal"
        onClick={(e) => e.stopPropagation()}
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 12,
          padding: 24,
          maxWidth: 560,
          maxHeight: "90vh",
          overflowY: "auto",
          boxShadow: "0 16px 40px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
        }}
      >
        <h3 style={{ margin: "0 0 16px", fontSize: 17, fontWeight: 700, color: "var(--c-ffffff)" }}>
          Health Metrics {initial ? "Edit" : "Entry"}
        </h3>
        {error ? (
          <div style={{ color: "var(--c-f87171)", fontSize: 13, marginBottom: 12, padding: "8px 12px", background: "rgba(239, 68, 68, 0.1)", borderRadius: 6, border: "1px solid rgba(239, 68, 68, 0.3)" }}>
            {error}
          </div>
        ) : null}

        <label className="label">Date & Time (Optional)</label>
        <input
          className="input"
          type="datetime-local"
          value={measuredAt}
          onChange={(e) => setMeasuredAt(e.target.value)}
          style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
        />

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10, marginTop: 14 }}>
          <div>
            <label className="label">Weight (lbs)</label>
            <input
              className="input"
              type="number"
              step="0.1"
              value={weight}
              onChange={(e) => setWeight(e.target.value)}
              placeholder="e.g. 150.5"
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
            />
          </div>
          <div>
            <label className="label">BMI</label>
            <input
              className="input"
              type="number"
              step="0.1"
              value={bmi}
              onChange={(e) => setBmi(e.target.value)}
              placeholder="e.g. 22.5"
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
            />
          </div>
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
          <div>
            <label className="label">Body Fat %</label>
            <input
              className="input"
              type="number"
              step="0.1"
              value={bodyFatPercent}
              onChange={(e) => setBodyFatPercent(e.target.value)}
              placeholder="e.g. 16.3"
            />
          </div>
          <div>
            <label className="label">Heart Rate (bpm)</label>
            <input
              className="input"
              type="number"
              value={heartRate}
              onChange={(e) => setHeartRate(e.target.value)}
              placeholder="e.g. 72"
            />
          </div>
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
          <div>
            <label className="label">Muscle Mass (lbs)</label>
            <input
              className="input"
              type="number"
              step="0.1"
              value={muscleMass}
              onChange={(e) => setMuscleMass(e.target.value)}
              placeholder="e.g. 109.5"
            />
          </div>
          <div>
            <label className="label">Lean Body Mass (lbs)</label>
            <input
              className="input"
              type="number"
              step="0.1"
              value={leanBodyMass}
              onChange={(e) => setLeanBodyMass(e.target.value)}
              placeholder="e.g. 127.4"
            />
          </div>
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
          <div>
            <label className="label">Bone Mass (lbs)</label>
            <input
              className="input"
              type="number"
              step="0.1"
              value={boneMass}
              onChange={(e) => setBoneMass(e.target.value)}
              placeholder="e.g. 6.3"
            />
          </div>
          <div>
            <label className="label">Skeletal Muscle Mass (lbs)</label>
            <input
              className="input"
              type="number"
              step="0.1"
              value={skeletalMuscleMass}
              onChange={(e) => setSkeletalMuscleMass(e.target.value)}
              placeholder="e.g. 66.1"
            />
          </div>
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
          <div>
            <label className="label">Visceral Fat</label>
            <input
              className="input"
              type="number"
              value={visceralFat}
              onChange={(e) => setVisceralFat(e.target.value)}
              placeholder="e.g. 11"
            />
          </div>
          <div>
            <label className="label">Subcutaneous Fat %</label>
            <input
              className="input"
              type="number"
              step="0.1"
              value={subcutaneousFatPercent}
              onChange={(e) => setSubcutaneousFatPercent(e.target.value)}
              placeholder="e.g. 21.6"
            />
          </div>
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
          <div>
            <label className="label">Protein %</label>
            <input
              className="input"
              type="number"
              step="0.1"
              value={proteinPercent}
              onChange={(e) => setProteinPercent(e.target.value)}
              placeholder="e.g. 15.7"
            />
          </div>
          <div>
            <label className="label">BMR (kcal)</label>
            <input
              className="input"
              type="number"
              value={bmr}
              onChange={(e) => setBmr(e.target.value)}
              placeholder="e.g. 1442"
            />
          </div>
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
          <div>
            <label className="label">Body Age</label>
            <input
              className="input"
              type="number"
              value={bodyAge}
              onChange={(e) => setBodyAge(e.target.value)}
              placeholder="e.g. 37"
            />
          </div>
          <div>
            <label className="label">Body Type</label>
            <input
              className="input"
              type="text"
              value={bodyType}
              onChange={(e) => setBodyType(e.target.value)}
              placeholder="e.g. Average"
            />
          </div>
        </div>

        {!initial && hasPriorHistory && smsOptions.progress && (
          <div style={{ marginTop: 12, display: "flex", alignItems: "center", gap: 8 }}>
            <input
              id="send-progress-sms"
              type="checkbox"
              checked={sendProgressSms}
              onChange={(e) => setSendProgressSms(e.target.checked)}
              style={{ cursor: "pointer" }}
            />
            <label htmlFor="send-progress-sms" className="label" style={{ margin: 0, cursor: "pointer" }}>
              Send progress SMS (what changed since the previous measurement)
            </label>
          </div>
        )}
        <div style={{ marginTop: 16, display: "flex", gap: 8, justifyContent: "flex-end" }}>
          <button className="button ghost" onClick={onClose} disabled={saving}>
            Cancel
          </button>
          <button className="button" onClick={handleSave} disabled={saving}>
            {saving ? "Saving..." : "Save"}
          </button>
        </div>
      </div>
    </div>
  );
}


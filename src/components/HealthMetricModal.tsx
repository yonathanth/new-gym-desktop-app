import { useEffect, useState } from "react";
import type {
  HealthMetricHistoryDto,
  CreateHealthMetricInput,
} from "../api/tauri";
import { healthMetricCreate, healthMetricGetHistory, smsSendMeasurementProgress } from "../api/tauri";
import { useSmsOptions } from "../hooks/useSmsOptions";
import { fromInput, METRICS, toDisplay, useRecordedMetrics, type MetricGroup, type MetricKey } from "../utils/progressMetrics";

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

  const recorded = useRecordedMetrics();
  // One text box per measurement, as typed (kilograms for masses).
  const [values, setValues] = useState<Partial<Record<MetricKey, string>>>({});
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
      const next: Partial<Record<MetricKey, string>> = {};
      for (const def of METRICS) {
        const shown = toDisplay(def, initial[def.key] as number | null | undefined);
        next[def.key] = shown == null ? "" : String(shown);
      }
      setValues(next);
      setBodyType(initial.body_type ?? "");
      setMeasuredAt(initial.measured_at ? new Date(initial.measured_at).toISOString().slice(0, 16) : "");
    } else {
      setValues({});
      setBodyType("");
      setMeasuredAt("");
    }
    setError(null);
  }, [open, initial]);

  // The gym's measurements, plus any that already hold a value when editing.
  const shown = METRICS.filter((m) => recorded.includes(m.key) || (values[m.key] ?? "").trim() !== "");
  const groups = (["Body", "Composition", "Metabolic"] as MetricGroup[])
    .map((g) => ({ group: g, metrics: shown.filter((m) => m.group === g) }))
    .filter((g) => g.metrics.length > 0);

  async function handleSave() {
    setSaving(true);
    setError(null);

    const stored = Object.fromEntries(METRICS.map((def) => [def.key, fromInput(def, values[def.key] ?? "")])) as Record<
      MetricKey,
      number | null
    >;
    if (Object.values(stored).every((v) => v == null)) {
      setError("Enter at least one measurement.");
      setSaving(false);
      return;
    }

    try {
      const input: CreateHealthMetricInput = {
        member_id: memberId,
        measured_at: measuredAt ? new Date(measuredAt).toISOString() : null,
        ...stored,
        body_type: bodyType.trim() || null,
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
          {initial ? "Edit measurement" : "New measurement"}
        </h3>
        {error ? (
          <div style={{ color: "var(--c-f87171)", fontSize: 13, marginBottom: 12, padding: "8px 12px", background: "rgba(239, 68, 68, 0.1)", borderRadius: 6, border: "1px solid rgba(239, 68, 68, 0.3)" }}>
            {error}
          </div>
        ) : null}

        <label className="label">Date &amp; time (optional, now if empty)</label>
        <input
          className="input"
          type="datetime-local"
          value={measuredAt}
          onChange={(e) => setMeasuredAt(e.target.value)}
          style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
        />

        {groups.map(({ group, metrics }) => (
          <fieldset key={group} style={{ border: "none", padding: 0, margin: "16px 0 0" }}>
            <legend style={{ fontSize: 12, fontWeight: 700, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.06em", marginBottom: 8 }}>
              {group}
            </legend>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
              {metrics.map((def) => (
                <div key={def.key}>
                  <label className="label" htmlFor={`metric-${def.key}`}>
                    {def.label}
                    {def.unit ? ` (${def.unit})` : ""}
                  </label>
                  <input
                    id={`metric-${def.key}`}
                    className="input"
                    type="number"
                    step={def.integer ? "1" : "0.1"}
                    value={values[def.key] ?? ""}
                    onChange={(e) => setValues((v) => ({ ...v, [def.key]: e.target.value }))}
                    placeholder={`e.g. ${def.example}`}
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  />
                </div>
              ))}
              {group === "Metabolic" && (
                <div>
                  <label className="label" htmlFor="metric-body-type">Body type</label>
                  <input
                    id="metric-body-type"
                    className="input"
                    type="text"
                    value={bodyType}
                    onChange={(e) => setBodyType(e.target.value)}
                    placeholder="e.g. Average"
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  />
                </div>
              )}
            </div>
          </fieldset>
        ))}
        {groups.length === 0 && (
          <p className="label" style={{ marginTop: 14 }}>
            No measurements are chosen. Pick the ones your gym records in Settings → Health metrics.
          </p>
        )}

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


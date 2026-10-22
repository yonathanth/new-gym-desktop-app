import { useEffect, useState } from "react";
import { planChangePolicyGet, planChangePolicySet, type DowngradeMode } from "../api/tauri";

const OPTIONS: { value: DowngradeMode; label: string }[] = [
  { value: "off", label: "Not allowed: switch at renewal instead" },
  { value: "days", label: "Allowed: leftover credit becomes extra days" },
  { value: "refund", label: "Allowed: leftover credit is refunded" },
  { value: "choice", label: "Allowed: member chooses days or refund" },
];

/**
 * Whether a member may move to a cheaper plan part way through a period, and how
 * the credit left over is settled. Upgrades are always allowed. Admins only.
 */
export default function PlanChangePolicyCard({ onShowToast }: { onShowToast: (msg: string) => void }) {
  const [mode, setMode] = useState<DowngradeMode | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    planChangePolicyGet()
      .then(setMode)
      .catch(() => setMode("off"));
  }, []);

  const change = async (next: DowngradeMode) => {
    setSaving(true);
    setError(null);
    try {
      setMode(await planChangePolicySet(next));
      onShowToast("Plan change setting saved");
    } catch (e: any) {
      setError(e?.message || "Could not save");
    } finally {
      setSaving(false);
    }
  };

  return (
    <div
      style={{
        background: "var(--c-141417)",
        borderRadius: 10,
        padding: "20px 24px",
        border: "1px solid var(--c-27272e)",
        boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
      }}
    >
      <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>
        Moving to a cheaper plan mid-period
      </h4>
      <p style={{ margin: "4px 0 12px", fontSize: 13, color: "var(--c-94a3b8)", lineHeight: 1.4, maxWidth: 560 }}>
        When a member changes plan, the unused part of what they paid becomes credit toward the new
        plan. Upgrades always pay the difference. This decides what happens when the credit is more
        than the new plan costs.
      </p>
      <select
        className="select"
        value={mode ?? "off"}
        disabled={mode == null || saving}
        onChange={(e) => change(e.target.value as DowngradeMode)}
        style={{ maxWidth: 420, background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
      >
        {OPTIONS.map((o) => (
          <option key={o.value} value={o.value}>
            {o.label}
          </option>
        ))}
      </select>
      {error && <div style={{ color: "var(--c-f87171)", fontSize: 13, marginTop: 8 }}>{error}</div>}
    </div>
  );
}

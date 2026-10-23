import { useEffect, useState } from "react";
import {
  payrollRuleDelete,
  payrollRuleSave,
  payrollServiceShares,
  staffList,
  type CommissionRule,
  type CommissionTarget,
  type StaffDto,
} from "../api/tauri";
import { useAuth } from "../AuthContext";
import { UI } from "./ui/PageKit";
import { errorText, rateText } from "../utils/payroll";

/**
 * Staff who get a share of every payment for this plan, add-on or drop-in. Saved as
 * soon as it is added or removed, apart from the rest of the form. Managers only, and
 * only once the item exists.
 */
export default function RevenueShareEditor({ kind, targetId }: { kind: CommissionTarget; targetId: number }) {
  const { isManager } = useAuth();
  const [shares, setShares] = useState<CommissionRule[]>([]);
  const [staff, setStaff] = useState<StaffDto[]>([]);
  const [staffId, setStaffId] = useState("");
  const [rateType, setRateType] = useState<"percent" | "fixed">("percent");
  const [rate, setRate] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [version, setVersion] = useState(0);

  useEffect(() => {
    if (!isManager) return;
    let cancelled = false;
    payrollServiceShares(kind, targetId)
      .then((s) => !cancelled && setShares(s))
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [isManager, kind, targetId, version]);

  useEffect(() => {
    if (!isManager) return;
    staffList({ limit: 500 })
      .then(setStaff)
      .catch(() => undefined);
  }, [isManager]);

  if (!isManager) return null;

  const run = async (work: () => Promise<unknown>) => {
    setError(null);
    setBusy(true);
    try {
      await work();
      setVersion((v) => v + 1);
    } catch (e) {
      setError(errorText(e, "Could not save"));
    } finally {
      setBusy(false);
    }
  };

  const nameOf = (id: number) => staff.find((s) => s.id === id)?.full_name ?? `Staff #${id}`;

  return (
    <div
      style={{
        display: "grid",
        gap: 8,
        background: UI.surfaceDeep,
        border: `1px solid ${UI.border}`,
        borderRadius: 10,
        padding: 12,
      }}
    >
      <div>
        <div style={{ fontSize: 13, fontWeight: 600, color: UI.text }}>Revenue share</div>
        <div style={{ fontSize: 11.5, color: UI.faint }}>
          Optional. Staff here earn a share of every payment for it, on their payroll. Saved right away.
        </div>
      </div>
      {error && <div style={{ fontSize: 12, color: "var(--c-fca5a5)" }}>{error}</div>}
      {shares.map((r) => (
        <div key={r.id} style={{ display: "flex", alignItems: "center", gap: 10, fontSize: 13 }}>
          <span style={{ flex: 1, color: UI.text2 }}>{nameOf(r.staff_id)}</span>
          <span style={{ fontFamily: "monospace", color: UI.green }}>{rateText(r)}</span>
          <button
            type="button"
            className="button ghost"
            disabled={busy}
            style={{ fontSize: 12, padding: "3px 9px", color: UI.red }}
            onClick={() => run(() => payrollRuleDelete(r.id))}
          >
            Remove
          </button>
        </div>
      ))}
      <div style={{ display: "grid", gridTemplateColumns: "1.4fr 1fr 0.8fr auto", gap: 6 }}>
        <select className="input" value={staffId} onChange={(e) => setStaffId(e.target.value)}>
          <option value="">Staff member…</option>
          {staff.map((s) => (
            <option key={s.id} value={s.id}>
              {s.full_name}
            </option>
          ))}
        </select>
        <select className="input" value={rateType} onChange={(e) => setRateType(e.target.value as "percent" | "fixed")}>
          <option value="percent">% of payment</option>
          <option value="fixed">ETB per payment</option>
        </select>
        <input
          className="input"
          type="number"
          min={0}
          max={rateType === "percent" ? 100 : undefined}
          placeholder={rateType === "percent" ? "%" : "ETB"}
          value={rate}
          onChange={(e) => setRate(e.target.value)}
        />
        <button
          type="button"
          className="button"
          disabled={busy || !staffId || rate === ""}
          style={{ fontSize: 12.5, padding: "6px 12px" }}
          onClick={() =>
            run(async () => {
              await payrollRuleSave({
                id: 0,
                staff_id: Number(staffId),
                scope: "service",
                target_kind: kind,
                target_id: targetId,
                rate_type: rateType,
                rate: Number(rate),
                active: true,
                description: "",
              });
              setStaffId("");
              setRate("");
            })
          }
        >
          Add
        </button>
      </div>
    </div>
  );
}

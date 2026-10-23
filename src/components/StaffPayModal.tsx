import { useEffect, useState } from "react";
import {
  payrollProfileSave,
  payrollRuleDelete,
  payrollRuleSave,
  payrollStaffGet,
  type CommissionRule,
  type CommissionScope,
  type CommissionTarget,
  type PayProfile,
  type StaffDto,
  type StaffPay,
} from "../api/tauri";
import { ModalShell, UI } from "./ui/PageKit";
import PayoutRow from "./PayoutRow";
import { useServiceTargets, type Targets } from "../hooks/useServiceTargets";
import { errorText, rateText, SCOPES, TARGET_LABEL, WEEKDAYS } from "../utils/payroll";

function today(): string {
  const d = new Date();
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

const SECTION = { display: "grid", gap: 10, padding: "14px 0", borderTop: `1px solid ${UI.rowBorder}` } as const;
const LABEL = { fontSize: 12, color: UI.muted, display: "grid", gap: 5 } as const;
const H = { margin: 0, fontSize: 14, fontWeight: 700, color: UI.text } as const;

/**
 * How one member of staff is paid: a base per pay period, revenue shares on top, and
 * each period's payout. Payouts are calculated here and approved on the website.
 */
export default function StaffPayModal({ staff, onClose }: { staff: StaffDto; onClose: () => void }) {
  const [data, setData] = useState<StaffPay | null>(null);
  const [profile, setProfile] = useState<PayProfile | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [version, setVersion] = useState(0);
  const targets = useServiceTargets();

  useEffect(() => {
    let cancelled = false;
    payrollStaffGet(staff.id)
      .then((d) => {
        if (cancelled) return;
        setData(d);
        setProfile(
          d.profile ?? {
            staff_id: staff.id,
            base_type: "monthly",
            base_amount: 0,
            cycle: "monthly",
            cycle_days: 30,
            cycle_start: today(),
            deduct_absence: false,
            work_days: [1, 2, 3, 4, 5, 6],
            active: true,
          }
        );
      })
      .catch((e) => !cancelled && setError(errorText(e, "Could not load pay")));
    return () => {
      cancelled = true;
    };
  }, [staff.id, version]);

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

  const set = <K extends keyof PayProfile>(k: K, v: PayProfile[K]) => setProfile((p) => (p ? { ...p, [k]: v } : p));

  return (
    <ModalShell
      title={`Pay · ${staff.full_name}`}
      sub="Calculated here from attendance and payments; approved and marked paid on the website."
      onClose={onClose}
      width={680}
    >
      {error && <div style={{ fontSize: 12.5, color: "var(--c-fca5a5)", marginBottom: 8 }}>{error}</div>}
      {!data || !profile ? (
        <div style={{ color: UI.muted, fontSize: 13, padding: 12 }}>{error ? "" : "Loading…"}</div>
      ) : (
        <div style={{ display: "grid" }}>
          {/* Pay setup */}
          <div style={{ ...SECTION, borderTop: "none", paddingTop: 0 }}>
            <h4 style={H}>Pay setup</h4>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
              <label style={LABEL}>
                Base pay
                <select
                  className="input"
                  value={profile.base_type}
                  onChange={(e) => set("base_type", e.target.value as PayProfile["base_type"])}
                >
                  <option value="monthly">Fixed amount per pay period</option>
                  <option value="daily">Daily rate, per day checked in</option>
                  <option value="none">No base (revenue shares only)</option>
                </select>
              </label>
              {profile.base_type !== "none" && (
                <label style={LABEL}>
                  {profile.base_type === "daily" ? "Amount per day (ETB)" : "Amount per period (ETB)"}
                  <input
                    className="input"
                    type="number"
                    min={0}
                    value={profile.base_amount}
                    onChange={(e) => set("base_amount", Number(e.target.value))}
                  />
                </label>
              )}
              <label style={LABEL}>
                Pay cycle
                <select
                  className="input"
                  value={profile.cycle}
                  onChange={(e) => set("cycle", e.target.value as PayProfile["cycle"])}
                >
                  <option value="monthly">Monthly, on the start day</option>
                  <option value="days">Every N days</option>
                </select>
              </label>
              {profile.cycle === "days" && (
                <label style={LABEL}>
                  Days per cycle (7–62)
                  <input
                    className="input"
                    type="number"
                    min={7}
                    max={62}
                    value={profile.cycle_days}
                    onChange={(e) => set("cycle_days", Number(e.target.value))}
                  />
                </label>
              )}
              <label style={LABEL}>
                First period starts
                <input
                  className="input"
                  type="date"
                  value={profile.cycle_start}
                  onChange={(e) => set("cycle_start", e.target.value)}
                />
              </label>
            </div>

            {profile.base_type === "monthly" && (
              <label style={{ display: "flex", gap: 8, alignItems: "center", fontSize: 13, color: UI.text3 }}>
                <input
                  type="checkbox"
                  checked={profile.deduct_absence}
                  onChange={(e) => set("deduct_absence", e.target.checked)}
                />
                Deduct work days they did not check in
              </label>
            )}
            {(profile.deduct_absence && profile.base_type === "monthly") || profile.base_type === "daily" ? (
              <div style={LABEL}>
                Work days
                <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                  {WEEKDAYS.map((d) => {
                    const on = profile.work_days.includes(d.n);
                    return (
                      <button
                        key={d.n}
                        type="button"
                        className={on ? "button" : "button ghost"}
                        style={{ fontSize: 12, padding: "4px 10px" }}
                        onClick={() =>
                          set(
                            "work_days",
                            on ? profile.work_days.filter((n) => n !== d.n) : [...profile.work_days, d.n].sort()
                          )
                        }
                      >
                        {d.label}
                      </button>
                    );
                  })}
                </div>
              </div>
            ) : null}

            <div style={{ display: "flex", gap: 10, alignItems: "center" }}>
              <label style={{ display: "flex", gap: 8, alignItems: "center", fontSize: 13, color: UI.text3, flex: 1 }}>
                <input type="checkbox" checked={profile.active} onChange={(e) => set("active", e.target.checked)} />
                On payroll
              </label>
              <button className="button" disabled={busy} onClick={() => run(() => payrollProfileSave(profile))}>
                {busy ? "Saving…" : data.profile ? "Save pay setup" : "Put on payroll"}
              </button>
            </div>
          </div>

          {/* Revenue shares */}
          <div style={SECTION}>
            <h4 style={H}>Revenue shares</h4>
            <p style={{ margin: 0, fontSize: 12, color: UI.muted }}>
              Counted when the member pays, for whoever was assigned at that moment. Refunded and cancelled payments are
              left out.
            </p>
            {data.rules.length === 0 ? (
              <div style={{ fontSize: 12.5, color: UI.faint }}>No revenue shares.</div>
            ) : (
              data.rules.map((r) => (
                <div key={r.id} style={{ display: "flex", alignItems: "center", gap: 10, fontSize: 13 }}>
                  <span style={{ flex: 1, color: UI.text2 }}>{r.description}</span>
                  <span style={{ fontFamily: "monospace", color: UI.green }}>{rateText(r)}</span>
                  <button
                    className="button ghost"
                    disabled={busy}
                    style={{ fontSize: 12, padding: "3px 9px", color: UI.red }}
                    onClick={() => run(() => payrollRuleDelete(r.id))}
                  >
                    Remove
                  </button>
                </div>
              ))
            )}
            <RuleForm staffId={staff.id} targets={targets} busy={busy} onAdd={(rule) => run(() => payrollRuleSave(rule))} />
          </div>

          {/* Payouts */}
          <div style={SECTION}>
            <h4 style={H}>Payouts</h4>
            {data.payouts.length === 0 ? (
              <div style={{ fontSize: 12.5, color: UI.faint }}>
                {data.profile ? "No pay periods yet." : "Put them on payroll to start calculating payouts."}
              </div>
            ) : (
              <div>
                {data.payouts.map((p) => (
                  <PayoutRow key={p.id} payout={p} />
                ))}
              </div>
            )}
          </div>
        </div>
      )}
    </ModalShell>
  );
}

function RuleForm({
  staffId,
  targets,
  busy,
  onAdd,
}: {
  staffId: number;
  targets: Targets;
  busy: boolean;
  onAdd: (rule: CommissionRule) => void;
}) {
  const [scope, setScope] = useState<CommissionScope>("assigned_members");
  const [kind, setKind] = useState<CommissionTarget>("plan");
  const [targetId, setTargetId] = useState<string>("");
  const [rateType, setRateType] = useState<"percent" | "fixed">("percent");
  const [rate, setRate] = useState("");

  const meta = SCOPES.find((s) => s.value === scope)!;
  const targetKind = meta.target ?? kind;
  const options = targets[targetKind];
  const needsTarget = scope === "service";
  const ready = rate !== "" && Number(rate) >= 0 && (!needsTarget || targetId !== "");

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
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
        <label style={LABEL}>
          Share of
          <select
            className="input"
            value={scope}
            onChange={(e) => {
              setScope(e.target.value as CommissionScope);
              setTargetId("");
            }}
          >
            {SCOPES.map((s) => (
              <option key={s.value} value={s.value}>
                {s.label}
              </option>
            ))}
          </select>
        </label>
        {needsTarget ? (
          <div style={{ display: "grid", gridTemplateColumns: "auto 1fr", gap: 6, alignItems: "end" }}>
            <label style={LABEL}>
              Kind
              <select
                className="input"
                value={kind}
                onChange={(e) => {
                  setKind(e.target.value as CommissionTarget);
                  setTargetId("");
                }}
              >
                {(Object.keys(TARGET_LABEL) as CommissionTarget[]).map((k) => (
                  <option key={k} value={k}>
                    {TARGET_LABEL[k]}
                  </option>
                ))}
              </select>
            </label>
            <label style={LABEL}>
              Which
              <select className="input" value={targetId} onChange={(e) => setTargetId(e.target.value)}>
                <option value="">Choose…</option>
                {options.map((o) => (
                  <option key={o.id} value={o.id}>
                    {o.name}
                  </option>
                ))}
              </select>
            </label>
          </div>
        ) : (
          <label style={LABEL}>
            For
            <select className="input" value={targetId} onChange={(e) => setTargetId(e.target.value)}>
              <option value="">Every {TARGET_LABEL[targetKind].toLowerCase()}</option>
              {options.map((o) => (
                <option key={o.id} value={o.id}>
                  Only {o.name}
                </option>
              ))}
            </select>
          </label>
        )}
        <label style={LABEL}>
          Rate
          <select className="input" value={rateType} onChange={(e) => setRateType(e.target.value as "percent" | "fixed")}>
            <option value="percent">Percentage of the payment</option>
            <option value="fixed">Fixed amount per payment</option>
          </select>
        </label>
        <label style={LABEL}>
          {rateType === "percent" ? "Percent (0–100)" : "Amount (ETB)"}
          <input
            className="input"
            type="number"
            min={0}
            max={rateType === "percent" ? 100 : undefined}
            value={rate}
            onChange={(e) => setRate(e.target.value)}
          />
        </label>
      </div>
      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <span style={{ flex: 1, fontSize: 11.5, color: UI.faint }}>{meta.hint}</span>
        <button
          className="button"
          disabled={busy || !ready}
          style={{ fontSize: 12.5, padding: "6px 12px" }}
          onClick={() => {
            onAdd({
              id: 0,
              staff_id: staffId,
              scope,
              target_kind: targetId ? targetKind : null,
              target_id: targetId ? Number(targetId) : null,
              rate_type: rateType,
              rate: Number(rate),
              active: true,
              description: "",
            });
            setRate("");
            setTargetId("");
          }}
        >
          Add share
        </button>
      </div>
    </div>
  );
}


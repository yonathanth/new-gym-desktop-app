import { useEffect, useMemo, useState } from "react";
import {
  memberGroupStartMembers,
  paymentMethodList,
  serviceList,
  type CalculateDiscountResult,
  type MemberGroupDto,
  type PaymentMethodDto,
  type ServiceDto,
} from "../api/tauri";
import { ModalShell, ErrorBanner, UI } from "./ui/PageKit";
import DiscountSelector from "./DiscountSelector";
import { useCalendar } from "../CalendarContext";
import { formatDate, formatDateForInput, parseInputToISO } from "../utils/date";

const INPUT: React.CSSProperties = { background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" };

function money(n: number) {
  return `${n.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} ETB`;
}

/**
 * Starts some of a group's pending members on their own day. Everyone else stays in
 * the group as they are. What is charged, so the group's price is taken once:
 * - paid at registration: nothing (unless the desk takes another payment);
 * - fixed price, not paid: the whole price, with the first to start;
 * - per person, not paid: each starter's share.
 */
export default function StartGroupMembersModal({
  group,
  initialMemberIds,
  onClose,
  onDone,
}: {
  group: MemberGroupDto;
  /** Who is ticked when the dialog opens. */
  initialMemberIds: number[];
  onClose: () => void;
  onDone: (g: MemberGroupDto) => void;
}) {
  const { mode: calMode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: calMode as "gc" | "et" }), [calMode]);

  const waiting = group.members.filter((m) => m.status === "pending");
  const [picked, setPicked] = useState<Set<number>>(
    () => new Set(initialMemberIds.filter((id) => waiting.some((m) => m.member_id === id)))
  );
  const [date, setDate] = useState(() => formatDateForInput(new Date(), calendar));
  const [plan, setPlan] = useState<ServiceDto | null>(null);
  const [paymentMethods, setPaymentMethods] = useState<PaymentMethodDto[]>([]);
  const [paymentMethodId, setPaymentMethodId] = useState<number | "">("");
  const [discount, setDiscount] = useState<CalculateDiscountResult | null>(null);
  const [chargeAgain, setChargeAgain] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    (async () => {
      const [svcs, pms] = await Promise.all([
        serviceList().catch(() => [] as ServiceDto[]),
        paymentMethodList().catch(() => [] as PaymentMethodDto[]),
      ]);
      setPlan(svcs.find((s) => s.id === group.service_id) ?? null);
      const active = pms.filter((p) => p.is_active);
      setPaymentMethods(active);
      if (active.length > 0) setPaymentMethodId(active[0].id);
    })();
  }, [group.service_id]);

  const count = picked.size;
  const perPerson = group.group_pricing === "per_person" || group.group_open_ended;
  const paidAt = group.paid_pending_at ?? null;
  const takesPayment = !paidAt || chargeAgain;
  const price = plan ? Number(plan.price) : 0;
  const gross = takesPayment ? (perPerson ? price * count : price) : 0;
  const discountOff = discount?.is_valid ? Math.min(discount.discount_amount, gross) : 0;
  const charge = Math.max(0, gross - discountOff);
  const othersWaiting = waiting.length - count;

  // A discount worked out for another amount no longer applies.
  useEffect(() => {
    setDiscount(null);
  }, [gross]);

  const toggle = (id: number) =>
    setPicked((s) => {
      const next = new Set(s);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  async function submit() {
    setError(null);
    if (count === 0) return setError("Tick who is starting");
    const iso = parseInputToISO(date, calendar);
    if (!iso) {
      return setError(calMode === "gc" ? "Invalid date. Use yyyy-MM-dd." : "Invalid EC date. Use yyyy-MM-dd in Ethiopian calendar.");
    }
    setSaving(true);
    try {
      const g = await memberGroupStartMembers(group.id, {
        member_ids: [...picked],
        subscription_start_date: `${iso}T00:00:00Z`,
        record_payment: paidAt ? chargeAgain : null,
        ...(takesPayment
          ? {
              payment_method_id: typeof paymentMethodId === "number" ? paymentMethodId : null,
              discount_code: discount?.is_valid ? discount.discount_code : null,
            }
          : {}),
      });
      onDone(g);
    } catch (e) {
      setError((e as { message?: string })?.message || String(e) || "Could not start");
    } finally {
      setSaving(false);
    }
  }

  const note = paidAt
    ? `Already paid on ${formatDate(paidAt, calendar)}. Starting does not charge again.`
    : perPerson
      ? "Each person pays their own share when they start."
      : "The group's full price is collected now, with the first to start. Everyone else starts at no charge.";

  return (
    <ModalShell
      title={`Start members of ${group.name}`}
      sub="Each person's period runs from their own start date. Anyone not starting today stays in the group."
      onClose={onClose}
      width={520}
      footer={
        <>
          <button className="button ghost" onClick={onClose} disabled={saving} style={{ fontSize: 13, padding: "8px 16px" }}>
            Cancel
          </button>
          <button
            className="button"
            onClick={submit}
            disabled={saving || count === 0 || !plan}
            style={{ fontSize: 13, padding: "8px 18px", fontWeight: 600 }}
          >
            {saving ? "Starting..." : count > 1 ? `Start ${count} members` : "Start"}
          </button>
        </>
      }
    >
      {error && <ErrorBanner>{error}</ErrorBanner>}

      <div>
        <label className="label">Who is starting</label>
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          {waiting.map((m) => (
            <label key={m.member_id} style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 13, color: UI.text, cursor: "pointer" }}>
              <input type="checkbox" checked={picked.has(m.member_id)} onChange={() => toggle(m.member_id)} />
              <span style={{ fontWeight: 600 }}>{m.full_name}</span>
              <span style={{ color: UI.faint }}>#{m.member_id}</span>
            </label>
          ))}
        </div>
        {othersWaiting > 0 && count > 0 && (
          <div style={{ fontSize: 12, color: UI.muted, marginTop: 6 }}>
            {othersWaiting} other{othersWaiting === 1 ? "" : "s"} stay pending in the group and can start on another day.
          </div>
        )}
      </div>

      <div>
        <label className="label">Start date</label>
        <input className="input" value={date} onChange={(e) => setDate(e.target.value)} placeholder="yyyy-MM-dd" style={INPUT} />
      </div>

      <div style={{ fontSize: 12.5, color: paidAt ? UI.green : UI.text2 }}>{note}</div>
      {paidAt && (
        <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 13, color: UI.text2, cursor: "pointer" }}>
          <input type="checkbox" checked={chargeAgain} onChange={(e) => setChargeAgain(e.target.checked)} />
          <span>Take another payment</span>
        </label>
      )}

      {takesPayment && plan && count > 0 && (
        <>
          <div>
            <label className="label">Payment method</label>
            <select
              className="select"
              value={paymentMethodId}
              onChange={(e) => setPaymentMethodId(e.target.value === "" ? "" : Number(e.target.value))}
              style={{ width: "100%", ...INPUT }}
            >
              <option value="">None</option>
              {paymentMethods.map((pm) => (
                <option key={pm.id} value={pm.id}>
                  {pm.name}
                </option>
              ))}
            </select>
          </div>

          {gross > 0 && (
            <DiscountSelector
              targetType="membership"
              targetId={plan.id}
              originalAmount={gross}
              appliedDiscount={discount}
              onApplyDiscount={setDiscount}
            />
          )}

          <div
            style={{
              border: `1px solid ${UI.border}`,
              borderRadius: 8,
              padding: "10px 12px",
              fontSize: 13,
              color: UI.text2,
              display: "grid",
              gap: 4,
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between" }}>
              <span>{perPerson ? `${money(price)} × ${count}` : "Group price"}</span>
              <span>{money(gross)}</span>
            </div>
            {discountOff > 0 && (
              <div style={{ display: "flex", justifyContent: "space-between", color: UI.green }}>
                <span>Discount ({discount?.discount_code})</span>
                <span>-{money(discountOff)}</span>
              </div>
            )}
            <div style={{ display: "flex", justifyContent: "space-between", fontWeight: 700, color: UI.text }}>
              <span>To collect</span>
              <span>{money(charge)}</span>
            </div>
          </div>
        </>
      )}
    </ModalShell>
  );
}

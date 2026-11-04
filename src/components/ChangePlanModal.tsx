import { useEffect, useMemo, useState } from "react";
import { useSponsored } from "../hooks/useSponsored";
import {
  isGroupPlan,
  memberChangePlan,
  memberGetById,
  memberPlanChangeQuote,
  paymentMethodList,
  serviceList,
  type CalculateDiscountResult,
  type MemberDto,
  type PaymentMethodDto,
  type PlanChangeQuoteDto,
  type ServiceDto,
} from "../api/tauri";
import DiscountSelector from "./DiscountSelector";
import { useCalendar } from "../CalendarContext";
import { formatDate } from "../utils/date";

interface Props {
  memberId: number;
  onClose: () => void;
  onDone: () => void;
}

const etb = (n: number) => `${n.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} ETB`;

/**
 * Moves a member onto another plan today. The unused part of what they paid becomes
 * credit; every figure comes from the server, which works it out again on save.
 */
export default function ChangePlanModal({ memberId, onClose, onDone }: Props) {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);
  // Sponsored offerings are marked; only those allowed can pick one (the backend checks too).
  const { isSponsored, blocked: sponsoredBlocked } = useSponsored();
  const [member, setMember] = useState<MemberDto | null>(null);
  const [services, setServices] = useState<ServiceDto[]>([]);
  const [paymentMethods, setPaymentMethods] = useState<PaymentMethodDto[]>([]);
  const [serviceId, setServiceId] = useState<number | null>(null);
  const [discount, setDiscount] = useState<CalculateDiscountResult | null>(null);
  const [paymentMethodId, setPaymentMethodId] = useState<number | "">("");
  const [settlement, setSettlement] = useState<"days" | "refund" | null>(null);
  // An upgrade may start today, or replace the current period from its original start.
  const [start, setStart] = useState<"today" | "original">("today");
  const [quote, setQuote] = useState<PlanChangeQuoteDto | null>(null);
  const [quoting, setQuoting] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    Promise.all([memberGetById(memberId), serviceList(), paymentMethodList()])
      .then(([m, svcs, pms]) => {
        setMember(m);
        // Group plans change together, from the Groups page.
        setServices(svcs.filter((s) => s.status === "active" && !isGroupPlan(s) && s.id !== m.service_id));
        setPaymentMethods(pms.filter((p) => p.is_active));
      })
      .catch((e: any) => setError(e?.message || String(e)));
  }, [memberId]);

  // A fresh quote whenever the plan or discount changes.
  useEffect(() => {
    if (serviceId == null) {
      setQuote(null);
      return;
    }
    let cancelled = false;
    setQuoting(true);
    setError(null);
    memberPlanChangeQuote(memberId, serviceId, discount?.discount_code ?? null)
      .then((q) => {
        if (cancelled) return;
        // A discount only applies when the member pays something; the server
        // refuses it otherwise, so drop it here rather than show a price it won't use.
        if (discount && q.kind !== "upgrade") {
          setDiscount(null);
          setError("With that discount there is nothing left to pay, so it can't be used on this change.");
          return;
        }
        setQuote(q);
        setSettlement(q.settlements[0] ?? null);
        if (!q.original) setStart("today");
      })
      .catch((e: any) => {
        if (cancelled) return;
        setQuote(null);
        setError(e?.message || String(e));
      })
      .finally(() => !cancelled && setQuoting(false));
    return () => {
      cancelled = true;
    };
  }, [memberId, serviceId, discount]);

  const service = services.find((s) => s.id === serviceId) ?? null;
  const fmt = (d: string) => formatDate(d, calendar);
  const blockedDowngrade = quote?.kind === "downgrade" && quote.settlements.length === 0;
  const fromOriginal = start === "original" && !!quote?.original;
  const dueNow = fromOriginal ? quote!.original!.amount_due : quote?.amount_due ?? 0;

  const confirm = async () => {
    if (!quote || serviceId == null) return;
    if (quote.kind === "upgrade" && paymentMethodId === "") {
      setError("Choose a payment method.");
      return;
    }
    setSaving(true);
    setError(null);
    try {
      await memberChangePlan(memberId, {
        new_service_id: serviceId,
        payment_method_id: paymentMethodId === "" ? null : paymentMethodId,
        discount_code: quote.kind === "upgrade" ? discount?.discount_code ?? null : null,
        settlement: quote.kind === "downgrade" ? settlement : null,
        start: fromOriginal ? "original" : "today",
      });
      onDone();
      onClose();
    } catch (e: any) {
      setError(e?.message || "Could not change the plan");
    } finally {
      setSaving(false);
    }
  };

  const note: React.CSSProperties = { fontSize: 12, color: "var(--c-94a3b8)", lineHeight: 1.6 };
  const field: React.CSSProperties = { background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" };
  const line = (label: string, value: string, strong = false) => (
    <div style={{ display: "flex", justifyContent: "space-between", gap: 12, fontSize: 13 }}>
      <span style={{ color: "var(--c-94a3b8)" }}>{label}</span>
      <span style={{ color: "var(--c-ffffff)", fontWeight: strong ? 700 : 500, fontFamily: "monospace" }}>{value}</span>
    </div>
  );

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
          maxWidth: 480,
          width: "100%",
          boxShadow: "0 16px 40px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
        }}
      >
        <h3 style={{ margin: "0 0 4px", fontSize: 17, fontWeight: 700, color: "var(--c-ffffff)" }}>Change plan</h3>
        {member && (
          <div style={{ ...note, marginBottom: 14 }}>
            {member.full_name} · until {fmt(member.subscription_end_date)}. The new plan starts today.
          </div>
        )}

        <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
          <label className="label">New plan</label>
          <select
            className="select"
            value={serviceId ?? ""}
            onChange={(e) => {
              setDiscount(null);
              setServiceId(e.target.value === "" ? null : Number(e.target.value));
            }}
            style={field}
          >
            <option value="">Select a plan</option>
            {services.map((s) => (
              <option key={s.id} value={s.id} disabled={sponsoredBlocked("service", s.id)}>
                {s.name} · {s.period} days · {Number(s.price).toLocaleString()} ETB{isSponsored("service", s.id) ? " · ★ Sponsored" : ""}
              </option>
            ))}
          </select>

          {quoting && <div style={note}>Working it out…</div>}

          {quote?.original && !quoting && (
            <div style={{ display: "grid", gap: 6 }}>
              <div className="label">When should {quote.to_service_name} start?</div>
              <label style={{ display: "flex", alignItems: "flex-start", gap: 8, fontSize: 13, color: "var(--c-cbd5e1)", cursor: "pointer" }}>
                <input type="radio" name="start" checked={start === "today"} onChange={() => setStart("today")} />
                <span>
                  Today, until {fmt(quote.new_end)} · pay {etb(quote.amount_due)}
                  <div style={note}>Credit for the unused part of {quote.from_service_name}</div>
                </span>
              </label>
              <label style={{ display: "flex", alignItems: "flex-start", gap: 8, fontSize: 13, color: "var(--c-cbd5e1)", cursor: "pointer" }}>
                <input type="radio" name="start" checked={start === "original"} onChange={() => setStart("original")} />
                <span>
                  From the original start, {fmt(quote.original.start)} until {fmt(quote.original.end)} · pay{" "}
                  {etb(quote.original.amount_due)}
                  <div style={note}>All {etb(quote.original.credit)} paid counts; days and visits used count too</div>
                </span>
              </label>
            </div>
          )}

          {quote && !quoting && (
            <div
              style={{
                display: "grid",
                gap: 6,
                padding: "12px 14px",
                background: "var(--c-18181c)",
                border: "1px solid var(--c-27272e)",
                borderRadius: 8,
              }}
            >
              {line(
                `Credit from ${quote.from_service_name}`,
                `− ${etb(fromOriginal ? quote.original!.credit : quote.credit)}`
              )}
              <div style={note}>
                {fromOriginal
                  ? "Everything paid for the current period"
                  : quote.basis_source === "none"
                  ? "No payment on record for the current period, so there is no credit."
                  : `${Math.round(quote.unused_fraction * 100)}% unused of ${etb(quote.paid_basis)} paid` +
                    (quote.visits_left != null ? ` · ${quote.visits_left} visits left` : ` · ${quote.days_left} days left`)}
              </div>
              {line(quote.to_service_name, etb(quote.new_price))}
              {quote.discount_amount > 0 && line("Discount", `− ${etb(quote.discount_amount)}`)}
              <div style={{ borderTop: "1px solid var(--c-27272e)", margin: "4px 0" }} />
              {quote.kind === "upgrade" && line("To pay now", etb(dueNow), true)}
              {quote.kind === "even" && line("To pay now", etb(0), true)}
              {quote.kind === "downgrade" && line("Credit left over", etb(quote.leftover), true)}
            </div>
          )}

          {quote?.discount_error && (
            <div style={{ color: "var(--c-f87171)", fontSize: 12.5 }}>{quote.discount_error}</div>
          )}

          {quote?.kind === "upgrade" && service && (
            <DiscountSelector
              key={service.id}
              targetType="membership"
              targetId={service.id}
              originalAmount={Number(service.price)}
              appliedDiscount={discount}
              onApplyDiscount={setDiscount}
            />
          )}

          {quote?.kind === "upgrade" && (
            <>
              <label className="label">Payment method</label>
              <select
                className="select"
                value={paymentMethodId}
                onChange={(e) => setPaymentMethodId(e.target.value === "" ? "" : Number(e.target.value))}
                style={field}
              >
                <option value="">Select payment method</option>
                {paymentMethods.map((pm) => (
                  <option key={pm.id} value={pm.id}>
                    {pm.name}
                  </option>
                ))}
              </select>
            </>
          )}

          {quote?.kind === "downgrade" && !blockedDowngrade && (
            <div style={{ display: "grid", gap: 8 }}>
              {quote.settlements.length > 1 && <div className="label">How should the member get the credit back?</div>}
              {quote.settlements.map((s) => (
                <label key={s} style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 13, color: "var(--c-cbd5e1)", cursor: "pointer" }}>
                  {quote.settlements.length > 1 && (
                    <input type="radio" name="settlement" checked={settlement === s} onChange={() => setSettlement(s)} />
                  )}
                  {s === "days"
                    ? `As ${quote.extra_days} extra days on ${quote.to_service_name}`
                    : `As a refund of ${etb(quote.leftover)}`}
                </label>
              ))}
            </div>
          )}

          {blockedDowngrade && (
            <div style={{ ...note, color: "var(--c-fbbf24)" }}>
              Moving to a cheaper plan part way through isn't allowed here. Use Renew Early to switch to
              it when the current period ends.
            </div>
          )}

          {quote && (
            <div style={note}>
              New period: {fmt(fromOriginal ? quote.original!.start : quote.new_start)} →{" "}
              {fromOriginal
                ? fmt(quote.original!.end)
                : settlement === "days" && quote.kind === "downgrade" && quote.extra_days
                ? fmt(new Date(new Date(quote.new_end).getTime() + quote.extra_days * 86_400_000).toISOString())
                : fmt(quote.new_end)}
            </div>
          )}
        </div>

        {error && <div style={{ color: "var(--c-f87171)", fontSize: 13, marginTop: 10 }}>{error}</div>}

        <div style={{ display: "flex", justifyContent: "flex-end", gap: 10, marginTop: 20 }}>
          <button className="button ghost" onClick={onClose} style={{ fontSize: 13, padding: "8px 16px" }}>
            Close
          </button>
          <button
            className="button"
            disabled={!quote || quoting || saving || blockedDowngrade}
            onClick={confirm}
            style={{ fontSize: 13, padding: "8px 16px" }}
          >
            {saving
              ? "Saving…"
              : quote?.kind === "upgrade"
                ? `Take ${etb(dueNow)} and change`
                : quote?.kind === "downgrade" && settlement === "refund"
                  ? `Refund ${etb(quote.leftover)} and change`
                  : "Change plan"}
          </button>
        </div>
      </div>
    </div>
  );
}

import { useState, useEffect, useMemo } from "react";
import {
  additionalServiceGet,
  memberSubscriptionRenew,
  paymentMethodList,
  type AdditionalServiceVariantDto,
  type MemberAdditionalSubscriptionDto,
  type PaymentMethodDto,
  type CalculateDiscountResult,
} from "../api/tauri";
import DiscountSelector from "./DiscountSelector";
import { useCalendar } from "../CalendarContext";
import { formatDate, formatDateForInput, parseInputToISO } from "../utils/date";
import { useAuth } from "../AuthContext";

interface Props {
  open: boolean;
  onClose: () => void;
  subscription: MemberAdditionalSubscriptionDto | null;
  onRenewed: () => void;
}

export default function MemberSubscriptionRenewModal({
  open,
  onClose,
  subscription,
  onRenewed,
}: Props) {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);

  const [paymentMethods, setPaymentMethods] = useState<PaymentMethodDto[]>([]);
  const [paymentMethodId, setPaymentMethodId] = useState<number | null>(null);

  // Renewing picks a variant: its period extends the end date, its price is charged.
  const [variants, setVariants] = useState<AdditionalServiceVariantDto[]>([]);
  const [variantId, setVariantId] = useState<number | null>(null);
  const [notes, setNotes] = useState<string>("");
  // When the renewed period starts. Defaults to the later of today and the current
  // end (so renewing early never loses days); editable for a lapsed member who
  // restarts on a particular day.
  const [startInput, setStartInput] = useState<string>("");
  const [appliedDiscount, setAppliedDiscount] = useState<CalculateDiscountResult | null>(null);
  // Moving the start off its default is an admin or supervisor's call, with a reason.
  const { can } = useAuth();
  const canManageStaff = can("members.override");
  const [defaultStartInput, setDefaultStartInput] = useState<string>("");
  const [overrideReason, setOverrideReason] = useState<string>("");

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (open && subscription) {
      setAppliedDiscount(null);
      paymentMethodList(false)
        .then((pms) => {
          setPaymentMethods(pms);
          if (pms.length > 0) {
            setPaymentMethodId(subscription.payment_method_id || pms[0].id);
          }
        })
        .catch(console.error);

      // Start on the variant it was sold as, if that is still on sale.
      additionalServiceGet(subscription.additional_service_id)
        .then((svc) => {
          const active = (svc.variants ?? []).filter((v) => v.status === "active");
          setVariants(active);
          setVariantId(
            active.find((v) => v.id === subscription.variant_id)?.id ?? active[0]?.id ?? null
          );
        })
        .catch(() => setVariants([]));
      setNotes("");
      const currentEnd = new Date(subscription.end_date);
      const now = new Date();
      const defaultStart = formatDateForInput(currentEnd > now ? currentEnd : now, calendar);
      setStartInput(defaultStart);
      setDefaultStartInput(defaultStart);
      setOverrideReason("");
      setError(null);
    }
  }, [open, subscription, mode, calendar]);

  if (!open || !subscription) return null;

  const variant = variants.find((v) => v.id === variantId) ?? null;
  const basePrice = variant?.price ?? 0;
  const pricePaid = appliedDiscount ? appliedDiscount.final_amount : basePrice;
  const startIso = parseInputToISO(startInput, calendar);
  const from = startIso ? new Date(startIso.includes("T") ? startIso : `${startIso}T00:00:00Z`) : null;
  const newEndPreview =
    variant && from ? formatDateForInput(new Date(from.getTime() + variant.period_days * 86400000), calendar) : null;
  const restartsAfterLapse = from != null && from.getTime() > new Date(subscription.end_date).getTime();
  const startMoved = startInput.trim() !== defaultStartInput;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!variant) {
      setError("Choose a variant to renew with.");
      return;
    }
    if (!from) {
      setError("Enter a valid start date.");
      return;
    }
    if (startMoved && !overrideReason.trim()) {
      setError("Give a reason for starting on a different day.");
      return;
    }
    if (pricePaid > 0 && !paymentMethodId) {
      setError("Choose how the customer paid.");
      return;
    }

    setLoading(true);
    setError(null);

    try {
      const finalPricePaid = pricePaid;
      const notesWithDiscount = appliedDiscount
        ? notes.trim()
          ? `${notes.trim()} (Discount: ${appliedDiscount.discount_code} -${appliedDiscount.discount_amount} ETB)`
          : `Discount applied: ${appliedDiscount.discount_code} (-${appliedDiscount.discount_amount} ETB)`
        : notes.trim() || null;

      await memberSubscriptionRenew(subscription.id, {
        variant_id: variant.id,
        start_date: from.toISOString(),
        price_paid: finalPricePaid,
        payment_method_id: finalPricePaid > 0 ? paymentMethodId : null,
        discount_code: appliedDiscount?.discount_code ?? null,
        discount_amount: appliedDiscount?.discount_amount ?? null,
        notes: notesWithDiscount,
        override_reason: startMoved ? overrideReason.trim() : null,
      });

      onRenewed();
      onClose();
    } catch (err: any) {
      const msg =
        err?.message ||
        (typeof err === "string" ? err : null) ||
        (typeof err?.data === "string" ? err.data : null) ||
        JSON.stringify(err) ||
        "Failed to renew subscription";
      setError(msg);
    } finally {
      setLoading(false);
    }
  };

  return (
    <div
      style={{
        position: "fixed",
        top: 0,
        left: 0,
        right: 0,
        bottom: 0,
        background: "rgba(var(--rgb-shade), calc(0.75 * var(--shade-k)))",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        zIndex: 9999,
        padding: 20,
      }}
    >
      <div
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 12,
          width: "100%",
          maxWidth: 480,
          maxHeight: "90vh",
          display: "flex",
          flexDirection: "column",
          overflow: "hidden",
          boxShadow: "0 20px 40px rgba(var(--rgb-shade), calc(0.5 * var(--shade-k)))",
        }}
      >
        {/* Header */}
        <div
          style={{
            padding: "18px 24px",
            borderBottom: "1px solid var(--c-27272e)",
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
          }}
        >
          <div>
            <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
              Renew / Extend Subscription
            </h3>
            <p style={{ margin: "2px 0 0", fontSize: 12.5, color: "var(--c-94a3b8)" }}>
              {subscription.service_name} · Current End: {formatDate(subscription.end_date, calendar)}
            </p>
          </div>
          <button
            type="button"
            className="button ghost"
            onClick={onClose}
            style={{ padding: "4px 8px", fontSize: 13 }}
          >
            ✕
          </button>
        </div>

        {/* Body */}
        <form onSubmit={handleSubmit} style={{ overflowY: "auto", padding: "20px 24px", display: "flex", flexDirection: "column", gap: 16 }}>
          {error && (
            <div
              style={{
                background: "rgba(239, 68, 68, 0.1)",
                border: "1px solid rgba(239, 68, 68, 0.3)",
                color: "var(--c-f87171)",
                padding: "8px 12px",
                borderRadius: 6,
                fontSize: 13,
              }}
            >
              {error}
            </div>
          )}

          {/* Variant: sets how long this renewal adds and what it costs. */}
          <div>
            <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
              Renew as *
            </label>
            {variants.length === 0 ? (
              <div style={{ fontSize: 12.5, color: "var(--c-fbbf24)" }}>
                This add-on has no variant on sale. Add one on the Services page.
              </div>
            ) : (
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                {variants.map((v) => {
                  const on = v.id === variantId;
                  return (
                    <button
                      key={v.id}
                      type="button"
                      onClick={() => {
                        setVariantId(v.id);
                        setAppliedDiscount(null);
                      }}
                      style={{
                        textAlign: "left",
                        padding: "8px 12px",
                        borderRadius: 10,
                        cursor: "pointer",
                        border: `1px solid ${on ? "var(--c-e2e8f0)" : "var(--c-2e2e36)"}`,
                        background: on ? "rgba(var(--rgb-silver), 0.1)" : "var(--c-0c0c0e)",
                        display: "grid",
                        gap: 2,
                        minWidth: 110,
                      }}
                    >
                      <span style={{ fontSize: 13, fontWeight: 700, color: "var(--c-ffffff)" }}>{v.name}</span>
                      <span style={{ fontSize: 11.5, color: "var(--c-94a3b8)" }}>
                        +{v.period_days} days · {v.price === 0 ? "Free" : `${v.price.toLocaleString()} ETB`}
                      </span>
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          {/* Start is editable; the end follows from it and the variant. */}
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12, alignItems: "end" }}>
            <div>
              <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
                Starts ({mode.toUpperCase()})
              </label>
              <input
                type="text"
                className="input"
                value={startInput}
                disabled={!canManageStaff}
                onChange={(e) => setStartInput(e.target.value)}
                placeholder={mode === "et" ? "DD/MM/YYYY" : "YYYY-MM-DD"}
                style={{ width: "100%", fontSize: 13 }}
              />
            </div>
            <div>
              <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
                New end date
              </label>
              <div
                style={{
                  padding: "9px 12px",
                  borderRadius: 8,
                  border: "1px solid var(--c-27272e)",
                  background: "var(--c-0c0c0e)",
                  fontSize: 13,
                  fontWeight: 600,
                  color: newEndPreview ? "var(--c-ffffff)" : "var(--c-64748b)",
                }}
              >
                {newEndPreview ?? "—"}
              </div>
            </div>
          </div>
          <div style={{ fontSize: 11.5, color: "var(--c-64748b)", marginTop: -8 }}>
            {restartsAfterLapse
              ? "Starts after the current end, so this begins a new period."
              : "Extends the current period from this date."}
            {!canManageStaff && " Only an admin or supervisor can choose a different start."}
          </div>
          {startMoved && (
            <div>
              <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
                Reason for the different start *
              </label>
              <input
                type="text"
                className="input"
                value={overrideReason}
                onChange={(e) => setOverrideReason(e.target.value)}
                placeholder="e.g. Member was travelling; restarts on return"
                style={{ width: "100%" }}
              />
            </div>
          )}

          {/* Promotional Discount Selector */}
          {basePrice > 0 && (
            <DiscountSelector
              key={variantId ?? 0}
              targetType="addon"
              targetId={subscription.additional_service_id}
              originalAmount={basePrice}
              appliedDiscount={appliedDiscount}
              onApplyDiscount={setAppliedDiscount}
            />
          )}

          {/* Pricing & Payment Method */}
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 14 }}>
            <div>
              <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
                Amount
              </label>
              <div
                style={{
                  padding: "9px 12px",
                  borderRadius: 8,
                  border: "1px solid var(--c-27272e)",
                  background: "var(--c-0c0c0e)",
                  fontWeight: 700,
                  fontFamily: "monospace",
                  color: pricePaid === 0 ? "var(--c-4ade80)" : "var(--c-ffffff)",
                }}
              >
                {pricePaid === 0 ? "Free" : `${pricePaid.toLocaleString()} ETB`}
              </div>
            </div>

            <div>
              <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
                Payment Method
              </label>
              <select
                className="input"
                value={paymentMethodId || ""}
                onChange={(e) => setPaymentMethodId(Number(e.target.value))}
                style={{ width: "100%" }}
                disabled={pricePaid <= 0}
              >
                {paymentMethods.map((pm) => (
                  <option key={pm.id} value={pm.id}>
                    {pm.name}
                  </option>
                ))}
              </select>
            </div>
          </div>

          {/* Notes */}
          <div>
            <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
              Notes (Optional)
            </label>
            <input
              type="text"
              className="input"
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              placeholder="e.g. Paid in cash at reception"
              style={{ width: "100%" }}
            />
          </div>

          {/* Footer */}
          <div
            style={{
              display: "flex",
              justifyContent: "flex-end",
              gap: 10,
              paddingTop: 10,
              borderTop: "1px solid var(--c-27272e)",
            }}
          >
            <button
              type="button"
              className="button ghost"
              onClick={onClose}
              disabled={loading}
              style={{ padding: "8px 16px" }}
            >
              Cancel
            </button>
            <button
              type="submit"
              className="button"
              disabled={loading}
              style={{ padding: "8px 20px", fontWeight: 600 }}
            >
              {loading ? "Renewing..." : "Confirm Renewal"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

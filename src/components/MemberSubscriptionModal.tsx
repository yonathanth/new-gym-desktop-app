import { useState, useEffect, useMemo } from "react";
import { useSponsored } from "../hooks/useSponsored";
import { SponsoredBadge } from "./Sponsored";
import {
  additionalServiceList,
  memberSubscriptionCreate,
  memberSubscriptionList,
  paymentMethodList,
  type AdditionalServiceDto,
  type AdditionalServiceCategory,
  type PaymentMethodDto,
  type CalculateDiscountResult,
} from "../api/tauri";
import DiscountSelector from "./DiscountSelector";
import TrainerSelect from "./TrainerSelect";
import { useCalendar } from "../CalendarContext";
import {
  formatDateForInput,
  parseInputToISO,
} from "../utils/date";

interface Props {
  open: boolean;
  onClose: () => void;
  memberId: number;
  memberSubscriptionStartDate?: string;
  memberSubscriptionEndDate?: string;
  memberServiceId?: number | null;
  onSubscribed: () => void;
}

const categoryTabs: { id: "all" | AdditionalServiceCategory; label: string }[] = [
  { id: "all", label: "All" },
  { id: "classes", label: "Classes" },
  { id: "personal_trainer", label: "Personal Trainer" },
  { id: "recovery_wellness", label: "Recovery & Wellness" },
  { id: "beauty_services", label: "Beauty Services" },
  { id: "others", label: "Others" },
];

export default function MemberSubscriptionModal({
  open,
  onClose,
  memberId,
  memberSubscriptionStartDate,
  memberServiceId,
  onSubscribed,
}: Props) {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);

  // Sponsored offerings are marked; only those allowed can pick one (the backend checks too).
  const { isSponsored, blocked: sponsoredBlocked } = useSponsored();
  const [services, setServices] = useState<AdditionalServiceDto[]>([]);
  const [selectedServiceId, setSelectedServiceId] = useState<number | null>(null);
  const [activeSubscribedIds, setActiveSubscribedIds] = useState<number[]>([]);
  const [activeCategory, setActiveCategory] = useState<"all" | AdditionalServiceCategory>("all");
  const [paymentMethods, setPaymentMethods] = useState<PaymentMethodDto[]>([]);
  const [paymentMethodId, setPaymentMethodId] = useState<number | null>(null);

  const [startDateInput, setStartDateInput] = useState<string>("");
  // The variant fixes the period (so the end date) and the price; nothing is typed.
  const [variantId, setVariantId] = useState<number | null>(null);
  const [trainerId, setTrainerId] = useState<number | null>(null);
  const [notes, setNotes] = useState<string>("");
  const [appliedDiscount, setAppliedDiscount] = useState<CalculateDiscountResult | null>(null);

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      setAppliedDiscount(null);
      // Default start date to today; the end follows from the variant.
      const today = new Date();
      setStartDateInput(formatDateForInput(today, calendar));
      setTrainerId(null);

      setActiveCategory("all");

      // Fetch active catalog and member existing subscriptions simultaneously
      Promise.all([
        additionalServiceList(undefined, "active"),
        memberSubscriptionList(memberId),
        paymentMethodList(false),
      ])
        .then(([all, existingSubs, pms]) => {
          // Filter if service restricted to specific memberships
          const filtered = all.filter((s) => {
            if (!s.allowed_membership_ids || s.allowed_membership_ids.length === 0) return true;
            if (!memberServiceId) return false;
            return s.allowed_membership_ids.includes(memberServiceId);
          });
          setServices(filtered);

          // Identify already active or frozen subscriptions
          const activeIds = existingSubs
            .filter((s) => (s.status === "active" || s.frozen) && (s.status !== "expired" || s.frozen))
            .map((s) => s.additional_service_id);
          setActiveSubscribedIds(activeIds);

          // Pre-select first service that is NOT already active
          const firstAvailable = filtered.find((s) => !activeIds.includes(s.id));
          const initialPick = firstAvailable ?? filtered[0] ?? null;
          setSelectedServiceId(initialPick?.id ?? null);
          setVariantId(firstActiveVariant(initialPick)?.id ?? null);

          setPaymentMethods(pms);
          if (pms.length > 0) {
            setPaymentMethodId(pms[0].id);
          }
        })
        .catch(console.error);

      setNotes("");
      setError(null);
    }
  }, [open, memberId, memberServiceId, mode, calendar]);

  const selectedService = useMemo(
    () => services.find((s) => s.id === selectedServiceId),
    [services, selectedServiceId]
  );

  const activeVariants = useMemo(
    () => (selectedService?.variants ?? []).filter((v) => v.status === "active"),
    [selectedService]
  );
  const variant = activeVariants.find((v) => v.id === variantId) ?? activeVariants[0] ?? null;
  const basePrice = variant ? variant.price : selectedService?.is_free ? 0 : selectedService?.price ?? 0;
  const pricePaid = appliedDiscount ? appliedDiscount.final_amount : basePrice;

  // Shown, not typed: start plus the variant's period.
  const endPreview = useMemo(() => {
    const startIso = parseInputToISO(startDateInput, calendar);
    if (!startIso || !variant) return null;
    const start = new Date(startIso.includes("T") ? startIso : `${startIso}T00:00:00Z`);
    return formatDateForInput(new Date(start.getTime() + variant.period_days * 86400000), calendar);
  }, [startDateInput, variant, calendar]);

  const categoryCounts = useMemo(() => {
    const counts: Record<string, number> = { all: services.length };
    for (const s of services) {
      counts[s.category] = (counts[s.category] || 0) + 1;
    }
    return counts;
  }, [services]);

  const displayedServices = useMemo(() => {
    if (activeCategory === "all") return services;
    return services.filter((s) => s.category === activeCategory);
  }, [services, activeCategory]);

  const handleServiceChange = (id: number) => {
    if (activeSubscribedIds.includes(id)) return;
    setSelectedServiceId(id);
    setAppliedDiscount(null);
    setVariantId(firstActiveVariant(services.find((s) => s.id === id) ?? null)?.id ?? null);
  };

  const startWithMembership = () => {
    if (memberSubscriptionStartDate) {
      try {
        setStartDateInput(formatDateForInput(new Date(memberSubscriptionStartDate), calendar));
      } catch (_) {}
    }
  };

  if (!open) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!selectedServiceId) {
      setError("Please select an add-on service.");
      return;
    }

    if (activeSubscribedIds.includes(selectedServiceId)) {
      setError("Member already has an active subscription to this service. Please renew the existing subscription instead.");
      return;
    }

    const startIso = parseInputToISO(startDateInput, calendar);
    if (!startIso) {
      setError("Please enter a valid start date.");
      return;
    }
    if (!variant) {
      setError("This add-on has no variant on sale. Add one on the Services page.");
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

      await memberSubscriptionCreate({
        member_id: memberId,
        additional_service_id: selectedServiceId,
        start_date: startIso.includes("T") ? startIso : `${startIso}T00:00:00Z`,
        variant_id: variant.id,
        price_paid: finalPricePaid,
        payment_method_id: finalPricePaid > 0 ? paymentMethodId : null,
        trainer_staff_id: trainerId,
        discount_code: appliedDiscount?.discount_code ?? null,
        discount_amount: appliedDiscount?.discount_amount ?? null,
        notes: notesWithDiscount,
      });

      onSubscribed();
      onClose();
    } catch (err: any) {
      const msg =
        err?.message ||
        (typeof err === "string" ? err : null) ||
        (typeof err?.data === "string" ? err.data : null) ||
        JSON.stringify(err) ||
        "Failed to create subscription";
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
        padding: 16,
      }}
    >
      <div
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 12,
          width: "100%",
          maxWidth: 680,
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
              Add New Subscription
            </h3>
            <p style={{ margin: "2px 0 0", fontSize: 12.5, color: "var(--c-94a3b8)" }}>
              Subscribe member to classes, personal training, wellness, or other services.
            </p>
          </div>
          <button
            type="button"
            className="button ghost"
            onClick={onClose}
            style={{ padding: "4px 8px", fontSize: 13, color: "var(--c-94a3b8)" }}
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

          {/* Categorized Service Selector (No checkboxes, highlighted cards) */}
          <div>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 8 }}>
              <label style={{ fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)" }}>
                Select Add-On Service *
              </label>
              {selectedService && (
                <span style={{ fontSize: 12, color: "var(--c-ffffff)", fontWeight: 600 }}>
                  Active Selection: {selectedService.name}
                </span>
              )}
            </div>

            {services.length === 0 ? (
              <div style={{ padding: "14px", background: "var(--c-0c0c0e)", border: "1px dashed var(--c-27272e)", borderRadius: 8, color: "var(--c-94a3b8)", fontSize: 13, textAlign: "center" }}>
                No active add-on services available for this membership package.
              </div>
            ) : (
              <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                {/* Category Tabs */}
                <div style={{ display: "flex", gap: 6, overflowX: "auto", paddingBottom: 2 }}>
                  {categoryTabs.map((tab) => {
                    const count = categoryCounts[tab.id] || 0;
                    if (count === 0 && tab.id !== "all") return null;
                    const isActive = activeCategory === tab.id;
                    return (
                      <button
                        key={tab.id}
                        type="button"
                        onClick={() => setActiveCategory(tab.id)}
                        style={{
                          padding: "5px 10px",
                          borderRadius: 16,
                          fontSize: 11.5,
                          fontWeight: 600,
                          cursor: "pointer",
                          transition: "all 120ms ease",
                          whiteSpace: "nowrap",
                          display: "flex",
                          alignItems: "center",
                          gap: 5,
                          border: isActive ? "1px solid var(--c-ffffff)" : "1px solid var(--c-27272e)",
                          background: isActive ? "rgba(var(--rgb-ov), 0.12)" : "var(--c-0c0c0e)",
                          color: isActive ? "var(--c-ffffff)" : "var(--c-94a3b8)",
                        }}
                      >
                        <span>{tab.label}</span>
                        <span
                          style={{
                            fontSize: 10.5,
                            padding: "1px 5px",
                            borderRadius: 8,
                            background: isActive ? "var(--c-ffffff)" : "rgba(var(--rgb-ov), 0.08)",
                            color: isActive ? "var(--c-000000)" : "var(--c-94a3b8)",
                            fontWeight: 700,
                          }}
                        >
                          {count}
                        </span>
                      </button>
                    );
                  })}
                </div>

                {/* Cards Grid */}
                <div
                  style={{
                    display: "grid",
                    gridTemplateColumns: "repeat(auto-fill, minmax(190px, 1fr))",
                    gap: 10,
                    maxHeight: 230,
                    overflowY: "auto",
                    paddingRight: 4,
                  }}
                >
                  {displayedServices.map((s) => {
                    const isSelected = selectedServiceId === s.id;
                    const isAlreadySubscribed = activeSubscribedIds.includes(s.id);
                    const sponsored = isSponsored("additional_service", s.id);
                    const locked = sponsoredBlocked("additional_service", s.id);

                    return (
                      <div
                        key={s.id}
                        onClick={() => !locked && handleServiceChange(s.id)}
                        title={locked ? "Sponsored: only an admin, or an account allowed to, can add this" : undefined}
                        style={{
                          borderRadius: 8,
                          padding: "10px 12px",
                          cursor: isAlreadySubscribed || locked ? "not-allowed" : "pointer",
                          userSelect: "none",
                          display: "flex",
                          flexDirection: "column",
                          justifyContent: "space-between",
                          minHeight: 88,
                          transition: "all 120ms ease",
                          opacity: isAlreadySubscribed || locked ? 0.5 : 1,
                          border: isSelected
                            ? "2px solid var(--c-ffffff)"
                            : sponsored
                              ? "1px solid rgba(251, 191, 36, 0.45)"
                              : "1px solid var(--c-27272e)",
                          background: isSelected
                            ? "linear-gradient(135deg, rgba(var(--rgb-ov), 0.08) 0%, var(--c-16161c) 100%)"
                            : "var(--c-0c0c0e)",
                          boxShadow: isSelected
                            ? "0 0 14px rgba(var(--rgb-ov), 0.1)"
                            : "none",
                        }}
                      >
                        <div>
                          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 4 }}>
                            <span
                              style={{
                                fontSize: 10,
                                fontWeight: 700,
                                textTransform: "uppercase",
                                padding: "1px 6px",
                                borderRadius: 4,
                                background: "rgba(var(--rgb-ov), 0.06)",
                                color: "var(--c-94a3b8)",
                              }}
                            >
                              {s.category.replace("_", " ")}
                            </span>

                            {sponsored && !isAlreadySubscribed ? (
                              <SponsoredBadge style={{ fontSize: 9.5, padding: "1px 6px" }} />
                            ) : isAlreadySubscribed ? (
                              <span
                                style={{
                                  fontSize: 10,
                                  fontWeight: 700,
                                  padding: "1px 6px",
                                  borderRadius: 8,
                                  background: "rgba(var(--rgb-slate), 0.15)",
                                  color: "var(--c-94a3b8)",
                                  border: "1px solid rgba(var(--rgb-slate), 0.2)",
                                }}
                              >
                                Already Active
                              </span>
                            ) : isSelected ? (
                              <span
                                style={{
                                  fontSize: 10,
                                  fontWeight: 800,
                                  padding: "1px 6px",
                                  borderRadius: 8,
                                  background: "var(--c-ffffff)",
                                  color: "var(--c-0c0c0e)",
                                }}
                              >
                                Selected
                              </span>
                            ) : null}
                          </div>

                          <div style={{ fontSize: 13, fontWeight: 700, color: isSelected ? "var(--c-ffffff)" : "var(--c-e2e8f0)" }}>
                            {s.name}
                          </div>
                        </div>

                        <div style={{ marginTop: 8, display: "flex", justifyContent: "space-between", alignItems: "center", borderTop: "1px solid rgba(var(--rgb-ov), 0.05)", paddingTop: 4 }}>
                          <span style={{ fontSize: 11, color: "var(--c-64748b)" }}>
                            {(s.variants ?? []).filter((v) => v.status === "active").length > 1 ? "From" : "Price"}
                          </span>
                          <span style={{ fontSize: 12.5, fontWeight: 700, color: s.is_free ? "var(--c-4ade80)" : "var(--c-ffffff)", fontFamily: "monospace" }}>
                            {s.is_free ? "FREE" : `${s.price} ETB`}
                          </span>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            )}
          </div>

          {/* Variant and term: the variant sets the period and price. */}
          <div style={{ background: "var(--c-181820)", padding: "14px 16px", borderRadius: 8, border: "1px solid var(--c-27272e)", display: "grid", gap: 12 }}>
            <div>
              <div style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)", marginBottom: 8 }}>Variant *</div>
              {activeVariants.length === 0 ? (
                <div style={{ fontSize: 12.5, color: "var(--c-fbbf24)" }}>
                  No variant on sale for this add-on. Add one on the Services page.
                </div>
              ) : (
                <div style={{ display: "flex", flexWrap: "wrap", gap: 8 }}>
                  {activeVariants.map((v) => {
                    const on = variant?.id === v.id;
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
                          minWidth: 120,
                        }}
                      >
                        <span style={{ fontSize: 13, fontWeight: 700, color: "var(--c-ffffff)" }}>{v.name}</span>
                        <span style={{ fontSize: 11.5, color: "var(--c-94a3b8)" }}>
                          {v.period_days} days · {v.price === 0 ? "Free" : `${v.price.toLocaleString()} ETB`}
                        </span>
                      </button>
                    );
                  })}
                </div>
              )}
            </div>

            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12, alignItems: "end" }}>
              <div>
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 4 }}>
                  <label style={{ fontSize: 11.5, color: "var(--c-cbd5e1)" }}>Start Date ({mode.toUpperCase()}) *</label>
                  {memberSubscriptionStartDate && (
                    <button
                      type="button"
                      onClick={startWithMembership}
                      style={{ background: "none", border: "none", color: "var(--c-94a3b8)", fontSize: 11, cursor: "pointer", padding: 0, textDecoration: "underline" }}
                    >
                      with membership
                    </button>
                  )}
                </div>
                <input
                  type="text"
                  className="input"
                  value={startDateInput}
                  onChange={(e) => setStartDateInput(e.target.value)}
                  placeholder={mode === "et" ? "YYYY-MM-DD (ET)" : "YYYY-MM-DD"}
                  style={{ width: "100%" }}
                  required
                />
              </div>
              <div>
                <label style={{ display: "block", fontSize: 11.5, color: "var(--c-cbd5e1)", marginBottom: 4 }}>Ends</label>
                <div
                  style={{
                    padding: "9px 12px",
                    borderRadius: 8,
                    border: "1px solid var(--c-27272e)",
                    background: "var(--c-0c0c0e)",
                    fontSize: 13,
                    color: endPreview ? "var(--c-ffffff)" : "var(--c-64748b)",
                  }}
                >
                  {endPreview ?? "—"}
                </div>
              </div>
            </div>
          </div>

          {/* Trainer for this add-on (optional) */}
          <div>
            <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
              Trainer (optional)
            </label>
            <TrainerSelect value={trainerId} onChange={setTrainerId} style={{ width: "100%" }} />
          </div>

          {/* Promotional Discount Selector */}
          {selectedServiceId && basePrice > 0 && (
            <DiscountSelector
              key={variant?.id ?? 0}
              targetType="addon"
              targetId={selectedServiceId}
              originalAmount={basePrice}
              appliedDiscount={appliedDiscount}
              onApplyDiscount={setAppliedDiscount}
            />
          )}

          {/* Pricing & Payment Method */}
          {pricePaid > 0 ? (
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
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
                    color: "var(--c-ffffff)",
                  }}
                >
                  {pricePaid.toLocaleString()} ETB
                  {appliedDiscount && (
                    <span style={{ fontSize: 11, color: "var(--c-4ade80)", marginLeft: 8, fontFamily: "inherit" }}>
                      after {appliedDiscount.discount_code}
                    </span>
                  )}
                </div>
              </div>

              <div>
                <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
                  Payment Method *
                </label>
                <select
                  className="input"
                  value={paymentMethodId || ""}
                  onChange={(e) => setPaymentMethodId(Number(e.target.value))}
                  style={{ width: "100%" }}
                  required
                >
                  {paymentMethods.map((pm) => (
                    <option key={pm.id} value={pm.id}>
                      {pm.name}
                    </option>
                  ))}
                </select>
              </div>
            </div>
          ) : (
            <div style={{ padding: "10px 14px", background: "rgba(34, 197, 94, 0.08)", border: "1px solid rgba(34, 197, 94, 0.2)", borderRadius: 8, color: "var(--c-4ade80)", fontSize: 12.5, fontWeight: 600 }}>
              This variant is free of charge. No payment required.
            </div>
          )}

          {/* Notes */}
          <div>
            <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
              Notes / Remark (Optional)
            </label>
            <input
              type="text"
              className="input"
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              placeholder="e.g. Locker #42"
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
              disabled={loading || services.length === 0 || (selectedServiceId ? activeSubscribedIds.includes(selectedServiceId) : true)}
              style={{ padding: "8px 20px", fontWeight: 600 }}
            >
              {loading ? "Subscribing..." : "Confirm Subscription"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

/** The first variant still on sale, which is what a fresh pick starts on. */
function firstActiveVariant(service: AdditionalServiceDto | null) {
  return (service?.variants ?? []).find((v) => v.status === "active") ?? null;
}

import { useState, useEffect, useMemo } from "react";
import { useSponsored } from "../hooks/useSponsored";
import { SponsoredBadge } from "./Sponsored";
import {
  usageServiceList,
  paymentMethodList,
  serviceUsageRecordVisit,
  type UsageServiceDto,
  type UsageServiceCategory,
  type MemberSummaryDto,
  type PaymentMethodDto,
  type CalculateDiscountResult,
  type ServiceUsageDto,
} from "../api/tauri";
import DiscountSelector from "./DiscountSelector";
import DayPassResult from "./DayPassResult";
import TrainerSelect from "./TrainerSelect";
import { useCalendar } from "../CalendarContext";
import { useMemberSearch } from "../hooks/useMemberSearch";
import {
  formatDateForInput,
  parseInputToISO,
} from "../utils/date";

interface Props {
  open: boolean;
  onClose: () => void;
  onRecorded: () => void;
}

const categoryTabs: { id: "all" | UsageServiceCategory; label: string }[] = [
  { id: "all", label: "All" },
  { id: "daily_pass", label: "Daily Pass" },
  { id: "spa", label: "Spa" },
  { id: "sauna_steam", label: "Sauna & Steam" },
  { id: "swimming", label: "Pool" },
  { id: "fitness", label: "Fitness" },
  { id: "recovery", label: "Recovery" },
  { id: "beauty", label: "Beauty" },
  { id: "other", label: "Other" },
];

export default function RecordServiceUsageModal({
  open,
  onClose,
  onRecorded,
}: Props) {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);

  // Customer Type
  // Sponsored offerings are marked; only those allowed can pick one (the backend checks too).
  const { isSponsored, blocked: sponsoredBlocked } = useSponsored();
  const [customerType, setCustomerType] = useState<"walk_in" | "member">("walk_in");

  // Walk-in fields
  const [customerName, setCustomerName] = useState("");
  const [customerPhone, setCustomerPhone] = useState("");

  // Member fields
  const [memberSearch, setMemberSearch] = useState("");
  const [selectedMemberId, setSelectedMemberId] = useState<number | null>(null);
  // Kept whole so the selection still shows after the search moves on.
  const [picked, setPicked] = useState<MemberSummaryDto | null>(null);
  const { results: filteredMembers } = useMemberSearch(memberSearch, {
    enabled: open && customerType === "member",
    limit: 15,
  });

  // Service Catalog & Multi-Service Selection
  const [services, setServices] = useState<UsageServiceDto[]>([]);
  const [activeCategory, setActiveCategory] = useState<"all" | UsageServiceCategory>("all");
  const [selectedServiceIds, setSelectedServiceIds] = useState<number[]>([]);
  const [quantities, setQuantities] = useState<Record<number, number>>({});

  // Usage details
  const [dateInput, setDateInput] = useState<string>("");
  const [paymentMethods, setPaymentMethods] = useState<PaymentMethodDto[]>([]);
  const [paymentMethodId, setPaymentMethodId] = useState<number | null>(null);
  const [notes, setNotes] = useState<string>("");
  // Who ran it: any staff member, or a typed name for someone not on staff.
  const [trainerId, setTrainerId] = useState<number | null>(null);
  const [trainerName, setTrainerName] = useState("");
  const [appliedDiscount, setAppliedDiscount] = useState<CalculateDiscountResult | null>(null);

  const [loading, setLoading] = useState(false);
  // Day passes just sold, shown with their door PIN before the dialog closes.
  const [dayPasses, setDayPasses] = useState<ServiceUsageDto[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      // A new sale starts clean: the last visit's door pass is not shown again.
      setDayPasses(null);
      setAppliedDiscount(null);
      // Default date to today
      setDateInput(formatDateForInput(new Date(), calendar));
      setCustomerType("walk_in");
      setCustomerName("");
      setCustomerPhone("");
      setMemberSearch("");
      setSelectedMemberId(null);
      setSelectedServiceIds([]);
      setQuantities({});
      setNotes("");
      setTrainerId(null);
      setTrainerName("");
      setError(null);
      setActiveCategory("all");

      // Load services, members, and payment methods
      Promise.all([
        usageServiceList(undefined, "active"),
        paymentMethodList(false),
      ])
        .then(([svcList, pms]) => {
          const validServices = Array.isArray(svcList) ? svcList : [];
          setServices(validServices);
          if (validServices.length > 0) {
            setSelectedServiceIds([validServices[0].id]);
            setQuantities({ [validServices[0].id]: 1 });
          } else {
            setSelectedServiceIds([]);
            setQuantities({});
          }

          const validPms = Array.isArray(pms) ? pms : [];
          setPaymentMethods(validPms);
          if (validPms.length > 0) {
            setPaymentMethodId(validPms[0].id);
          }
        })
        .catch(console.error);
    }
  }, [open, mode, calendar]);

  const selectedServices = useMemo(() => {
    return services.filter((s) => selectedServiceIds.includes(s.id));
  }, [services, selectedServiceIds]);

  const autoTotal = useMemo(() => {
    return selectedServices.reduce((sum, s) => {
      const q = quantities[s.id] || 1;
      return sum + s.price * q;
    }, 0);
  }, [selectedServices, quantities]);

  // What the visit costs: the listed prices, less a discount. Not editable; the
  // server works it out the same way when the visit is saved.
  const totalAmount = appliedDiscount ? appliedDiscount.final_amount : autoTotal;

  // A discount was priced for the services chosen then; choosing others drops it.
  useEffect(() => {
    setAppliedDiscount(null);
  }, [autoTotal]);

  const selectedMember = picked && picked.id === selectedMemberId ? picked : undefined;

  const displayedServices = useMemo(() => {
    const list = Array.isArray(services) ? services : [];
    if (activeCategory === "all") return list;
    return list.filter((s) => s.category === activeCategory);
  }, [services, activeCategory]);


  const toggleSelectService = (s: UsageServiceDto) => {
    if (selectedServiceIds.includes(s.id)) {
      setSelectedServiceIds(selectedServiceIds.filter((id) => id !== s.id));
      const nextQ = { ...quantities };
      delete nextQ[s.id];
      setQuantities(nextQ);
    } else {
      setSelectedServiceIds([...selectedServiceIds, s.id]);
      setQuantities({ ...quantities, [s.id]: 1 });
    }
  };

  const updateQuantity = (serviceId: number, delta: number) => {
    const curr = quantities[serviceId] || 1;
    const next = Math.max(1, curr + delta);
    setQuantities({ ...quantities, [serviceId]: next });
  };

  if (!open) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (selectedServices.length === 0) {
      setError("Please select at least one offering");
      return;
    }

    if (customerType === "walk_in") {
      if (!customerName.trim()) {
        setError("Customer full name is required for walk-in usage");
        return;
      }
    } else {
      if (!selectedMemberId) {
        setError("Please select a gym member");
        return;
      }
    }

    const dateIso = parseInputToISO(dateInput, calendar);
    if (!dateIso) {
      setError("Please enter a valid date");
      return;
    }
    if (totalAmount > 0 && !paymentMethodId) {
      setError("Choose how the customer paid.");
      return;
    }

    setLoading(true);
    setError(null);

    try {
      const recorded = await serviceUsageRecordVisit({
        items: selectedServices.map((s) => ({ usage_service_id: s.id, quantity: quantities[s.id] || 1 })),
        customer_type: customerType,
        member_id: customerType === "member" ? selectedMemberId : null,
        customer_name: customerType === "walk_in" ? customerName.trim() : null,
        customer_phone: customerType === "walk_in" ? customerPhone.trim() || null : null,
        payment_method_id: totalAmount > 0 ? paymentMethodId : null,
        usage_date: dateIso.includes("T") ? dateIso : `${dateIso}T12:00:00Z`,
        trainer_staff_id: trainerId,
        trainer_name: trainerId == null ? trainerName.trim() || null : null,
        discount_code: appliedDiscount?.discount_code ?? null,
        notes: notes.trim() || null,
      });

      onRecorded();
      const passes = recorded.filter((r) => r.door_access || r.door_access_error);
      if (passes.length > 0) setDayPasses(passes);
      else onClose();
    } catch (err: any) {
      const msg =
        err?.message ||
        (typeof err === "string" ? err : null) ||
        (typeof err?.data === "string" ? err.data : null) ||
        JSON.stringify(err) ||
        "Failed to record drop-in";
      setError(msg);
    } finally {
      setLoading(false);
    }
  };

  if (dayPasses)
    return (
      <DayPassResult
        passes={dayPasses}
        onClose={() => {
          setDayPasses(null);
          // Again on the way out: a face or finger taken here now shows in the list.
          onRecorded();
          onClose();
        }}
      />
    );

  return (
    <div
      style={{
        position: "fixed",
        top: 0,
        left: 0,
        right: 0,
        bottom: 0,
        background: "rgba(var(--rgb-shade), calc(0.78 * var(--shade-k)))",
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
          maxHeight: "92vh",
          display: "flex",
          flexDirection: "column",
          overflow: "hidden",
          boxShadow: "0 20px 40px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
        }}
      >
        {/* Header (No Subtitle) */}
        <div
          style={{
            padding: "16px 22px",
            borderBottom: "1px solid var(--c-27272e)",
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
          }}
        >
          <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
            Record Drop-In
          </h3>
          <button
            type="button"
            className="button ghost"
            onClick={onClose}
            style={{ padding: "4px 8px", fontSize: 13, color: "var(--c-94a3b8)" }}
          >
            ✕
          </button>
        </div>

        {/* Form Body */}
        <form onSubmit={handleSubmit} style={{ overflowY: "auto", padding: "18px 22px", display: "flex", flexDirection: "column", gap: 14 }}>
          {error && (
            <div
              style={{
                background: "rgba(239, 68, 68, 0.1)",
                border: "1px solid rgba(239, 68, 68, 0.3)",
                color: "var(--c-f87171)",
                padding: "8px 12px",
                borderRadius: 6,
                fontSize: 12.5,
              }}
            >
              {error}
            </div>
          )}

          {/* Customer Type Selector */}
          <div>
            <label style={{ display: "block", fontSize: 12, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
              Customer Type *
            </label>
            <div style={{ display: "flex", gap: 8 }}>
              <button
                type="button"
                onClick={() => setCustomerType("walk_in")}
                style={{
                  flex: 1,
                  padding: "8px 12px",
                  borderRadius: 8,
                  fontSize: 12.5,
                  fontWeight: 600,
                  cursor: "pointer",
                  border: customerType === "walk_in" ? "2px solid var(--c-ffffff)" : "1px solid var(--c-27272e)",
                  background: customerType === "walk_in" ? "rgba(var(--rgb-ov), 0.12)" : "var(--c-0c0c0e)",
                  color: customerType === "walk_in" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
                  transition: "all 120ms ease",
                }}
              >
                Walk-in / One-Time Guest
              </button>
              <button
                type="button"
                onClick={() => setCustomerType("member")}
                style={{
                  flex: 1,
                  padding: "8px 12px",
                  borderRadius: 8,
                  fontSize: 12.5,
                  fontWeight: 600,
                  cursor: "pointer",
                  border: customerType === "member" ? "2px solid var(--c-ffffff)" : "1px solid var(--c-27272e)",
                  background: customerType === "member" ? "rgba(var(--rgb-ov), 0.12)" : "var(--c-0c0c0e)",
                  color: customerType === "member" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
                  transition: "all 120ms ease",
                }}
              >
                Gym Member
              </button>
            </div>
          </div>

          {/* Customer Input Fields */}
          {customerType === "walk_in" ? (
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
              <div>
                <label style={{ display: "block", fontSize: 11.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 4 }}>
                  Customer Full Name *
                </label>
                <input
                  type="text"
                  className="input"
                  placeholder="e.g. Abebe Bikila"
                  value={customerName}
                  onChange={(e) => setCustomerName(e.target.value)}
                  style={{ width: "100%" }}
                  required
                />
              </div>

              <div>
                <label style={{ display: "block", fontSize: 11.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 4 }}>
                  Phone Number (Optional)
                </label>
                <input
                  type="text"
                  className="input"
                  placeholder="0911..."
                  value={customerPhone}
                  onChange={(e) => setCustomerPhone(e.target.value)}
                  style={{ width: "100%" }}
                />
              </div>
            </div>
          ) : (
            <div style={{ background: "var(--c-181820)", padding: "12px 14px", borderRadius: 8, border: "1px solid var(--c-27272e)", display: "flex", flexDirection: "column", gap: 8 }}>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <label style={{ fontSize: 11.5, fontWeight: 600, color: "var(--c-cbd5e1)" }}>
                  Select Member *
                </label>
                {selectedMember && (
                  <span style={{ fontSize: 11.5, color: "var(--c-ffffff)", fontWeight: 600 }}>
                    Selected: {selectedMember.full_name} ({selectedMember.phone_number})
                  </span>
                )}
              </div>

              <input
                type="text"
                className="input"
                placeholder="Search member by name or phone..."
                value={memberSearch}
                onChange={(e) => setMemberSearch(e.target.value)}
                style={{ width: "100%", fontSize: 12.5 }}
              />

              <div style={{ maxHeight: 110, overflowY: "auto", display: "flex", flexDirection: "column", gap: 4 }}>
                {filteredMembers.map((m) => {
                  const isSel = selectedMemberId === m.id;
                  return (
                    <div
                      key={m.id}
                      onClick={() => {
                        setPicked(m);
                        setSelectedMemberId(m.id);
                      }}
                      style={{
                        padding: "6px 10px",
                        borderRadius: 6,
                        cursor: "pointer",
                        background: isSel ? "rgba(var(--rgb-ov), 0.12)" : "var(--c-101014)",
                        border: isSel ? "1px solid var(--c-ffffff)" : "1px solid var(--c-222228)",
                        color: isSel ? "var(--c-ffffff)" : "var(--c-cbd5e1)",
                        display: "flex",
                        justifyContent: "space-between",
                        alignItems: "center",
                        fontSize: 12,
                      }}
                    >
                      <span style={{ fontWeight: isSel ? 700 : 500 }}>{m.full_name}</span>
                      <span style={{ color: "var(--c-94a3b8)", fontSize: 11 }}>{m.phone_number}</span>
                    </div>
                  );
                })}
              </div>
            </div>
          )}

          {/* Offerings Selection (Categorized cards, multi-selection support) */}
          <div>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 6 }}>
              <label style={{ fontSize: 12, fontWeight: 600, color: "var(--c-cbd5e1)" }}>
                Select Offerings *
              </label>
              {selectedServices.length > 0 && (
                <span style={{ fontSize: 11.5, color: "var(--c-ffffff)", fontWeight: 600 }}>
                  {selectedServices.length} selected ({autoTotal} ETB)
                </span>
              )}
            </div>

            {/* Category tabs */}
            <div style={{ display: "flex", gap: 6, overflowX: "auto", paddingBottom: 4, marginBottom: 8 }}>
              {categoryTabs.map((tab) => {
                const isAct = activeCategory === tab.id;
                return (
                  <button
                    key={tab.id}
                    type="button"
                    onClick={() => setActiveCategory(tab.id)}
                    style={{
                      padding: "4px 9px",
                      borderRadius: 14,
                      fontSize: 11,
                      fontWeight: 600,
                      cursor: "pointer",
                      border: isAct ? "1px solid var(--c-ffffff)" : "1px solid var(--c-27272e)",
                      background: isAct ? "rgba(var(--rgb-ov), 0.12)" : "var(--c-0c0c0e)",
                      color: isAct ? "var(--c-ffffff)" : "var(--c-94a3b8)",
                      whiteSpace: "nowrap",
                    }}
                  >
                    {tab.label}
                  </button>
                );
              })}
            </div>

            {/* Services Grid */}
            <div
              style={{
                display: "grid",
                gridTemplateColumns: "repeat(auto-fill, minmax(180px, 1fr))",
                gap: 8,
                maxHeight: 180,
                overflowY: "auto",
                paddingRight: 2,
              }}
            >
              {displayedServices.length === 0 ? (
                <div style={{ padding: "14px", gridColumn: "1 / -1", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 12 }}>
                  No offerings available in this category.
                </div>
              ) : (
                displayedServices.map((s) => {
                  const isSel = selectedServiceIds.includes(s.id);
                  const sponsored = isSponsored("usage_service", s.id);
                  const locked = sponsoredBlocked("usage_service", s.id) && !isSel;
                  return (
                    <div
                      key={s.id}
                      onClick={() => !locked && toggleSelectService(s)}
                      title={locked ? "Sponsored: only an admin, or an account allowed to, can record this" : undefined}
                      style={{
                        padding: "8px 10px",
                        borderRadius: 8,
                        cursor: locked ? "not-allowed" : "pointer",
                        opacity: locked ? 0.5 : 1,
                        border: isSel
                          ? "2px solid var(--c-ffffff)"
                          : sponsored
                            ? "1px solid rgba(251, 191, 36, 0.45)"
                            : "1px solid var(--c-27272e)",
                        background: isSel
                          ? "linear-gradient(135deg, rgba(var(--rgb-ov), 0.08) 0%, var(--c-16161c) 100%)"
                          : "var(--c-0c0c0e)",
                        boxShadow: isSel ? "0 0 14px rgba(var(--rgb-ov), 0.1)" : "none",
                        display: "flex",
                        flexDirection: "column",
                        justifyContent: "space-between",
                        minHeight: 70,
                        transition: "all 100ms ease",
                      }}
                    >
                      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", gap: 4 }}>
                        <span style={{ fontSize: 12, fontWeight: 700, color: isSel ? "var(--c-ffffff)" : "var(--c-e2e8f0)" }}>
                          {s.name}
                        </span>
                        {isSel ? (
                          <span style={{ fontSize: 9.5, fontWeight: 800, background: "var(--c-ffffff)", color: "var(--c-000000)", padding: "1px 5px", borderRadius: 6 }}>
                            Selected
                          </span>
                        ) : (
                          sponsored && <SponsoredBadge style={{ fontSize: 9, padding: "1px 5px" }} />
                        )}
                      </div>
                      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginTop: 6, paddingTop: 4, borderTop: "1px solid rgba(var(--rgb-ov), 0.05)" }}>
                        <span style={{ fontSize: 10, textTransform: "uppercase", color: "var(--c-94a3b8)" }}>
                          {s.category.replace("_", " ")}
                        </span>
                        <span style={{ fontSize: 12, fontWeight: 700, color: "var(--c-ffffff)", fontFamily: "monospace" }}>
                          {s.price} ETB
                        </span>
                      </div>
                    </div>
                  );
                })
              )}
            </div>

            {/* Selected Offerings Quantities Breakdown */}
            {selectedServices.length > 0 && (
              <div
                style={{
                  marginTop: 10,
                  padding: "10px 12px",
                  borderRadius: 8,
                  background: "var(--c-0c0c0e)",
                  border: "1px solid var(--c-222228)",
                  display: "flex",
                  flexDirection: "column",
                  gap: 8,
                }}
              >
                <span style={{ fontSize: 11, fontWeight: 700, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.04em" }}>
                  Selected Items ({selectedServices.length})
                </span>
                <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                  {selectedServices.map((s) => {
                    const qty = quantities[s.id] || 1;
                    return (
                      <div
                        key={s.id}
                        style={{
                          display: "flex",
                          justifyContent: "space-between",
                          alignItems: "center",
                          fontSize: 12,
                          background: "var(--c-141417)",
                          padding: "6px 10px",
                          borderRadius: 6,
                        }}
                      >
                        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                          <span style={{ fontWeight: 600, color: "var(--c-ffffff)" }}>{s.name}</span>
                          <span style={{ color: "var(--c-94a3b8)", fontSize: 11 }}>({s.price} ETB)</span>
                        </div>

                        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                          <div style={{ display: "flex", alignItems: "center", gap: 4 }}>
                            <button
                              type="button"
                              onClick={() => updateQuantity(s.id, -1)}
                              className="button ghost"
                              style={{ width: 22, height: 22, padding: 0, fontSize: 13, borderRadius: 4 }}
                            >
                              -
                            </button>
                            <span style={{ minWidth: 20, textAlign: "center", fontWeight: 700, fontFamily: "monospace", color: "var(--c-ffffff)" }}>
                              {qty}
                            </span>
                            <button
                              type="button"
                              onClick={() => updateQuantity(s.id, 1)}
                              className="button ghost"
                              style={{ width: 22, height: 22, padding: 0, fontSize: 13, borderRadius: 4 }}
                            >
                              +
                            </button>
                          </div>

                          <span style={{ fontWeight: 700, color: "var(--c-4ade80)", minWidth: 60, textAlign: "right", fontFamily: "monospace" }}>
                            {(s.price * qty).toFixed(2)} ETB
                          </span>

                          <button
                            type="button"
                            onClick={() => toggleSelectService(s)}
                            className="button ghost"
                            style={{ padding: "0 4px", fontSize: 11, color: "var(--c-f87171)" }}
                            title="Remove item"
                          >
                            ✕
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            )}
          </div>

          {/* Promotional Discount Selector */}
          {selectedServices.length > 0 && autoTotal > 0 && (
            <DiscountSelector
              targetType="drop_in"
              targetId={selectedServices.length === 1 ? selectedServices[0].id : undefined}
              originalAmount={autoTotal}
              appliedDiscount={appliedDiscount}
              onApplyDiscount={setAppliedDiscount}
            />
          )}

          {/* Date, Total Amount & Payment Method */}
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 10 }}>
            <div>
              <label style={{ display: "block", fontSize: 11.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 4 }}>
                Date ({mode.toUpperCase()}) *
              </label>
              <input
                type="text"
                className="input"
                value={dateInput}
                onChange={(e) => setDateInput(e.target.value)}
                placeholder={mode === "et" ? "DD/MM/YYYY" : "YYYY-MM-DD"}
                style={{ width: "100%" }}
                required
              />
            </div>

            <div>
              <label style={{ display: "block", fontSize: 11.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 4 }}>
                Total (ETB) *
              </label>
              <div
                className="input"
                style={{ width: "100%", fontWeight: 700, fontFamily: "monospace", color: "var(--c-ffffff)" }}
              >
                {totalAmount.toFixed(2)}
              </div>
            </div>

            <div>
              <label style={{ display: "block", fontSize: 11.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 4 }}>
                Payment Method *
              </label>
              <select
                className="input"
                value={paymentMethodId ?? ""}
                onChange={(e) => setPaymentMethodId(e.target.value ? Number(e.target.value) : null)}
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

          {/* Trainer / instructor (optional): anyone on staff, or a typed name. */}
          <div>
            <label style={{ display: "block", fontSize: 11.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 4 }}>
              Trainer / Instructor (Optional)
            </label>
            <TrainerSelect
              source="everyone"
              allowCustom
              value={trainerId}
              onChange={setTrainerId}
              customName={trainerName}
              onCustomNameChange={setTrainerName}
              style={{ width: "100%" }}
            />
          </div>

          {/* Optional Notes / Remarks */}
          <div>
            <label style={{ display: "block", fontSize: 11.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 4 }}>
              Notes / Remark (Optional)
            </label>
            <input
              type="text"
              className="input"
              placeholder="e.g. Locker #18, Guest of member Robel"
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              style={{ width: "100%" }}
            />
          </div>

          {/* Footer */}
          <div
            style={{
              marginTop: 6,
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
              className="button primary"
              disabled={loading || selectedServices.length === 0}
              style={{
                padding: "8px 20px",
                fontWeight: 700,
                background: "var(--c-f1f5f9)",
                color: "var(--c-0f172a)",
              }}
            >
              {loading ? "Recording..." : `Record & Charge (${totalAmount.toFixed(2)} ETB)`}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

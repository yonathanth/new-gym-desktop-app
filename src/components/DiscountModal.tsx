import { useState, useEffect, useMemo } from "react";
import type {
  DiscountDto,
  DiscountTargetDto,
  CreateDiscountInput,
  UpdateDiscountInput,
  ServiceDto,
  AdditionalServiceDto,
  UsageServiceDto,
} from "../api/tauri";
import {
  discountCreate,
  discountUpdate,
  serviceList,
  additionalServiceList,
  usageServiceList,
} from "../api/tauri";
import { useCalendar } from "../CalendarContext";
import { formatDateForInput, parseInputToISO } from "../utils/date";

interface DiscountModalProps {
  open: boolean;
  editingDiscount?: DiscountDto | null;
  onClose: () => void;
  onSaved: () => void;
}

const CATCHY_PREFIXES = ["FIT", "SAVE", "PROMO", "VIP", "DEAL", "SUMMER", "BONUS", "GYM", "SUPER", "FLEX"];
const CATCHY_NUMS = ["10", "15", "20", "25", "30", "50", "100", "200", "500", "777", "888", "2026"];

export default function DiscountModal({
  open,
  editingDiscount,
  onClose,
  onSaved,
}: DiscountModalProps) {
  const { mode: calendarMode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: calendarMode as "gc" | "et" }), [calendarMode]);

  const [code, setCode] = useState("");
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [discountType, setDiscountType] = useState<"percentage" | "flat">("percentage");
  const [value, setValue] = useState("");
  const [startDate, setStartDate] = useState("");
  const [endDate, setEndDate] = useState("");
  const [noExpiry, setNoExpiry] = useState(false);
  const [isActive, setIsActive] = useState(true);
  const [maxUses, setMaxUses] = useState("");
  const [appliesToAll, setAppliesToAll] = useState(true);

  // Targets
  const [selectedTargets, setSelectedTargets] = useState<DiscountTargetDto[]>([]);
  const [targetTab, setTargetTab] = useState<"membership" | "addon" | "drop_in">("membership");

  // Offerings catalog
  const [memberships, setMemberships] = useState<ServiceDto[]>([]);
  const [addons, setAddons] = useState<AdditionalServiceDto[]>([]);
  const [dropIns, setDropIns] = useState<UsageServiceDto[]>([]);

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;

    // Load available offerings for targeting
    Promise.all([serviceList(), additionalServiceList(), usageServiceList()])
      .then(([mList, aList, dList]) => {
        setMemberships(Array.isArray(mList) ? mList : []);
        setAddons(Array.isArray(aList) ? aList : []);
        setDropIns(Array.isArray(dList) ? dList : []);
      })
      .catch((e) => console.error("Failed to load services for discount targets:", e));

    if (editingDiscount) {
      setCode(editingDiscount.code);
      setName(editingDiscount.name);
      setDescription(editingDiscount.description || "");
      setDiscountType(editingDiscount.discount_type);
      setValue(String(editingDiscount.value));
      setStartDate(
        editingDiscount.start_date
          ? formatDateForInput(editingDiscount.start_date, calendar)
          : ""
      );
      setEndDate(
        editingDiscount.end_date
          ? formatDateForInput(editingDiscount.end_date, calendar)
          : ""
      );
      setNoExpiry(!editingDiscount.end_date);
      setIsActive(editingDiscount.is_active);
      setMaxUses(editingDiscount.max_uses != null ? String(editingDiscount.max_uses) : "");
      setAppliesToAll(editingDiscount.applies_to_all);
      setSelectedTargets(editingDiscount.targets || []);
    } else {
      // Default new discount
      generateCatchyCode();
      setName("");
      setDescription("");
      setDiscountType("percentage");
      setValue("15");
      // Must match what parseInputToISO reads back. formatDate is for display and
      // in Ethiopian mode returns text like "10 Meskerem 2018", which never parses.
      setStartDate(formatDateForInput(new Date(), calendar));
      setEndDate("");
      setNoExpiry(true);
      setIsActive(true);
      setMaxUses("");
      setAppliesToAll(true);
      setSelectedTargets([]);
    }
    setError(null);
  }, [open, editingDiscount, calendarMode]);

  const generateCatchyCode = () => {
    const prefix = CATCHY_PREFIXES[Math.floor(Math.random() * CATCHY_PREFIXES.length)];
    const num = CATCHY_NUMS[Math.floor(Math.random() * CATCHY_NUMS.length)];
    setCode(`${prefix}-${num}`);
  };

  if (!open) return null;

  const isTargetSelected = (type: "membership" | "addon" | "drop_in", id: number) => {
    return selectedTargets.some((t) => t.target_type === type && t.target_id === id);
  };

  const toggleTarget = (type: "membership" | "addon" | "drop_in", id: number) => {
    if (isTargetSelected(type, id)) {
      setSelectedTargets(
        selectedTargets.filter((t) => !(t.target_type === type && t.target_id === id))
      );
    } else {
      setSelectedTargets([...selectedTargets, { target_type: type, target_id: id }]);
    }
  };

  const selectAllInTab = (type: "membership" | "addon" | "drop_in") => {
    let ids: number[] = [];
    if (type === "membership") ids = memberships.map((m) => m.id);
    if (type === "addon") ids = addons.map((a) => a.id);
    if (type === "drop_in") ids = dropIns.map((d) => d.id);

    const otherTargets = selectedTargets.filter((t) => t.target_type !== type);
    const newTabTargets = ids.map((id) => ({ target_type: type, target_id: id }));
    setSelectedTargets([...otherTargets, ...newTabTargets]);
  };

  const deselectAllInTab = (type: "membership" | "addon" | "drop_in") => {
    setSelectedTargets(selectedTargets.filter((t) => t.target_type !== type));
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);

    const cleanCode = code.trim().toUpperCase();
    if (!cleanCode) {
      setError("Discount code is required.");
      return;
    }

    const cleanName = name.trim();
    if (!cleanName) {
      setError("Discount name is required.");
      return;
    }

    const valNum = parseFloat(value);
    if (isNaN(valNum) || valNum <= 0) {
      setError("Please enter a valid positive discount value.");
      return;
    }

    if (discountType === "percentage" && valNum > 100) {
      setError("Percentage discount cannot exceed 100%.");
      return;
    }

    let startIso: string | null = null;
    if (startDate.trim()) {
      startIso = parseInputToISO(startDate, calendar);
      if (!startIso) {
        setError("Invalid start date format.");
        return;
      }
    }

    let endIso: string | null = null;
    if (!noExpiry && endDate.trim()) {
      endIso = parseInputToISO(endDate, calendar);
      if (!endIso) {
        setError("Invalid end date format.");
        return;
      }
      if (startIso && new Date(startIso) > new Date(endIso)) {
        setError("Start date cannot be after end date.");
        return;
      }
    }

    const maxUsesNum = maxUses.trim() ? parseInt(maxUses, 10) : null;
    if (maxUses.trim() && (isNaN(maxUsesNum!) || maxUsesNum! < 1)) {
      setError("Max uses must be a positive integer.");
      return;
    }

    if (!appliesToAll && selectedTargets.length === 0) {
      setError("Please select at least one service target, or choose 'Applies to All Offerings'.");
      return;
    }

    const fullStartIso = startIso
      ? startIso.includes("T")
        ? startIso
        : `${startIso}T00:00:00.000Z`
      : null;
    const fullEndIso = endIso
      ? endIso.includes("T")
        ? endIso
        : `${endIso}T23:59:59.999Z`
      : null;

    setLoading(true);
    try {
      if (editingDiscount) {
        const updatePayload: UpdateDiscountInput = {
          code: cleanCode,
          name: cleanName,
          description: description.trim() || null,
          discount_type: discountType,
          value: valNum,
          start_date: fullStartIso,
          end_date: fullEndIso,
          is_active: isActive,
          max_uses: maxUsesNum,
          applies_to_all: appliesToAll,
          targets: appliesToAll ? [] : selectedTargets,
        };
        await discountUpdate(editingDiscount.id, updatePayload);
      } else {
        const createPayload: CreateDiscountInput = {
          code: cleanCode,
          name: cleanName,
          description: description.trim() || null,
          discount_type: discountType,
          value: valNum,
          start_date: fullStartIso,
          end_date: fullEndIso,
          max_uses: maxUsesNum,
          applies_to_all: appliesToAll,
          targets: appliesToAll ? [] : selectedTargets,
        };
        await discountCreate(createPayload);
      }
      onSaved();
      onClose();
    } catch (err: any) {
      setError(err?.message || (typeof err === "string" ? err : "Failed to save discount"));
    } finally {
      setLoading(false);
    }
  };

  return (
    <div
      className="modal-backdrop"
      style={{
        position: "fixed",
        inset: 0,
        backgroundColor: "rgba(var(--rgb-shade), calc(0.75 * var(--shade-k)))",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        zIndex: 1000,
        padding: 16,
      }}
      onClick={onClose}
    >
      <div
        className="modal-content"
        style={{
          background: "var(--c-121214)",
          border: "1px solid var(--c-27272a)",
          borderRadius: 12,
          width: "100%",
          maxWidth: 620,
          maxHeight: "90vh",
          display: "flex",
          flexDirection: "column",
          overflow: "hidden",
          boxShadow: "0 25px 50px -12px rgba(var(--rgb-shade), calc(0.5 * var(--shade-k)))",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div
          style={{
            padding: "16px 20px",
            borderBottom: "1px solid var(--c-27272a)",
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
          }}
        >
          <div>
            <h3 style={{ margin: 0, fontSize: 16, fontWeight: 600, color: "var(--c-ffffff)" }}>
              {editingDiscount ? "Edit Discount" : "Create New Discount"}
            </h3>
            <div style={{ fontSize: 12, color: "var(--c-a1a1aa)", marginTop: 2 }}>
              Define promotional pricing rules across memberships, subscriptions, or drop-ins
            </div>
          </div>
          <button
            onClick={onClose}
            style={{
              background: "transparent",
              border: "none",
              color: "var(--c-a1a1aa)",
              cursor: "pointer",
              fontSize: 18,
            }}
          >
            ✕
          </button>
        </div>

        {/* Scrollable Form Body */}
        <form onSubmit={handleSubmit} style={{ overflowY: "auto", padding: "18px 20px", display: "flex", flexDirection: "column", gap: 14 }}>
          {error && (
            <div
              style={{
                padding: "10px 14px",
                background: "rgba(239, 68, 68, 0.12)",
                border: "1px solid rgba(239, 68, 68, 0.3)",
                borderRadius: 8,
                color: "var(--c-fca5a5)",
                fontSize: 13,
              }}
            >
              {error}
            </div>
          )}

          {/* Code & Generate Button */}
          <div>
            <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
              Discount Code / Unique Number *
            </label>
            <div style={{ display: "flex", gap: 8 }}>
              <input
                type="text"
                className="input"
                value={code}
                onChange={(e) => setCode(e.target.value.toUpperCase())}
                placeholder="e.g. SUMMER20, FIT-101, 8820"
                style={{
                  flex: 1,
                  fontFamily: "monospace",
                  fontWeight: 700,
                  letterSpacing: "0.05em",
                  fontSize: 14,
                  textTransform: "uppercase",
                }}
                required
              />
              <button
                type="button"
                className="button ghost"
                onClick={generateCatchyCode}
                title="Generate a catchy unique code"
                style={{
                  fontSize: 12,
                  padding: "0 12px",
                  whiteSpace: "nowrap",
                  color: "var(--c-ffffff)",
                  borderColor: "var(--c-3f3f46)",
                }}
              >
                Generate Code
              </button>
            </div>
          </div>

          {/* Name & Description */}
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
            <div>
              <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
                Promotion Name *
              </label>
              <input
                type="text"
                className="input"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="e.g. Summer Promo 20%"
                required
              />
            </div>
            <div>
              <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
                Description (Optional)
              </label>
              <input
                type="text"
                className="input"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                placeholder="e.g. Special student holiday discount"
              />
            </div>
          </div>

          {/* Type & Value */}
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
            <div>
              <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
                Discount Type *
              </label>
              <div style={{ display: "flex", gap: 6 }}>
                <button
                  type="button"
                  onClick={() => setDiscountType("percentage")}
                  style={{
                    flex: 1,
                    padding: "8px",
                    borderRadius: 6,
                    fontSize: 13,
                    fontWeight: 600,
                    cursor: "pointer",
                    background: discountType === "percentage" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
                    color: discountType === "percentage" ? "var(--c-ffffff)" : "var(--c-a1a1aa)",
                    border: discountType === "percentage" ? "1px solid var(--c-ffffff)" : "1px solid var(--c-27272a)",
                  }}
                >
                  % Percentage
                </button>
                <button
                  type="button"
                  onClick={() => setDiscountType("flat")}
                  style={{
                    flex: 1,
                    padding: "8px",
                    borderRadius: 6,
                    fontSize: 13,
                    fontWeight: 600,
                    cursor: "pointer",
                    background: discountType === "flat" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
                    color: discountType === "flat" ? "var(--c-ffffff)" : "var(--c-a1a1aa)",
                    border: discountType === "flat" ? "1px solid var(--c-ffffff)" : "1px solid var(--c-27272a)",
                  }}
                >
                  ETB Flat Money
                </button>
              </div>
            </div>

            <div>
              <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
                Discount Value ({discountType === "percentage" ? "%" : "ETB"}) *
              </label>
              <div style={{ position: "relative" }}>
                <input
                  type="number"
                  step="any"
                  min="0.1"
                  max={discountType === "percentage" ? "100" : undefined}
                  className="input"
                  value={value}
                  onChange={(e) => setValue(e.target.value)}
                  placeholder={discountType === "percentage" ? "e.g. 20" : "e.g. 500"}
                  required
                  style={{ paddingRight: 40 }}
                />
                <span
                  style={{
                    position: "absolute",
                    right: 12,
                    top: "50%",
                    transform: "translateY(-50%)",
                    fontSize: 12,
                    color: "var(--c-a1a1aa)",
                    fontWeight: 600,
                  }}
                >
                  {discountType === "percentage" ? "%" : "ETB"}
                </span>
              </div>
            </div>
          </div>

          {/* Dates & Expiration */}
          <div style={{ background: "rgba(var(--rgb-ov), 0.02)", padding: 12, borderRadius: 8, border: "1px solid var(--c-27272a)" }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 8 }}>
              <span style={{ fontSize: 12.5, fontWeight: 600, color: "var(--c-ffffff)" }}>
                Validity Period ({calendarMode.toUpperCase()})
              </span>
              <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--c-a1a1aa)", cursor: "pointer" }}>
                <input
                  type="checkbox"
                  checked={noExpiry}
                  onChange={(e) => setNoExpiry(e.target.checked)}
                />
                No Expiration Date
              </label>
            </div>

            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
              <div>
                <label className="label" style={{ fontSize: 11, marginBottom: 2, display: "block", color: "var(--c-a1a1aa)" }}>
                  Start Date
                </label>
                <input
                  type="text"
                  className="input"
                  value={startDate}
                  onChange={(e) => setStartDate(e.target.value)}
                  placeholder={calendarMode === "et" ? "YYYY-MM-DD (ET)" : "YYYY-MM-DD"}
                />
              </div>
              <div>
                <label className="label" style={{ fontSize: 11, marginBottom: 2, display: "block", color: "var(--c-a1a1aa)" }}>
                  End Date / Expiry
                </label>
                <input
                  type="text"
                  className="input"
                  disabled={noExpiry}
                  value={noExpiry ? "Never Expires" : endDate}
                  onChange={(e) => setEndDate(e.target.value)}
                  placeholder={calendarMode === "et" ? "YYYY-MM-DD (ET)" : "YYYY-MM-DD"}
                  style={{ opacity: noExpiry ? 0.5 : 1 }}
                />
              </div>
            </div>
          </div>

          {/* Max Uses & Active Status */}
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
            <div>
              <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
                Usage Limit (Optional)
              </label>
              <input
                type="number"
                min="1"
                className="input"
                value={maxUses}
                onChange={(e) => setMaxUses(e.target.value)}
                placeholder="Unlimited claims"
              />
            </div>
            {editingDiscount && (
              <div>
                <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
                  Status
                </label>
                <label
                  style={{
                    display: "flex",
                    alignItems: "center",
                    gap: 8,
                    height: 38,
                    cursor: "pointer",
                    color: isActive ? "var(--c-4ade80)" : "var(--c-f87171)",
                    fontSize: 13,
                    fontWeight: 600,
                  }}
                >
                  <input
                    type="checkbox"
                    checked={isActive}
                    onChange={(e) => setIsActive(e.target.checked)}
                  />
                  {isActive ? "Active Promotion" : "Disabled / Inactive"}
                </label>
              </div>
            )}
          </div>

          {/* Applicable Offerings / Targeting */}
          <div style={{ background: "rgba(var(--rgb-ov), 0.02)", padding: 12, borderRadius: 8, border: "1px solid var(--c-27272a)" }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 10 }}>
              <span style={{ fontSize: 12.5, fontWeight: 600, color: "var(--c-ffffff)" }}>
                Applicable Offerings
              </span>
              <div style={{ display: "flex", gap: 12, fontSize: 12 }}>
                <label style={{ display: "flex", alignItems: "center", gap: 6, cursor: "pointer", color: appliesToAll ? "var(--c-ffffff)" : "var(--c-a1a1aa)" }}>
                  <input
                    type="radio"
                    name="appliesTo"
                    checked={appliesToAll}
                    onChange={() => setAppliesToAll(true)}
                  />
                  All Services
                </label>
                <label style={{ display: "flex", alignItems: "center", gap: 6, cursor: "pointer", color: !appliesToAll ? "var(--c-ffffff)" : "var(--c-a1a1aa)" }}>
                  <input
                    type="radio"
                    name="appliesTo"
                    checked={!appliesToAll}
                    onChange={() => setAppliesToAll(false)}
                  />
                  Specific Services ({selectedTargets.length})
                </label>
              </div>
            </div>

            {!appliesToAll && (
              <div>
                {/* Target Tabs */}
                <div style={{ display: "flex", borderBottom: "1px solid var(--c-27272a)", marginBottom: 10 }}>
                  <button
                    type="button"
                    onClick={() => setTargetTab("membership")}
                    style={{
                      background: "none",
                      border: "none",
                      borderBottom: targetTab === "membership" ? "2px solid var(--c-ffffff)" : "2px solid transparent",
                      color: targetTab === "membership" ? "var(--c-ffffff)" : "var(--c-a1a1aa)",
                      padding: "6px 12px",
                      fontSize: 12,
                      fontWeight: 600,
                      cursor: "pointer",
                    }}
                  >
                    Memberships ({memberships.length})
                  </button>
                  <button
                    type="button"
                    onClick={() => setTargetTab("addon")}
                    style={{
                      background: "none",
                      border: "none",
                      borderBottom: targetTab === "addon" ? "2px solid var(--c-ffffff)" : "2px solid transparent",
                      color: targetTab === "addon" ? "var(--c-ffffff)" : "var(--c-a1a1aa)",
                      padding: "6px 12px",
                      fontSize: 12,
                      fontWeight: 600,
                      cursor: "pointer",
                    }}
                  >
                    More Subscriptions ({addons.length})
                  </button>
                  <button
                    type="button"
                    onClick={() => setTargetTab("drop_in")}
                    style={{
                      background: "none",
                      border: "none",
                      borderBottom: targetTab === "drop_in" ? "2px solid var(--c-ffffff)" : "2px solid transparent",
                      color: targetTab === "drop_in" ? "var(--c-ffffff)" : "var(--c-a1a1aa)",
                      padding: "6px 12px",
                      fontSize: 12,
                      fontWeight: 600,
                      cursor: "pointer",
                    }}
                  >
                    Drop-Ins ({dropIns.length})
                  </button>

                  <div style={{ marginLeft: "auto", display: "flex", gap: 8, alignItems: "center" }}>
                    <button
                      type="button"
                      onClick={() => selectAllInTab(targetTab)}
                      style={{ background: "none", border: "none", color: "var(--c-38bdf8)", cursor: "pointer", fontSize: 11 }}
                    >
                      Select All
                    </button>
                    <button
                      type="button"
                      onClick={() => deselectAllInTab(targetTab)}
                      style={{ background: "none", border: "none", color: "var(--c-a1a1aa)", cursor: "pointer", fontSize: 11 }}
                    >
                      Clear
                    </button>
                  </div>
                </div>

                {/* Offerings Checkboxes Grid */}
                <div
                  style={{
                    maxHeight: 140,
                    overflowY: "auto",
                    display: "grid",
                    gridTemplateColumns: "1fr 1fr",
                    gap: 6,
                    padding: 4,
                  }}
                >
                  {targetTab === "membership" &&
                    memberships.map((m) => {
                      const checked = isTargetSelected("membership", m.id);
                      return (
                        <label
                          key={m.id}
                          style={{
                            display: "flex",
                            alignItems: "center",
                            gap: 8,
                            padding: "6px 8px",
                            borderRadius: 6,
                            background: checked ? "rgba(var(--rgb-ov), 0.08)" : "rgba(var(--rgb-ov), 0.02)",
                            border: checked ? "1px solid var(--c-ffffff)" : "1px solid var(--c-27272a)",
                            cursor: "pointer",
                            fontSize: 12,
                            color: checked ? "var(--c-ffffff)" : "var(--c-d4d4d8)",
                          }}
                        >
                          <input
                            type="checkbox"
                            checked={checked}
                            onChange={() => toggleTarget("membership", m.id)}
                          />
                          <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                            {m.name} ({m.price} ETB)
                          </span>
                        </label>
                      );
                    })}

                  {targetTab === "addon" &&
                    addons.map((a) => {
                      const checked = isTargetSelected("addon", a.id);
                      return (
                        <label
                          key={a.id}
                          style={{
                            display: "flex",
                            alignItems: "center",
                            gap: 8,
                            padding: "6px 8px",
                            borderRadius: 6,
                            background: checked ? "rgba(var(--rgb-ov), 0.08)" : "rgba(var(--rgb-ov), 0.02)",
                            border: checked ? "1px solid var(--c-ffffff)" : "1px solid var(--c-27272a)",
                            cursor: "pointer",
                            fontSize: 12,
                            color: checked ? "var(--c-ffffff)" : "var(--c-d4d4d8)",
                          }}
                        >
                          <input
                            type="checkbox"
                            checked={checked}
                            onChange={() => toggleTarget("addon", a.id)}
                          />
                          <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                            {a.name} ({a.price} ETB)
                          </span>
                        </label>
                      );
                    })}

                  {targetTab === "drop_in" &&
                    dropIns.map((d) => {
                      const checked = isTargetSelected("drop_in", d.id);
                      return (
                        <label
                          key={d.id}
                          style={{
                            display: "flex",
                            alignItems: "center",
                            gap: 8,
                            padding: "6px 8px",
                            borderRadius: 6,
                            background: checked ? "rgba(var(--rgb-ov), 0.08)" : "rgba(var(--rgb-ov), 0.02)",
                            border: checked ? "1px solid var(--c-ffffff)" : "1px solid var(--c-27272a)",
                            cursor: "pointer",
                            fontSize: 12,
                            color: checked ? "var(--c-ffffff)" : "var(--c-d4d4d8)",
                          }}
                        >
                          <input
                            type="checkbox"
                            checked={checked}
                            onChange={() => toggleTarget("drop_in", d.id)}
                          />
                          <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                            {d.name} ({d.price} ETB)
                          </span>
                        </label>
                      );
                    })}
                </div>
              </div>
            )}
          </div>

          {/* Footer Actions */}
          <div
            style={{
              display: "flex",
              justifyContent: "flex-end",
              gap: 10,
              paddingTop: 10,
              borderTop: "1px solid var(--c-27272a)",
              marginTop: 4,
            }}
          >
            <button
              type="button"
              className="button ghost"
              onClick={onClose}
              disabled={loading}
              style={{ fontSize: 13, padding: "8px 16px" }}
            >
              Cancel
            </button>
            <button
              type="submit"
              className="button"
              disabled={loading}
              style={{
                fontSize: 13,
                padding: "8px 20px",
                background: "var(--c-ffffff)",
                color: "var(--c-000000)",
                fontWeight: 600,
                border: "none",
              }}
            >
              {loading ? "Saving..." : editingDiscount ? "Save Changes" : "Create Discount"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

import { useState, useEffect } from "react";
import type {
  FinanceCutDto,
  FinanceCutTargetDto,
  CreateFinanceCutInput,
  UpdateFinanceCutInput,
  ServiceDto,
  AdditionalServiceDto,
  UsageServiceDto,
} from "../api/tauri";
import {
  financeCutCreate,
  financeCutUpdate,
  serviceList,
  additionalServiceList,
  usageServiceList,
} from "../api/tauri";

interface FinanceCutModalProps {
  open: boolean;
  editingCut?: FinanceCutDto | null;
  onClose: () => void;
  onSaved: () => void;
}

export default function FinanceCutModal({
  open,
  editingCut,
  onClose,
  onSaved,
}: FinanceCutModalProps) {
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [cutType, setCutType] = useState<"percentage" | "flat">("percentage");
  const [value, setValue] = useState("");
  const [appliesToAll, setAppliesToAll] = useState(true);
  const [isActive, setIsActive] = useState(true);

  // Targets state
  const [selectedTargets, setSelectedTargets] = useState<FinanceCutTargetDto[]>([]);
  const [targetCategoryTab, setTargetCategoryTab] = useState<"membership" | "addon" | "drop_in">("membership");

  // Catalogs
  const [memberships, setMemberships] = useState<ServiceDto[]>([]);
  const [addons, setAddons] = useState<AdditionalServiceDto[]>([]);
  const [dropIns, setDropIns] = useState<UsageServiceDto[]>([]);
  const [loadingCatalogs, setLoadingCatalogs] = useState(false);

  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      setLoadingCatalogs(true);
      Promise.all([
        serviceList().catch(() => []),
        additionalServiceList().catch(() => []),
        usageServiceList().catch(() => []),
      ]).then(([mList, aList, dList]) => {
        setMemberships(Array.isArray(mList) ? mList : []);
        setAddons(Array.isArray(aList) ? aList : []);
        setDropIns(Array.isArray(dList) ? dList : []);
        setLoadingCatalogs(false);
      });
    }
  }, [open]);

  useEffect(() => {
    if (editingCut) {
      setName(editingCut.name);
      setDescription(editingCut.description || "");
      setCutType(editingCut.cut_type);
      setValue(String(editingCut.value));
      setAppliesToAll(editingCut.applies_to_all);
      setIsActive(editingCut.is_active);
      setSelectedTargets(editingCut.targets || []);
    } else {
      setName("");
      setDescription("");
      setCutType("percentage");
      setValue("");
      setAppliesToAll(true);
      setIsActive(true);
      setSelectedTargets([]);
    }
    setError(null);
  }, [editingCut, open]);

  if (!open) return null;

  const toggleTarget = (targetType: "membership" | "addon" | "drop_in", targetId: number) => {
    setSelectedTargets((prev) => {
      const exists = prev.some((t) => t.target_type === targetType && t.target_id === targetId);
      if (exists) {
        return prev.filter((t) => !(t.target_type === targetType && t.target_id === targetId));
      } else {
        return [...prev, { target_type: targetType, target_id: targetId }];
      }
    });
  };

  const isTargetSelected = (targetType: "membership" | "addon" | "drop_in", targetId: number) => {
    return selectedTargets.some((t) => t.target_type === targetType && t.target_id === targetId);
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);

    const trimmedName = name.trim();
    if (!trimmedName) {
      setError("Please enter a cut or tax name.");
      return;
    }

    const numVal = parseFloat(value);
    if (isNaN(numVal) || numVal <= 0) {
      setError("Please enter a valid numeric value greater than 0.");
      return;
    }

    if (cutType === "percentage" && numVal > 100) {
      setError("Percentage cut cannot exceed 100%.");
      return;
    }

    if (!appliesToAll && selectedTargets.length === 0) {
      setError("Please select at least one specific offering, or set 'Applies to All Services'.");
      return;
    }

    setSaving(true);
    try {
      if (editingCut) {
        const input: UpdateFinanceCutInput = {
          name: trimmedName,
          description: description.trim() || undefined,
          cut_type: cutType,
          value: numVal,
          applies_to_all: appliesToAll,
          is_active: isActive,
          targets: appliesToAll ? [] : selectedTargets,
        };
        await financeCutUpdate(editingCut.id, input);
      } else {
        const input: CreateFinanceCutInput = {
          name: trimmedName,
          description: description.trim() || undefined,
          cut_type: cutType,
          value: numVal,
          applies_to_all: appliesToAll,
          is_active: isActive,
          targets: appliesToAll ? [] : selectedTargets,
        };
        await financeCutCreate(input);
      }
      onSaved();
      onClose();
    } catch (err: any) {
      setError(err?.message || String(err) || "Failed to save finance cut");
    } finally {
      setSaving(false);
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
        zIndex: 1000,
        padding: 20,
      }}
      onClick={onClose}
    >
      <div
        style={{
          background: "var(--c-18181b)",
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
              {editingCut ? "Edit Finance Cut / Tax" : "Add Finance Cut / Tax"}
            </h3>
            <div style={{ fontSize: 12, color: "var(--c-a1a1aa)", marginTop: 2 }}>
              Configure revenue shares, VAT, platform commissions, or trainer splits
            </div>
          </div>
          <button
            type="button"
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

        {/* Form Body */}
        <form
          onSubmit={handleSubmit}
          style={{
            overflowY: "auto",
            padding: "20px",
            display: "flex",
            flexDirection: "column",
            gap: 16,
          }}
        >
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

          {/* Cut Name */}
          <div>
            <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
              Cut / Tax Name *
            </label>
            <input
              type="text"
              className="input"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. VAT (15%), Boxing Partner Cut, Trainer Commission"
              style={{ width: "100%", fontSize: 13 }}
              required
            />
          </div>

          {/* Description */}
          <div>
            <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
              Description / Notes (Optional)
            </label>
            <input
              type="text"
              className="input"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="e.g. 15% standard sales tax deducted from gross revenue"
              style={{ width: "100%", fontSize: 13 }}
            />
          </div>

          {/* Deduction Type & Value */}
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1.2fr", gap: 12 }}>
            <div>
              <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
                Deduction Type *
              </label>
              <div style={{ display: "flex", gap: 6 }}>
                <button
                  type="button"
                  onClick={() => setCutType("percentage")}
                  style={{
                    flex: 1,
                    padding: "8px 12px",
                    borderRadius: 6,
                    border: cutType === "percentage" ? "1px solid var(--c-3b82f6)" : "1px solid var(--c-3f3f46)",
                    background: cutType === "percentage" ? "rgba(59, 130, 246, 0.2)" : "rgba(var(--rgb-ov), 0.03)",
                    color: cutType === "percentage" ? "var(--c-93c5fd)" : "var(--c-d4d4d8)",
                    fontSize: 12,
                    fontWeight: 600,
                    cursor: "pointer",
                  }}
                >
                  Percentage (%)
                </button>
                <button
                  type="button"
                  onClick={() => setCutType("flat")}
                  style={{
                    flex: 1,
                    padding: "8px 12px",
                    borderRadius: 6,
                    border: cutType === "flat" ? "1px solid var(--c-3b82f6)" : "1px solid var(--c-3f3f46)",
                    background: cutType === "flat" ? "rgba(59, 130, 246, 0.2)" : "rgba(var(--rgb-ov), 0.03)",
                    color: cutType === "flat" ? "var(--c-93c5fd)" : "var(--c-d4d4d8)",
                    fontSize: 12,
                    fontWeight: 600,
                    cursor: "pointer",
                  }}
                >
                  Flat (ETB)
                </button>
              </div>
            </div>

            <div>
              <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
                {cutType === "percentage" ? "Percentage Rate (%) *" : "Flat Deduction Amount (ETB) *"}
              </label>
              <input
                type="number"
                step="any"
                min="0"
                max={cutType === "percentage" ? "100" : undefined}
                className="input"
                value={value}
                onChange={(e) => setValue(e.target.value)}
                placeholder={cutType === "percentage" ? "e.g. 15 for 15%" : "e.g. 200 for 200 ETB"}
                style={{ width: "100%", fontSize: 13 }}
                required
              />
            </div>
          </div>

          {/* Applies To Scope */}
          <div>
            <label className="label" style={{ fontSize: 12, marginBottom: 8, display: "block", color: "var(--c-e4e4e7)" }}>
              Applicable Scope *
            </label>
            <div style={{ display: "flex", gap: 12, marginBottom: 12 }}>
              <label
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 8,
                  fontSize: 13,
                  color: "var(--c-ffffff)",
                  cursor: "pointer",
                  padding: "8px 14px",
                  background: appliesToAll ? "rgba(var(--rgb-green), 0.12)" : "rgba(var(--rgb-ov), 0.03)",
                  border: appliesToAll ? "1px solid rgba(var(--rgb-green), 0.3)" : "1px solid var(--c-3f3f46)",
                  borderRadius: 6,
                  flex: 1,
                }}
              >
                <input
                  type="radio"
                  name="scope"
                  checked={appliesToAll}
                  onChange={() => setAppliesToAll(true)}
                  style={{ accentColor: "var(--c-4ade80)" }}
                />
                <div>
                  <div style={{ fontWeight: 600 }}>All Services (Universal)</div>
                  <div style={{ fontSize: 11, color: "var(--c-a1a1aa)" }}>Applies to all income payments</div>
                </div>
              </label>

              <label
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 8,
                  fontSize: 13,
                  color: "var(--c-ffffff)",
                  cursor: "pointer",
                  padding: "8px 14px",
                  background: !appliesToAll ? "rgba(59, 130, 246, 0.12)" : "rgba(var(--rgb-ov), 0.03)",
                  border: !appliesToAll ? "1px solid rgba(59, 130, 246, 0.3)" : "1px solid var(--c-3f3f46)",
                  borderRadius: 6,
                  flex: 1,
                }}
              >
                <input
                  type="radio"
                  name="scope"
                  checked={!appliesToAll}
                  onChange={() => setAppliesToAll(false)}
                  style={{ accentColor: "var(--c-3b82f6)" }}
                />
                <div>
                  <div style={{ fontWeight: 600 }}>Specific Offerings</div>
                  <div style={{ fontSize: 11, color: "var(--c-a1a1aa)" }}>Selected packages / services only</div>
                </div>
              </label>
            </div>

            {/* Targeted offerings checklist */}
            {!appliesToAll && (
              <div
                style={{
                  background: "var(--c-141417)",
                  border: "1px solid var(--c-27272e)",
                  borderRadius: 8,
                  padding: 12,
                }}
              >
                {/* Offering Tabs */}
                <div style={{ display: "flex", gap: 6, borderBottom: "1px solid var(--c-27272a)", paddingBottom: 8, marginBottom: 10 }}>
                  <button
                    type="button"
                    onClick={() => setTargetCategoryTab("membership")}
                    style={{
                      background: targetCategoryTab === "membership" ? "rgba(var(--rgb-ov), 0.1)" : "transparent",
                      border: "none",
                      color: targetCategoryTab === "membership" ? "var(--c-ffffff)" : "var(--c-a1a1aa)",
                      padding: "4px 10px",
                      borderRadius: 4,
                      fontSize: 12,
                      fontWeight: 600,
                      cursor: "pointer",
                    }}
                  >
                    Memberships ({memberships.length})
                  </button>
                  <button
                    type="button"
                    onClick={() => setTargetCategoryTab("addon")}
                    style={{
                      background: targetCategoryTab === "addon" ? "rgba(var(--rgb-ov), 0.1)" : "transparent",
                      border: "none",
                      color: targetCategoryTab === "addon" ? "var(--c-ffffff)" : "var(--c-a1a1aa)",
                      padding: "4px 10px",
                      borderRadius: 4,
                      fontSize: 12,
                      fontWeight: 600,
                      cursor: "pointer",
                    }}
                  >
                    Add-Ons ({addons.length})
                  </button>
                  <button
                    type="button"
                    onClick={() => setTargetCategoryTab("drop_in")}
                    style={{
                      background: targetCategoryTab === "drop_in" ? "rgba(var(--rgb-ov), 0.1)" : "transparent",
                      border: "none",
                      color: targetCategoryTab === "drop_in" ? "var(--c-ffffff)" : "var(--c-a1a1aa)",
                      padding: "4px 10px",
                      borderRadius: 4,
                      fontSize: 12,
                      fontWeight: 600,
                      cursor: "pointer",
                    }}
                  >
                    Drop-Ins ({dropIns.length})
                  </button>
                </div>

                {/* Offering List */}
                <div style={{ maxHeight: 180, overflowY: "auto", display: "flex", flexDirection: "column", gap: 6 }}>
                  {loadingCatalogs ? (
                    <div style={{ color: "var(--c-a1a1aa)", fontSize: 12, padding: 8 }}>Loading offerings...</div>
                  ) : targetCategoryTab === "membership" ? (
                    memberships.length === 0 ? (
                      <div style={{ color: "var(--c-a1a1aa)", fontSize: 12, padding: 8 }}>No memberships found</div>
                    ) : (
                      memberships.map((m) => {
                        const checked = isTargetSelected("membership", m.id);
                        return (
                          <label
                            key={m.id}
                            style={{
                              display: "flex",
                              justifyContent: "space-between",
                              alignItems: "center",
                              padding: "6px 10px",
                              borderRadius: 4,
                              background: checked ? "rgba(59, 130, 246, 0.1)" : "rgba(var(--rgb-ov), 0.02)",
                              cursor: "pointer",
                              fontSize: 12.5,
                              color: checked ? "var(--c-ffffff)" : "var(--c-d4d4d8)",
                            }}
                          >
                            <span style={{ display: "flex", alignItems: "center", gap: 8 }}>
                              <input
                                type="checkbox"
                                checked={checked}
                                onChange={() => toggleTarget("membership", m.id)}
                                style={{ accentColor: "var(--c-3b82f6)" }}
                              />
                              {m.name}
                            </span>
                            <span style={{ color: "var(--c-a1a1aa)", fontFamily: "monospace" }}>{m.price} ETB</span>
                          </label>
                        );
                      })
                    )
                  ) : targetCategoryTab === "addon" ? (
                    addons.length === 0 ? (
                      <div style={{ color: "var(--c-a1a1aa)", fontSize: 12, padding: 8 }}>No add-on subscriptions found</div>
                    ) : (
                      addons.map((a) => {
                        const checked = isTargetSelected("addon", a.id);
                        return (
                          <label
                            key={a.id}
                            style={{
                              display: "flex",
                              justifyContent: "space-between",
                              alignItems: "center",
                              padding: "6px 10px",
                              borderRadius: 4,
                              background: checked ? "rgba(59, 130, 246, 0.1)" : "rgba(var(--rgb-ov), 0.02)",
                              cursor: "pointer",
                              fontSize: 12.5,
                              color: checked ? "var(--c-ffffff)" : "var(--c-d4d4d8)",
                            }}
                          >
                            <span style={{ display: "flex", alignItems: "center", gap: 8 }}>
                              <input
                                type="checkbox"
                                checked={checked}
                                onChange={() => toggleTarget("addon", a.id)}
                                style={{ accentColor: "var(--c-3b82f6)" }}
                              />
                              {a.name}
                            </span>
                            <span style={{ color: "var(--c-a1a1aa)", fontFamily: "monospace" }}>{a.price} ETB</span>
                          </label>
                        );
                      })
                    )
                  ) : dropIns.length === 0 ? (
                    <div style={{ color: "var(--c-a1a1aa)", fontSize: 12, padding: 8 }}>No drop-in services found</div>
                  ) : (
                    dropIns.map((d) => {
                      const checked = isTargetSelected("drop_in", d.id);
                      return (
                        <label
                          key={d.id}
                          style={{
                            display: "flex",
                            justifyContent: "space-between",
                            alignItems: "center",
                            padding: "6px 10px",
                            borderRadius: 4,
                            background: checked ? "rgba(59, 130, 246, 0.1)" : "rgba(var(--rgb-ov), 0.02)",
                            cursor: "pointer",
                            fontSize: 12.5,
                            color: checked ? "var(--c-ffffff)" : "var(--c-d4d4d8)",
                          }}
                        >
                          <span style={{ display: "flex", alignItems: "center", gap: 8 }}>
                            <input
                              type="checkbox"
                              checked={checked}
                              onChange={() => toggleTarget("drop_in", d.id)}
                              style={{ accentColor: "var(--c-3b82f6)" }}
                            />
                            {d.name}
                          </span>
                          <span style={{ color: "var(--c-a1a1aa)", fontFamily: "monospace" }}>{d.price} ETB</span>
                        </label>
                      );
                    })
                  )}
                </div>

                <div style={{ fontSize: 11, color: "var(--c-a1a1aa)", marginTop: 8 }}>
                  Selected: {selectedTargets.length} offering{selectedTargets.length !== 1 ? "s" : ""}
                </div>
              </div>
            )}
          </div>

          {/* Active status */}
          <div style={{ paddingTop: 4 }}>
            <label style={{ display: "flex", alignItems: "center", gap: 8, cursor: "pointer", fontSize: 13, color: "var(--c-e4e4e7)" }}>
              <input
                type="checkbox"
                checked={isActive}
                onChange={(e) => setIsActive(e.target.checked)}
                style={{ accentColor: "var(--c-4ade80)", width: 16, height: 16 }}
              />
              <span>
                <strong>Apply immediately</strong> (Active in ledger calculations)
              </span>
            </label>
          </div>

          {/* Actions */}
          <div
            style={{
              display: "flex",
              justifyContent: "flex-end",
              gap: 10,
              paddingTop: 12,
              borderTop: "1px solid var(--c-27272a)",
            }}
          >
            <button
              type="button"
              className="button ghost"
              onClick={onClose}
              disabled={saving}
              style={{ fontSize: 13 }}
            >
              Cancel
            </button>
            <button
              type="submit"
              className="button primary"
              disabled={saving}
              style={{ fontSize: 13, minWidth: 100 }}
            >
              {saving ? "Saving..." : editingCut ? "Update Cut" : "Create Cut"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

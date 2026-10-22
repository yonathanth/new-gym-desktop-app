import { useState, useMemo, useEffect } from "react";
import type { AdditionalServiceDto, AdditionalServiceCategory } from "../api/tauri";

interface Props {
  open: boolean;
  onClose: () => void;
  selectedIds: number[];
  onConfirm: (newSelectedIds: number[]) => void;
  availableAddons: AdditionalServiceDto[];
  memberServiceId?: number | null;
  activeSubscribedAddonIds?: number[];
  title?: string;
  subtitle?: string;
}

const categoryTabs: { id: "all" | AdditionalServiceCategory; label: string }[] = [
  { id: "all", label: "All" },
  { id: "classes", label: "Classes" },
  { id: "personal_trainer", label: "Personal Trainer" },
  { id: "recovery_wellness", label: "Recovery & Wellness" },
  { id: "beauty_services", label: "Beauty Services" },
  { id: "others", label: "Others" },
];

export default function AddonSelectModal({
  open,
  onClose,
  selectedIds,
  onConfirm,
  availableAddons,
  memberServiceId,
  activeSubscribedAddonIds = [],
  title = "Select More Subscriptions",
  subtitle = "Choose additional subscriptions to bundle with this member",
}: Props) {
  const [tempSelectedIds, setTempSelectedIds] = useState<number[]>(selectedIds);
  const [activeCategory, setActiveCategory] = useState<"all" | AdditionalServiceCategory>("all");
  const [search, setSearch] = useState("");

  // Sync temp selection when modal opens
  useEffect(() => {
    if (open) {
      setTempSelectedIds(selectedIds);
      setActiveCategory("all");
      setSearch("");
    }
  }, [open, selectedIds]);

  // Filter available addons based on membership restriction
  const membershipFilteredAddons = useMemo(() => {
    return availableAddons.filter((a) => {
      if (!a.allowed_membership_ids || a.allowed_membership_ids.length === 0) return true;
      if (!memberServiceId) return true;
      return a.allowed_membership_ids.includes(Number(memberServiceId));
    });
  }, [availableAddons, memberServiceId]);

  // Counts per category
  const categoryCounts = useMemo(() => {
    const counts: Record<string, number> = { all: membershipFilteredAddons.length };
    for (const addon of membershipFilteredAddons) {
      counts[addon.category] = (counts[addon.category] || 0) + 1;
    }
    return counts;
  }, [membershipFilteredAddons]);

  // Filtered by category and search
  const displayedAddons = useMemo(() => {
    return membershipFilteredAddons.filter((a) => {
      const matchCategory = activeCategory === "all" || a.category === activeCategory;
      const matchSearch =
        search.trim() === "" ||
        a.name.toLowerCase().includes(search.toLowerCase()) ||
        (a.description && a.description.toLowerCase().includes(search.toLowerCase()));
      return matchCategory && matchSearch;
    });
  }, [membershipFilteredAddons, activeCategory, search]);

  if (!open) return null;

  const toggleSelect = (id: number) => {
    if (activeSubscribedAddonIds.includes(id)) return;
    if (tempSelectedIds.includes(id)) {
      setTempSelectedIds(tempSelectedIds.filter((item) => item !== id));
    } else {
      setTempSelectedIds([...tempSelectedIds, id]);
    }
  };

  const handleConfirm = () => {
    onConfirm(tempSelectedIds);
    onClose();
  };

  // Starting total: each add-on's cheapest variant. The exact figure follows the
  // variants chosen afterwards.
  const totalSelectedPrice = tempSelectedIds.reduce((sum, id) => {
    const addon = availableAddons.find((a) => a.id === id);
    if (!addon || addon.is_free) return sum;
    return sum + (addon.price || 0);
  }, 0);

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
        zIndex: 10000,
        padding: 16,
      }}
    >
      <div
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 12,
          width: "100%",
          maxWidth: 780,
          maxHeight: "90vh",
          display: "flex",
          flexDirection: "column",
          overflow: "hidden",
          boxShadow: "0 20px 40px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
        }}
      >
        {/* Header */}
        <div
          style={{
            padding: "18px 24px",
            borderBottom: "1px solid var(--c-27272e)",
            display: "flex",
            justifyContent: "space-between",
            alignItems: "flex-start",
            gap: 16,
          }}
        >
          <div>
            <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
              {title}
            </h3>
            <p style={{ margin: "4px 0 0", fontSize: 12.5, color: "var(--c-94a3b8)" }}>
              {subtitle}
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

        {/* Search & Category Filter Navigation */}
        <div style={{ padding: "14px 24px 10px", borderBottom: "1px solid var(--c-1f1f26)", display: "flex", flexDirection: "column", gap: 12 }}>
          {/* Quick Search */}
          <input
            type="text"
            className="input"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Search subscriptions by name..."
            style={{
              width: "100%",
              fontSize: 13,
              background: "var(--c-0c0c0e)",
              borderColor: "var(--c-27272e)",
              padding: "8px 12px",
            }}
          />

          {/* Category Tabs */}
          <div style={{ display: "flex", gap: 8, overflowX: "auto", paddingBottom: 4 }}>
            {categoryTabs.map((tab) => {
              const count = categoryCounts[tab.id] || 0;
              const isActive = activeCategory === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => setActiveCategory(tab.id)}
                  style={{
                    padding: "6px 12px",
                    borderRadius: 20,
                    fontSize: 12,
                    fontWeight: 600,
                    cursor: "pointer",
                    transition: "all 120ms ease",
                    whiteSpace: "nowrap",
                    display: "flex",
                    alignItems: "center",
                    gap: 6,
                    border: isActive ? "1px solid var(--c-ffffff)" : "1px solid var(--c-27272e)",
                    background: isActive ? "rgba(var(--rgb-ov), 0.12)" : "var(--c-0c0c0e)",
                    color: isActive ? "var(--c-ffffff)" : "var(--c-94a3b8)",
                  }}
                >
                  <span>{tab.label}</span>
                  <span
                    style={{
                      fontSize: 11,
                      padding: "1px 6px",
                      borderRadius: 10,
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
        </div>

        {/* Card Grid Area */}
        <div style={{ overflowY: "auto", padding: "18px 24px", flex: 1 }}>
          {displayedAddons.length === 0 ? (
            <div
              style={{
                textAlign: "center",
                padding: "40px 20px",
                color: "var(--c-94a3b8)",
                background: "var(--c-0c0c0e)",
                border: "1px dashed var(--c-27272e)",
                borderRadius: 8,
              }}
            >
              <div style={{ fontSize: 14, fontWeight: 600, color: "var(--c-ffffff)", marginBottom: 4 }}>
                No subscriptions found
              </div>
              <div style={{ fontSize: 12.5 }}>
                {search.trim() ? "No subscriptions match your search." : "No subscriptions available in this category."}
              </div>
            </div>
          ) : (
            <div
              style={{
                display: "grid",
                gridTemplateColumns: "repeat(auto-fill, minmax(220px, 1fr))",
                gap: 12,
              }}
            >
              {displayedAddons.map((addon) => {
                const isSelected = tempSelectedIds.includes(addon.id);
                const isAlreadySubscribed = activeSubscribedAddonIds.includes(addon.id);

                return (
                  <div
                    key={addon.id}
                    onClick={() => toggleSelect(addon.id)}
                    style={{
                      borderRadius: 10,
                      padding: "14px 16px",
                      cursor: isAlreadySubscribed ? "not-allowed" : "pointer",
                      userSelect: "none",
                      position: "relative",
                      display: "flex",
                      flexDirection: "column",
                      justifyContent: "space-between",
                      minHeight: 120,
                      transition: "all 140ms ease",
                      opacity: isAlreadySubscribed ? 0.55 : 1,
                      border: isSelected
                        ? "2px solid var(--c-ffffff)"
                        : "1px solid var(--c-27272e)",
                      background: isSelected
                        ? "linear-gradient(135deg, rgba(var(--rgb-ov), 0.08) 0%, var(--c-16161c) 100%)"
                        : "var(--c-0c0c0e)",
                      boxShadow: isSelected
                        ? "0 0 16px rgba(var(--rgb-ov), 0.12), inset 0 0 0 1px rgba(var(--rgb-ov), 0.15)"
                        : "none",
                    }}
                  >
                    <div>
                      {/* Top Row: Category & Status Badge */}
                      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 8, gap: 6 }}>
                        <span
                          style={{
                            fontSize: 10.5,
                            fontWeight: 700,
                            textTransform: "uppercase",
                            letterSpacing: "0.05em",
                            padding: "2px 7px",
                            borderRadius: 4,
                            background: "rgba(var(--rgb-ov), 0.06)",
                            color: "var(--c-94a3b8)",
                          }}
                        >
                          {addon.category.replace("_", " ")}
                        </span>

                        {isAlreadySubscribed ? (
                          <span
                            style={{
                              fontSize: 10.5,
                              fontWeight: 700,
                              padding: "2px 8px",
                              borderRadius: 10,
                              background: "rgba(var(--rgb-slate), 0.15)",
                              color: "var(--c-94a3b8)",
                              border: "1px solid rgba(var(--rgb-slate), 0.25)",
                            }}
                          >
                            Already Active
                          </span>
                        ) : isSelected ? (
                          <span
                            style={{
                              fontSize: 10.5,
                              fontWeight: 800,
                              padding: "2px 8px",
                              borderRadius: 10,
                              background: "var(--c-ffffff)",
                              color: "var(--c-0c0c0e)",
                              letterSpacing: "0.02em",
                            }}
                          >
                            Selected
                          </span>
                        ) : null}
                      </div>

                      {/* Service Name */}
                      <div style={{ fontSize: 14, fontWeight: 700, color: isSelected ? "var(--c-ffffff)" : "var(--c-f1f5f9)", lineHeight: 1.35 }}>
                        {addon.name}
                      </div>

                      {/* Description */}
                      {addon.description && (
                        <p style={{ margin: "4px 0 0", fontSize: 11.5, color: "var(--c-94a3b8)", lineHeight: 1.4 }}>
                          {addon.description}
                        </p>
                      )}
                    </div>

                    {/* Bottom Row: Price */}
                    <div style={{ marginTop: 12, paddingTop: 8, borderTop: "1px solid rgba(var(--rgb-ov), 0.05)", display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                      {/* The variant (and so the exact price) is chosen after picking. */}
                      <span style={{ fontSize: 11, color: "var(--c-64748b)" }}>
                        {(() => {
                          const n = (addon.variants ?? []).filter((v) => v.status === "active").length;
                          return n > 1 ? `${n} options · from` : "Price";
                        })()}
                      </span>
                      <span
                        style={{
                          fontSize: 13.5,
                          fontWeight: 700,
                          color: addon.is_free ? "var(--c-4ade80)" : "var(--c-ffffff)",
                          fontFamily: "monospace",
                        }}
                      >
                        {addon.is_free ? "FREE" : `${addon.price.toLocaleString(undefined, { minimumFractionDigits: 2 })} ETB`}
                      </span>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>

        {/* Footer */}
        <div
          style={{
            padding: "16px 24px",
            borderTop: "1px solid var(--c-27272e)",
            background: "var(--c-101014)",
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            flexWrap: "wrap",
            gap: 12,
          }}
        >
          <div>
            <div style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>
              {tempSelectedIds.length} subscription{tempSelectedIds.length === 1 ? "" : "s"} selected
            </div>
            {totalSelectedPrice > 0 && (
              <div style={{ fontSize: 12, color: "var(--c-ffffff)", fontWeight: 600 }}>
                Total: {totalSelectedPrice.toLocaleString(undefined, { minimumFractionDigits: 2 })} ETB
              </div>
            )}
          </div>

          <div style={{ display: "flex", gap: 10 }}>
            <button
              type="button"
              className="button ghost"
              onClick={onClose}
              style={{ fontSize: 13, padding: "8px 16px" }}
            >
              Cancel
            </button>
            <button
              type="button"
              className="button primary"
              onClick={handleConfirm}
              style={{
                fontSize: 13,
                padding: "8px 20px",
                fontWeight: 700,
                background: "var(--c-f1f5f9)",
                color: "var(--c-0f172a)",
              }}
            >
              Confirm Selection
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

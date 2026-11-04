import { useState, useEffect, useMemo } from "react";
import type { DiscountDto } from "../api/tauri";
import {
  discountList,
  discountDelete,
  discountUpdate,
} from "../api/tauri";
import { useCalendar } from "../CalendarContext";
import { formatDate } from "../utils/date";
import DiscountModal from "./DiscountModal";
import DiscountDetailModal from "./DiscountDetailModal";
import ConfirmModal from "./ConfirmModal";
import { useAuth } from "../AuthContext";

export default function DiscountsTab() {
  const { can } = useAuth();
  const canCreate = can("services.create");
  const canEdit = can("services.edit");
  const canDelete = can("services.delete");
  const canUsageTotals = can("discounts.usage.view");
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);

  const [discounts, setDiscounts] = useState<DiscountDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const [statusFilter, setStatusFilter] = useState<"all" | "active" | "expired" | "disabled">("all");

  const [modalOpen, setModalOpen] = useState(false);
  const [editingDiscount, setEditingDiscount] = useState<DiscountDto | null>(null);
  const [selectedDiscount, setSelectedDiscount] = useState<DiscountDto | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<number | null>(null);
  const [copiedCode, setCopiedCode] = useState<string | null>(null);

  const loadData = async () => {
    setLoading(true);
    setError(null);
    try {
      const list = await discountList();
      setDiscounts(Array.isArray(list) ? list : []);
    } catch (e: any) {
      console.error("Failed to load discounts:", e);
      setError(e?.message || "Failed to load discounts");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadData();
  }, []);

  const handleCopyCode = (code: string) => {
    navigator.clipboard.writeText(code);
    setCopiedCode(code);
    setTimeout(() => setCopiedCode(null), 2000);
  };

  const handleToggleActive = async (discount: DiscountDto) => {
    try {
      await discountUpdate(discount.id, {
        code: discount.code,
        name: discount.name,
        description: discount.description,
        discount_type: discount.discount_type,
        value: discount.value,
        start_date: discount.start_date,
        end_date: discount.end_date,
        is_active: !discount.is_active,
        max_uses: discount.max_uses,
        applies_to_all: discount.applies_to_all,
        targets: discount.targets,
      });
      loadData();
    } catch (e: any) {
      alert(e?.message || "Failed to update discount status");
    }
  };

  const handleDelete = async () => {
    if (!confirmDeleteId) return;
    try {
      await discountDelete(confirmDeleteId);
      setConfirmDeleteId(null);
      loadData();
    } catch (e: any) {
      alert(e?.message || "Failed to delete discount");
    }
  };

  // KPIs
  const totalCount = discounts.length;
  const activeCount = discounts.filter((d) => d.is_active && !d.is_expired).length;
  const expiredCount = discounts.filter((d) => d.is_expired).length;
  const totalRedemptions = discounts.reduce((acc, d) => acc + (d.times_used || 0), 0);

  // Filtered list
  const filtered = discounts.filter((d) => {
    const matchesSearch =
      d.code.toLowerCase().includes(search.toLowerCase()) ||
      d.name.toLowerCase().includes(search.toLowerCase()) ||
      (d.description && d.description.toLowerCase().includes(search.toLowerCase()));

    if (!matchesSearch) return false;

    if (statusFilter === "active") return d.is_active && !d.is_expired;
    if (statusFilter === "expired") return d.is_expired;
    if (statusFilter === "disabled") return !d.is_active;
    return true;
  });

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      {/* Top Action & KPIs */}
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(auto-fit, minmax(160px, 1fr))",
          gap: 12,
        }}
      >
        <div style={{ background: "rgba(var(--rgb-ov), 0.03)", border: "1px solid var(--c-27272a)", borderRadius: 10, padding: "12px 16px" }}>
          <div style={{ fontSize: 11.5, color: "var(--c-a1a1aa)", textTransform: "uppercase", letterSpacing: "0.05em" }}>Total Promotions</div>
          <div style={{ fontSize: 22, fontWeight: 700, color: "var(--c-ffffff)", marginTop: 4 }}>{totalCount}</div>
        </div>

        <div style={{ background: "rgba(var(--rgb-ov), 0.03)", border: "1px solid var(--c-27272a)", borderRadius: 10, padding: "12px 16px" }}>
          <div style={{ fontSize: 11.5, color: "var(--c-4ade80)", textTransform: "uppercase", letterSpacing: "0.05em" }}>Active Deals</div>
          <div style={{ fontSize: 22, fontWeight: 700, color: "var(--c-4ade80)", marginTop: 4 }}>{activeCount}</div>
        </div>

        <div style={{ background: "rgba(var(--rgb-ov), 0.03)", border: "1px solid var(--c-27272a)", borderRadius: 10, padding: "12px 16px" }}>
          <div style={{ fontSize: 11.5, color: "var(--c-fbbf24)", textTransform: "uppercase", letterSpacing: "0.05em" }}>Expired</div>
          <div style={{ fontSize: 22, fontWeight: 700, color: "var(--c-fbbf24)", marginTop: 4 }}>{expiredCount}</div>
        </div>

        {canUsageTotals && (
          <div style={{ background: "rgba(var(--rgb-ov), 0.03)", border: "1px solid var(--c-27272a)", borderRadius: 10, padding: "12px 16px" }}>
            <div style={{ fontSize: 11.5, color: "var(--c-a1a1aa)", textTransform: "uppercase", letterSpacing: "0.05em" }}>Total Redemptions</div>
            <div style={{ fontSize: 22, fontWeight: 700, color: "var(--c-ffffff)", marginTop: 4 }}>{totalRedemptions}</div>
          </div>
        )}
      </div>

      {/* Action Bar: Search, Filters & New Discount Button */}
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          flexWrap: "wrap",
          gap: 12,
        }}
      >
        <div style={{ display: "flex", gap: 10, alignItems: "center", flex: 1, maxWidth: 500 }}>
          <input
            type="text"
            className="input"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Search by code, promotion name..."
            style={{ fontSize: 13 }}
          />

          <div style={{ display: "flex", gap: 4, background: "rgba(var(--rgb-ov), 0.04)", padding: 3, borderRadius: 8, border: "1px solid var(--c-27272a)" }}>
            {(["all", "active", "expired", "disabled"] as const).map((filter) => (
              <button
                key={filter}
                type="button"
                onClick={() => setStatusFilter(filter)}
                style={{
                  background: statusFilter === filter ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
                  color: statusFilter === filter ? "var(--c-ffffff)" : "var(--c-a1a1aa)",
                  border: statusFilter === filter ? "1px solid var(--c-ffffff)" : "1px solid transparent",
                  borderRadius: 6,
                  padding: "5px 10px",
                  fontSize: 12,
                  fontWeight: 600,
                  cursor: "pointer",
                  textTransform: "capitalize",
                }}
              >
                {filter}
              </button>
            ))}
          </div>
        </div>

        {canCreate && (
          <button
            className="button"
            onClick={() => {
              setEditingDiscount(null);
              setModalOpen(true);
            }}
            style={{
              background: "var(--c-ffffff)",
              color: "var(--c-000000)",
              border: "none",
              fontWeight: 600,
              fontSize: 13,
              padding: "8px 16px",
              display: "flex",
              alignItems: "center",
              gap: 6,
            }}
          >
            <span>+</span> New Discount
          </button>
        )}
      </div>

      {/* Content Table / Cards */}
      {error && (
        <div
          style={{
            padding: 14,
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

      {loading ? (
        <div style={{ padding: 40, textAlign: "center", color: "var(--c-a1a1aa)", fontSize: 13 }}>
          Loading promotional discounts...
        </div>
      ) : filtered.length === 0 ? (
        <div
          style={{
            padding: 48,
            textAlign: "center",
            background: "rgba(var(--rgb-ov), 0.02)",
            borderRadius: 12,
            border: "1px dashed var(--c-27272a)",
          }}
        >
          <div style={{ fontSize: 14, fontWeight: 600, color: "var(--c-ffffff)" }}>No discounts found</div>
          <div style={{ fontSize: 12, color: "var(--c-a1a1aa)", marginTop: 4 }}>
            {search || statusFilter !== "all"
              ? "Try adjusting your search or filters"
              : "Create your first promotional discount to attract and reward members"}
          </div>
        </div>
      ) : (
        <div
          style={{
            background: "rgba(var(--rgb-ov), 0.02)",
            border: "1px solid var(--c-27272a)",
            borderRadius: 10,
            overflow: "hidden",
          }}
        >
          <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left", fontSize: 13 }}>
            <thead>
              <tr style={{ borderBottom: "1px solid var(--c-27272a)", background: "rgba(var(--rgb-ov), 0.03)" }}>
                <th style={{ padding: "12px 16px", color: "var(--c-a1a1aa)", fontWeight: 600, fontSize: 11.5, textTransform: "uppercase" }}>Code</th>
                <th style={{ padding: "12px 16px", color: "var(--c-a1a1aa)", fontWeight: 600, fontSize: 11.5, textTransform: "uppercase" }}>Promotion</th>
                <th style={{ padding: "12px 16px", color: "var(--c-a1a1aa)", fontWeight: 600, fontSize: 11.5, textTransform: "uppercase" }}>Discount Value</th>
                <th style={{ padding: "12px 16px", color: "var(--c-a1a1aa)", fontWeight: 600, fontSize: 11.5, textTransform: "uppercase" }}>Validity</th>
                <th style={{ padding: "12px 16px", color: "var(--c-a1a1aa)", fontWeight: 600, fontSize: 11.5, textTransform: "uppercase" }}>Applies To</th>
                <th style={{ padding: "12px 16px", color: "var(--c-a1a1aa)", fontWeight: 600, fontSize: 11.5, textTransform: "uppercase" }}>Usage</th>
                <th style={{ padding: "12px 16px", color: "var(--c-a1a1aa)", fontWeight: 600, fontSize: 11.5, textTransform: "uppercase" }}>Status</th>
                <th style={{ padding: "12px 16px", color: "var(--c-a1a1aa)", fontWeight: 600, fontSize: 11.5, textTransform: "uppercase", textAlign: "right" }}>Actions</th>
              </tr>
            </thead>
            <tbody>
              {filtered.map((d) => {
                const isInactive = !d.is_active;
                const isExpired = d.is_expired;

                return (
                  <tr
                    key={d.id}
                    onClick={() => setSelectedDiscount(d)}
                    style={{
                      borderBottom: "1px solid var(--c-1f1f23)",
                      transition: "background 0.12s ease",
                      cursor: "pointer",
                    }}
                    onMouseEnter={(e) => {
                      e.currentTarget.style.background = "rgba(var(--rgb-ov), 0.04)";
                    }}
                    onMouseLeave={(e) => {
                      e.currentTarget.style.background = "transparent";
                    }}
                  >
                    {/* Code Pill */}
                    <td style={{ padding: "12px 16px" }}>
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          handleCopyCode(d.code);
                        }}
                        title="Click to copy code"
                        style={{
                          background: "rgba(var(--rgb-ov), 0.08)",
                          border: "1px solid var(--c-3f3f46)",
                          borderRadius: 6,
                          padding: "4px 8px",
                          color: "var(--c-ffffff)",
                          fontFamily: "monospace",
                          fontWeight: 700,
                          fontSize: 12.5,
                          cursor: "pointer",
                          display: "inline-flex",
                          alignItems: "center",
                          gap: 6,
                        }}
                      >
                        <span>{d.code}</span>
                        <span style={{ fontSize: 10, color: copiedCode === d.code ? "var(--c-4ade80)" : "var(--c-a1a1aa)", textTransform: "uppercase", fontWeight: 600 }}>
                          {copiedCode === d.code ? "Copied" : "Copy"}
                        </span>
                      </button>
                    </td>

                    {/* Promotion Name */}
                    <td style={{ padding: "12px 16px" }}>
                      <div style={{ fontWeight: 600, color: "var(--c-ffffff)" }}>{d.name}</div>
                      {d.description && (
                        <div style={{ fontSize: 11.5, color: "var(--c-a1a1aa)", marginTop: 2 }}>{d.description}</div>
                      )}
                    </td>

                    {/* Value Badge */}
                    <td style={{ padding: "12px 16px" }}>
                      <span
                        style={{
                          background: "rgba(var(--rgb-ov), 0.1)",
                          border: "1px solid rgba(var(--rgb-ov), 0.25)",
                          color: "var(--c-ffffff)",
                          fontWeight: 700,
                          padding: "3px 8px",
                          borderRadius: 6,
                          fontSize: 12,
                        }}
                      >
                        {d.discount_type === "percentage" ? `-${d.value}%` : `-${d.value} ETB`}
                      </span>
                    </td>

                    {/* Validity Dates */}
                    <td style={{ padding: "12px 16px", color: "var(--c-d4d4d8)", fontSize: 12 }}>
                      <div>{d.start_date ? formatDate(d.start_date, calendar) : "Immediate"}</div>
                      <div style={{ color: d.is_expired ? "var(--c-fbbf24)" : "var(--c-a1a1aa)", fontSize: 11, marginTop: 1 }}>
                        {d.end_date ? `until ${formatDate(d.end_date, calendar)}` : "No expiry"}
                      </div>
                    </td>

                    {/* Applies To */}
                    <td style={{ padding: "12px 16px" }}>
                      {d.applies_to_all ? (
                        <span style={{ fontSize: 12, color: "var(--c-d4d4d8)" }}>All Offerings</span>
                      ) : (
                        <span
                          style={{
                            fontSize: 11.5,
                            color: "var(--c-93c5fd)",
                            background: "rgba(59, 130, 246, 0.12)",
                            padding: "2px 7px",
                            borderRadius: 4,
                            border: "1px solid rgba(59, 130, 246, 0.25)",
                          }}
                        >
                          {d.targets?.length || 0} Specific Services
                        </span>
                      )}
                    </td>

                    {/* Usage */}
                    <td style={{ padding: "12px 16px", color: "var(--c-d4d4d8)", fontSize: 12 }}>
                      <span style={{ fontWeight: 600, color: "var(--c-ffffff)" }}>{d.times_used}</span>
                      {d.max_uses != null ? ` / ${d.max_uses}` : " claims"}
                    </td>

                    {/* Status */}
                    <td style={{ padding: "12px 16px" }}>
                      {isInactive ? (
                        <span style={{ color: "var(--c-f87171)", fontSize: 12, fontWeight: 600 }}>● Disabled</span>
                      ) : isExpired ? (
                        <span style={{ color: "var(--c-fbbf24)", fontSize: 12, fontWeight: 600 }}>● Expired</span>
                      ) : (
                        <span style={{ color: "var(--c-4ade80)", fontSize: 12, fontWeight: 600 }}>● Active</span>
                      )}
                    </td>

                    {/* Actions */}
                    <td style={{ padding: "12px 16px", textAlign: "right" }}>
                      {(canEdit || canDelete) && (
                      <div style={{ display: "inline-flex", gap: 6 }}>
                        {canEdit && (
                          <button
                            type="button"
                            className="button ghost"
                            onClick={(e) => {
                              e.stopPropagation();
                              handleToggleActive(d);
                            }}
                            title={d.is_active ? "Pause / Disable" : "Activate"}
                            style={{ padding: "4px 8px", fontSize: 11.5 }}
                          >
                            {d.is_active ? "Pause" : "Enable"}
                          </button>
                        )}
                        {canEdit && (
                          <button
                            type="button"
                            className="button ghost"
                            onClick={(e) => {
                              e.stopPropagation();
                              setEditingDiscount(d);
                              setModalOpen(true);
                            }}
                            style={{ padding: "4px 8px", fontSize: 11.5 }}
                          >
                            Edit
                          </button>
                        )}
                        {canDelete && (
                          <button
                            type="button"
                            className="button danger"
                            onClick={(e) => {
                              e.stopPropagation();
                              setConfirmDeleteId(d.id);
                            }}
                            style={{ padding: "4px 8px", fontSize: 11.5 }}
                          >
                            Delete
                          </button>
                        )}
                      </div>
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}

      {/* Discount Detail Modal */}
      {selectedDiscount && (
        <DiscountDetailModal
          canEdit={canEdit}
          open={Boolean(selectedDiscount)}
          discount={selectedDiscount}
          onClose={() => setSelectedDiscount(null)}
          onEdit={(disc) => {
            setSelectedDiscount(null);
            setEditingDiscount(disc);
            setModalOpen(true);
          }}
          onToggleStatus={(disc) => {
            handleToggleActive(disc);
            setSelectedDiscount((prev) =>
              prev && prev.id === disc.id ? { ...prev, is_active: !prev.is_active } : prev
            );
          }}
          onDelete={(id) => {
            setSelectedDiscount(null);
            setConfirmDeleteId(id);
          }}
        />
      )}

      {/* Create / Edit Modal */}
      {modalOpen && (
        <DiscountModal
          open={modalOpen}
          editingDiscount={editingDiscount}
          onClose={() => {
            setModalOpen(false);
            setEditingDiscount(null);
          }}
          onSaved={loadData}
        />
      )}

      {/* Delete Confirmation Modal */}
      {confirmDeleteId && (
        <ConfirmModal
          open={Boolean(confirmDeleteId)}
          title="Delete Discount"
          message="Are you sure you want to delete this promotional discount? Existing past transaction records will keep their historical record."
          danger
          confirmLabel="Delete Discount"
          onClose={() => setConfirmDeleteId(null)}
          onConfirm={handleDelete}
        />
      )}
    </div>
  );
}

import { useAuth } from "../AuthContext";
import { useState, useMemo } from "react";
import DiscountUsageModal from "./DiscountUsageModal";
import type { DiscountDto } from "../api/tauri";
import { useCalendar } from "../CalendarContext";
import { formatDate } from "../utils/date";

interface DiscountDetailModalProps {
  open: boolean;
  discount: DiscountDto | null;
  onClose: () => void;
  onEdit: (discount: DiscountDto) => void;
  onToggleStatus: (discount: DiscountDto) => void;
  onDelete: (discountId: number) => void;
  /** Supervisors and managers only; others just view. */
  /** Kept for callers; the modal checks services.edit / services.delete itself. */
  canEdit?: boolean;
}

export default function DiscountDetailModal({
  open,
  discount,
  onClose,
  onEdit,
  onToggleStatus,
  onDelete,
}: DiscountDetailModalProps) {
  const { can } = useAuth();
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);
  const [copied, setCopied] = useState(false);
  const [showUsage, setShowUsage] = useState(false);

  if (!open || !discount) return null;

  const handleCopy = () => {
    navigator.clipboard.writeText(discount.code);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };

  const isInactive = !discount.is_active;
  const isExpired = discount.is_expired;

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
          maxWidth: 580,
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
              Discount Details
            </h3>
            <div style={{ fontSize: 12, color: "var(--c-a1a1aa)", marginTop: 2 }}>
              Promotion ID #{discount.id}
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

        {/* Scrollable Content */}
        <div
          style={{
            overflowY: "auto",
            padding: "20px",
            display: "flex",
            flexDirection: "column",
            gap: 16,
          }}
        >
          {/* Top Hero Banner */}
          <div
            style={{
              background: "rgba(var(--rgb-ov), 0.03)",
              border: "1px solid var(--c-27272a)",
              borderRadius: 10,
              padding: "16px 18px",
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              flexWrap: "wrap",
              gap: 12,
            }}
          >
            <div>
              <div style={{ fontSize: 11, color: "var(--c-a1a1aa)", textTransform: "uppercase", letterSpacing: "0.05em" }}>
                Promo Code
              </div>
              <div style={{ display: "flex", alignItems: "center", gap: 10, marginTop: 4 }}>
                <span
                  style={{
                    fontFamily: "monospace",
                    fontWeight: 700,
                    fontSize: 20,
                    color: "var(--c-ffffff)",
                    letterSpacing: "0.05em",
                  }}
                >
                  {discount.code}
                </span>
                <button
                  type="button"
                  onClick={handleCopy}
                  className="button ghost"
                  style={{
                    fontSize: 11,
                    padding: "3px 8px",
                    color: copied ? "var(--c-4ade80)" : "var(--c-a1a1aa)",
                    fontWeight: 600,
                  }}
                >
                  {copied ? "Copied" : "Copy"}
                </button>
              </div>
            </div>

            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              {/* Value Badge */}
              <span
                style={{
                  background: "rgba(var(--rgb-ov), 0.1)",
                  border: "1px solid rgba(var(--rgb-ov), 0.25)",
                  color: "var(--c-ffffff)",
                  fontWeight: 700,
                  padding: "6px 12px",
                  borderRadius: 8,
                  fontSize: 14,
                  fontFamily: "monospace",
                }}
              >
                {discount.discount_type === "percentage" ? `-${discount.value}%` : `-${discount.value} ETB`}
              </span>

              {/* Status Badge */}
              <span
                style={{
                  fontSize: 12,
                  fontWeight: 600,
                  padding: "5px 10px",
                  borderRadius: 8,
                  background: isInactive
                    ? "rgba(var(--rgb-red), 0.12)"
                    : isExpired
                    ? "rgba(var(--rgb-amber), 0.12)"
                    : "rgba(var(--rgb-green), 0.12)",
                  color: isInactive ? "var(--c-f87171)" : isExpired ? "var(--c-fbbf24)" : "var(--c-4ade80)",
                  border: `1px solid ${
                    isInactive
                      ? "rgba(var(--rgb-red), 0.3)"
                      : isExpired
                      ? "rgba(var(--rgb-amber), 0.3)"
                      : "rgba(var(--rgb-green), 0.3)"
                  }`,
                }}
              >
                {isInactive ? "Disabled" : isExpired ? "Expired" : "Active"}
              </span>
            </div>
          </div>

          {/* Details Section */}
          <div
            style={{
              background: "var(--c-141417)",
              border: "1px solid var(--c-27272e)",
              borderRadius: 10,
              padding: "16px 18px",
              display: "flex",
              flexDirection: "column",
              gap: 12,
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", borderBottom: "1px solid var(--c-222228)", paddingBottom: 8 }}>
              <span style={{ color: "var(--c-a1a1aa)", fontSize: 12.5 }}>Promotion Name:</span>
              <span style={{ color: "var(--c-ffffff)", fontWeight: 600, fontSize: 13 }}>{discount.name}</span>
            </div>

            {discount.description && (
              <div style={{ display: "flex", justifyContent: "space-between", borderBottom: "1px solid var(--c-222228)", paddingBottom: 8 }}>
                <span style={{ color: "var(--c-a1a1aa)", fontSize: 12.5 }}>Description:</span>
                <span style={{ color: "var(--c-d4d4d8)", fontSize: 12.5, maxWidth: "65%", textAlign: "right" }}>
                  {discount.description}
                </span>
              </div>
            )}

            <div style={{ display: "flex", justifyContent: "space-between", borderBottom: "1px solid var(--c-222228)", paddingBottom: 8 }}>
              <span style={{ color: "var(--c-a1a1aa)", fontSize: 12.5 }}>Discount Type:</span>
              <span style={{ color: "var(--c-ffffff)", fontSize: 12.5, textTransform: "capitalize" }}>
                {discount.discount_type === "percentage" ? "Percentage (% off)" : "Flat Amount (ETB off)"}
              </span>
            </div>

            <div style={{ display: "flex", justifyContent: "space-between", borderBottom: "1px solid var(--c-222228)", paddingBottom: 8 }}>
              <span style={{ color: "var(--c-a1a1aa)", fontSize: 12.5 }}>Discount Value:</span>
              <span style={{ color: "var(--c-ffffff)", fontWeight: 700, fontFamily: "monospace", fontSize: 13 }}>
                {discount.discount_type === "percentage" ? `${discount.value}%` : `${discount.value} ETB`}
              </span>
            </div>

            <div style={{ display: "flex", justifyContent: "space-between", borderBottom: "1px solid var(--c-222228)", paddingBottom: 8 }}>
              <span style={{ color: "var(--c-a1a1aa)", fontSize: 12.5 }}>Valid From:</span>
              <span style={{ color: "var(--c-ffffff)", fontSize: 12.5 }}>
                {discount.start_date ? formatDate(discount.start_date, calendar) : "Immediate"}
              </span>
            </div>

            <div style={{ display: "flex", justifyContent: "space-between", borderBottom: "1px solid var(--c-222228)", paddingBottom: 8 }}>
              <span style={{ color: "var(--c-a1a1aa)", fontSize: 12.5 }}>Valid Until:</span>
              <span style={{ color: isExpired ? "var(--c-fbbf24)" : "var(--c-ffffff)", fontSize: 12.5, fontWeight: isExpired ? 600 : 400 }}>
                {discount.end_date ? formatDate(discount.end_date, calendar) : "Perpetual (No Expiry)"}
              </span>
            </div>

            {can("discounts.usage.view") && (
              <div style={{ display: "flex", justifyContent: "space-between", borderBottom: "1px solid var(--c-222228)", paddingBottom: 8 }}>
                <span style={{ color: "var(--c-a1a1aa)", fontSize: 12.5 }}>Times Redeemed:</span>
                <span style={{ color: "var(--c-ffffff)", fontWeight: 600, fontSize: 12.5 }}>
                  {discount.times_used} {discount.times_used === 1 ? "time" : "times"}
                </span>
              </div>
            )}

            <div style={{ display: "flex", justifyContent: "space-between" }}>
              <span style={{ color: "var(--c-a1a1aa)", fontSize: 12.5 }}>Usage Limit:</span>
              <span style={{ color: "var(--c-ffffff)", fontSize: 12.5 }}>
                {discount.max_uses != null ? `${discount.max_uses} claims max` : "Unlimited claims allowed"}
              </span>
            </div>
          </div>

          {/* Applicable Services Section */}
          <div
            style={{
              background: "var(--c-141417)",
              border: "1px solid var(--c-27272e)",
              borderRadius: 10,
              padding: "16px 18px",
            }}
          >
            <div style={{ fontSize: 12.5, fontWeight: 600, color: "var(--c-ffffff)", marginBottom: 8 }}>
              Applicable Offerings
            </div>
            {discount.applies_to_all ? (
              <div style={{ fontSize: 12.5, color: "var(--c-4ade80)", background: "rgba(var(--rgb-green), 0.08)", padding: "8px 12px", borderRadius: 6, border: "1px solid rgba(var(--rgb-green), 0.2)" }}>
                Universal — applies to all Membership Packages, Add-On Subscriptions, and Drop-In Services.
              </div>
            ) : discount.targets && discount.targets.length > 0 ? (
              <div style={{ display: "flex", flexWrap: "wrap", gap: 6, marginTop: 6 }}>
                {discount.targets.map((t, idx) => (
                  <span
                    key={idx}
                    style={{
                      fontSize: 11.5,
                      color: "var(--c-cbd5e1)",
                      background: "rgba(var(--rgb-ov), 0.06)",
                      border: "1px solid var(--c-3f3f46)",
                      padding: "3px 8px",
                      borderRadius: 6,
                      textTransform: "capitalize",
                    }}
                  >
                    <span style={{ color: "var(--c-93c5fd)", fontWeight: 600 }}>{t.target_type.replace("_", " ")}:</span> #{t.target_id}
                  </span>
                ))}
              </div>
            ) : (
              <div style={{ fontSize: 12, color: "var(--c-a1a1aa)" }}>
                No specific services configured for this discount.
              </div>
            )}
          </div>
        </div>

        {/* Footer Actions */}
        <div
          style={{
            padding: "14px 20px",
            borderTop: "1px solid var(--c-27272a)",
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            background: "var(--c-141417)",
          }}
        >
          {can("services.delete") && (
            <button
              type="button"
              className="button danger"
              onClick={() => {
                onClose();
                onDelete(discount.id);
              }}
              style={{ fontSize: 12.5, padding: "6px 12px" }}
            >
              Delete Discount
            </button>
          )}
          {!can("services.delete") && <span />}

          <div style={{ display: "flex", gap: 8 }}>
            <button
              type="button"
              className="button ghost"
              onClick={() => setShowUsage(true)}
              style={{ fontSize: 12.5, padding: "6px 12px" }}
            >
              Usage
            </button>
            {can("services.edit") && (
              <button
                type="button"
                className="button ghost"
                onClick={() => {
                  onToggleStatus(discount);
                  onClose();
                }}
                style={{ fontSize: 12.5, padding: "6px 12px" }}
              >
                {discount.is_active ? "Pause Promotion" : "Enable Promotion"}
              </button>
            )}

            {can("services.edit") && (
              <button
                type="button"
                className="button"
                onClick={() => {
                  onClose();
                  onEdit(discount);
                }}
                style={{
                  fontSize: 12.5,
                  padding: "6px 14px",
                  background: "var(--c-ffffff)",
                  color: "var(--c-000000)",
                  fontWeight: 600,
                  border: "none",
                }}
              >
                Edit Discount
              </button>
            )}
          </div>
        </div>
      </div>
      {showUsage && <DiscountUsageModal discount={discount} onClose={() => setShowUsage(false)} />}
    </div>
  );
}

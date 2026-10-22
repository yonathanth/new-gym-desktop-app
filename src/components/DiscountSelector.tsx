import { useState, useEffect } from "react";
import type { DiscountDto, CalculateDiscountResult } from "../api/tauri";
import {
  discountCalculate,
  discountGetForTarget,
  discountList,
} from "../api/tauri";

interface DiscountSelectorProps {
  targetType?: "membership" | "addon" | "drop_in";
  targetId?: number;
  originalAmount: number;
  appliedDiscount: CalculateDiscountResult | null;
  onApplyDiscount: (result: CalculateDiscountResult | null) => void;
  disabled?: boolean;
}

export default function DiscountSelector({
  targetType,
  targetId,
  originalAmount,
  appliedDiscount,
  onApplyDiscount,
  disabled = false,
}: DiscountSelectorProps) {
  const [promoInput, setPromoInput] = useState("");
  const [availableDiscounts, setAvailableDiscounts] = useState<DiscountDto[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // Load applicable discounts for quick 1-click selection
  useEffect(() => {
    let isMounted = true;
    const fetchDiscounts = async () => {
      try {
        if (targetType && targetId) {
          const list = await discountGetForTarget(targetType, targetId);
          if (isMounted) setAvailableDiscounts(Array.isArray(list) ? list : []);
        } else {
          // If no specific target, fetch all active discounts
          const all = await discountList();
          if (isMounted) {
            setAvailableDiscounts(
              Array.isArray(all) ? all.filter((d) => d.is_active && !d.is_expired) : []
            );
          }
        }
      } catch (e) {
        console.warn("Could not fetch available discounts:", e);
      }
    };

    fetchDiscounts();
    return () => {
      isMounted = false;
    };
  }, [targetType, targetId]);

  // Recalculate applied discount if original amount changes
  useEffect(() => {
    if (appliedDiscount && appliedDiscount.original_amount !== originalAmount && originalAmount > 0) {
      applyCode(appliedDiscount.discount_code);
    }
  }, [originalAmount]);

  const applyCode = async (codeToApply: string) => {
    const code = codeToApply.trim().toUpperCase();
    if (!code) {
      setError("Please enter a discount code.");
      return;
    }

    if (originalAmount <= 0) {
      setError("Original amount must be greater than 0 to apply a discount.");
      return;
    }

    setLoading(true);
    setError(null);
    try {
      const res = await discountCalculate(
        code,
        targetType,
        targetId,
        originalAmount
      );

      if (!res.is_valid) {
        setError(res.error_message || "Invalid or ineligible discount code.");
        onApplyDiscount(null);
      } else {
        onApplyDiscount(res);
        setPromoInput("");
      }
    } catch (e: any) {
      setError(e?.message || (typeof e === "string" ? e : "Failed to verify discount code."));
      onApplyDiscount(null);
    } finally {
      setLoading(false);
    }
  };

  const removeDiscount = () => {
    onApplyDiscount(null);
    setError(null);
    setPromoInput("");
  };

  return (
    <div
      style={{
        background: "rgba(var(--rgb-ov), 0.02)",
        border: "1px solid var(--c-27272a)",
        borderRadius: 8,
        padding: "12px 14px",
        display: "flex",
        flexDirection: "column",
        gap: 10,
      }}
    >
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
        <span style={{ fontSize: 12, fontWeight: 600, color: "var(--c-e4e4e7)" }}>
          Promotional Discount
        </span>
        {appliedDiscount && (
          <button
            type="button"
            onClick={removeDiscount}
            style={{
              background: "none",
              border: "none",
              color: "var(--c-f87171)",
              fontSize: 11.5,
              cursor: "pointer",
              fontWeight: 500,
            }}
          >
            Remove Discount
          </button>
        )}
      </div>

      {/* If discount applied: show details badge and price comparison */}
      {appliedDiscount ? (
        <div
          style={{
            background: "rgba(var(--rgb-green), 0.08)",
            border: "1px solid rgba(var(--rgb-green), 0.3)",
            borderRadius: 6,
            padding: "8px 12px",
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
          }}
        >
          <div>
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <span
                style={{
                  fontFamily: "monospace",
                  fontWeight: 700,
                  fontSize: 12.5,
                  color: "var(--c-4ade80)",
                  background: "rgba(var(--rgb-green), 0.15)",
                  padding: "2px 6px",
                  borderRadius: 4,
                }}
              >
                {appliedDiscount.discount_code}
              </span>
              <span style={{ fontSize: 12, color: "var(--c-ffffff)", fontWeight: 500 }}>
                {appliedDiscount.discount_name}
              </span>
            </div>
            <div style={{ fontSize: 11.5, color: "var(--c-a1a1aa)", marginTop: 3 }}>
              {appliedDiscount.discount_type === "percentage"
                ? `${appliedDiscount.discount_value}% off (-${appliedDiscount.discount_amount} ETB)`
                : `Flat discount of -${appliedDiscount.discount_amount} ETB`}
            </div>
          </div>

          <div style={{ textAlign: "right" }}>
            <div style={{ fontSize: 11, color: "var(--c-a1a1aa)", textDecoration: "line-through" }}>
              {originalAmount.toLocaleString()} ETB
            </div>
            <div style={{ fontSize: 14, fontWeight: 700, color: "var(--c-4ade80)" }}>
              {appliedDiscount.final_amount.toLocaleString()} ETB
            </div>
          </div>
        </div>
      ) : (
        <>
          {/* Quick 1-click selectable available discounts chips */}
          {availableDiscounts.length > 0 && (
            <div>
              <div style={{ fontSize: 11, color: "var(--c-a1a1aa)", marginBottom: 6 }}>
                Available promotions for this selection:
              </div>
              <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
                {availableDiscounts.map((d) => (
                  <button
                    key={d.id}
                    type="button"
                    disabled={disabled || loading}
                    onClick={() => applyCode(d.code)}
                    style={{
                      background: "rgba(var(--rgb-ov), 0.05)",
                      border: "1px solid var(--c-3f3f46)",
                      borderRadius: 6,
                      padding: "4px 8px",
                      color: "var(--c-ffffff)",
                      fontSize: 11.5,
                      cursor: "pointer",
                      display: "inline-flex",
                      alignItems: "center",
                      gap: 6,
                    }}
                  >
                    <span style={{ fontFamily: "monospace", fontWeight: 700 }}>{d.code}</span>
                    <span style={{ color: "var(--c-4ade80)", fontWeight: 600 }}>
                      {d.discount_type === "percentage" ? `-${d.value}%` : `-${d.value} ETB`}
                    </span>
                  </button>
                ))}
              </div>
            </div>
          )}

          {/* Promo code text input */}
          <div style={{ display: "flex", gap: 8 }}>
            <input
              type="text"
              className="input"
              disabled={disabled || loading}
              value={promoInput}
              onChange={(e) => setPromoInput(e.target.value.toUpperCase())}
              placeholder="Enter promo code (e.g. SUMMER20)"
              style={{
                flex: 1,
                fontSize: 12.5,
                fontFamily: "monospace",
                fontWeight: 600,
                textTransform: "uppercase",
                padding: "6px 10px",
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  applyCode(promoInput);
                }
              }}
            />
            <button
              type="button"
              className="button ghost"
              disabled={disabled || loading || !promoInput.trim()}
              onClick={() => applyCode(promoInput)}
              style={{
                fontSize: 12,
                padding: "0 14px",
                color: "var(--c-ffffff)",
                borderColor: "var(--c-3f3f46)",
                fontWeight: 600,
              }}
            >
              {loading ? "Verifying..." : "Apply"}
            </button>
          </div>
        </>
      )}

      {error && (
        <div style={{ fontSize: 11.5, color: "var(--c-f87171)", marginTop: 2 }}>
          {error}
        </div>
      )}
    </div>
  );
}

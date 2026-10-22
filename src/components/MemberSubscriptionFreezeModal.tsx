import { useState, useEffect, useMemo } from "react";
import FreezeAdvisory, { plannedFreezeDays } from "./FreezeAdvisory";
import {
  memberSubscriptionFreeze,
  type MemberAdditionalSubscriptionDto,
} from "../api/tauri";
import { useCalendar } from "../CalendarContext";
import {
  formatDateForInput,
  parseInputToISO,
} from "../utils/date";

interface Props {
  open: boolean;
  onClose: () => void;
  subscription: MemberAdditionalSubscriptionDto | null;
  onFrozen: () => void;
}

type FreezeMode = "period" | "date_range" | "indefinite";

export default function MemberSubscriptionFreezeModal({
  open,
  onClose,
  subscription,
  onFrozen,
}: Props) {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);

  const [freezeMode, setFreezeMode] = useState<FreezeMode>("period");
  const [durationDays, setDurationDays] = useState<string>("30");
  const [startDateInput, setStartDateInput] = useState<string>("");
  const [endDateInput, setEndDateInput] = useState<string>("");
  const [reason, setReason] = useState<string>("");

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      const today = new Date();
      setStartDateInput(formatDateForInput(today, calendar));

      const in30Days = new Date();
      in30Days.setDate(in30Days.getDate() + 30);
      setEndDateInput(formatDateForInput(in30Days, calendar));

      setFreezeMode("period");
      setDurationDays("30");
      setReason("");
      setError(null);
    }
  }, [open, mode, calendar]);

  if (!open || !subscription) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const startIso = parseInputToISO(startDateInput, calendar);
    if (!startIso) {
      setError("Please enter a valid freeze start date.");
      return;
    }

    let daysNum: number | null = null;
    let endIso: string | null = null;

    if (freezeMode === "period") {
      daysNum = parseInt(durationDays, 10);
      if (isNaN(daysNum) || daysNum <= 0) {
        setError("Freeze duration must be at least 1 day.");
        return;
      }
    } else if (freezeMode === "date_range") {
      endIso = parseInputToISO(endDateInput, calendar);
      if (!endIso) {
        setError("Please enter a valid freeze end date.");
        return;
      }
      if (new Date(startIso) >= new Date(endIso)) {
        setError("Freeze end date must be after freeze start date.");
        return;
      }
    }

    setLoading(true);
    setError(null);

    try {
      await memberSubscriptionFreeze(subscription.id, {
        freeze_type: freezeMode,
        freeze_duration_days: daysNum,
        frozen_start_date: startIso,
        frozen_until_date: endIso,
        frozen_reason: reason.trim() || null,
      });

      onFrozen();
      onClose();
    } catch (err: any) {
      setError(err?.message || "Failed to freeze subscription");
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
              Freeze Subscription
            </h3>
            <p style={{ margin: "2px 0 0", fontSize: 12.5, color: "var(--c-38bdf8)" }}>
              {subscription.service_name} ({subscription.member_name})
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

          {/* Mode Selector */}
          <div>
            <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
              Freeze Method
            </label>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 8 }}>
              {[
                { id: "period", label: "By Duration" },
                { id: "date_range", label: "Date Range" },
                { id: "indefinite", label: "Indefinite" },
              ].map((m) => {
                const isSelected = freezeMode === m.id;
                return (
                  <button
                    key={m.id}
                    type="button"
                    onClick={() => setFreezeMode(m.id as FreezeMode)}
                    style={{
                      background: isSelected ? "rgba(var(--rgb-ov), 0.12)" : "rgba(var(--rgb-ov), 0.03)",
                      border: isSelected ? "1px solid var(--c-ffffff)" : "1px solid var(--c-27272e)",
                      color: isSelected ? "var(--c-ffffff)" : "var(--c-94a3b8)",
                      borderRadius: 6,
                      padding: "8px 10px",
                      fontSize: 12,
                      fontWeight: isSelected ? 600 : 500,
                      cursor: "pointer",
                      textAlign: "center",
                      transition: "all 120ms ease",
                    }}
                  >
                    {m.label}
                  </button>
                );
              })}
            </div>
          </div>

          {/* Start Date */}
          <div>
            <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
              Freeze Start Date ({mode.toUpperCase()}) *
            </label>
            <input
              type="text"
              className="input"
              value={startDateInput}
              onChange={(e) => setStartDateInput(e.target.value)}
              placeholder={mode === "et" ? "DD/MM/YYYY" : "YYYY-MM-DD"}
              style={{ width: "100%" }}
              required
            />
          </div>

          {/* Period Mode */}
          {freezeMode === "period" && (
            <div>
              <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
                Duration (Days) *
              </label>
              <div style={{ display: "flex", gap: 8, marginBottom: 8 }}>
                {[15, 30, 40, 60, 90].map((d) => (
                  <button
                    key={d}
                    type="button"
                    className="button ghost"
                    onClick={() => setDurationDays(String(d))}
                    style={{
                      fontSize: 12,
                      padding: "4px 10px",
                      borderColor: durationDays === String(d) ? "var(--c-ffffff)" : undefined,
                      color: durationDays === String(d) ? "var(--c-ffffff)" : undefined,
                      background: durationDays === String(d) ? "rgba(var(--rgb-ov), 0.12)" : undefined,
                    }}
                  >
                    {d}d
                  </button>
                ))}
              </div>
              <input
                type="number"
                min="1"
                className="input"
                value={durationDays}
                onChange={(e) => setDurationDays(e.target.value)}
                placeholder="e.g. 40"
                style={{ width: "100%", fontWeight: 600 }}
                required
              />
            </div>
          )}

          {/* Date Range Mode */}
          {freezeMode === "date_range" && (
            <div>
              <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
                Freeze End Date ({mode.toUpperCase()}) *
              </label>
              <input
                type="text"
                className="input"
                value={endDateInput}
                onChange={(e) => setEndDateInput(e.target.value)}
                placeholder={mode === "et" ? "DD/MM/YYYY" : "YYYY-MM-DD"}
                style={{ width: "100%" }}
                required
              />
            </div>
          )}

          {/* Reason */}
          <div>
            <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
              Reason for Freezing (Optional)
            </label>
            <input
              type="text"
              className="input"
              value={reason}
              onChange={(e) => setReason(e.target.value)}
              placeholder="e.g. Traveling abroad, medical leave, personal request"
              style={{ width: "100%" }}
            />
          </div>

          {/* The add-on's freeze rule and this subscription's freeze history. Advisory only. */}
          <FreezeAdvisory
            memberId={subscription.member_id}
            subscriptionId={subscription.id}
            plannedDays={plannedFreezeDays(freezeMode, durationDays, startDateInput, endDateInput, calendar)}
          />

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
              className="button primary"
              disabled={loading}
              style={{ padding: "8px 20px", fontWeight: 700, background: "var(--c-f1f5f9)", color: "var(--c-0f172a)" }}
            >
              {loading ? "Freezing..." : "Freeze Subscription"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

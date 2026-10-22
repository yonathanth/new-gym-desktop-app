import { useState, useEffect, useMemo } from "react";
import FreezeAdvisory, { plannedFreezeDays } from "./FreezeAdvisory";
import {
  freezeMember,
  memberSubscriptionList,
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
  member: { id: number; full_name: string } | null;
  onFrozen: () => void;
}

type FreezeMode = "period" | "date_range" | "indefinite";

export default function MemberFreezeModal({
  open,
  onClose,
  member,
  onFrozen,
}: Props) {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);

  const [freezeMode, setFreezeMode] = useState<FreezeMode>("period");
  const [durationDays, setDurationDays] = useState<string>("30");
  const [startDateInput, setStartDateInput] = useState<string>("");
  const [endDateInput, setEndDateInput] = useState<string>("");
  const [reason, setReason] = useState<string>("");

  // Associated subscriptions
  const [activeAddons, setActiveAddons] = useState<MemberAdditionalSubscriptionDto[]>([]);
  const [freezeAddons, setFreezeAddons] = useState<boolean>(true);

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (open && member) {
      const today = new Date();
      setStartDateInput(formatDateForInput(today, calendar));

      const in30Days = new Date();
      in30Days.setDate(in30Days.getDate() + 30);
      setEndDateInput(formatDateForInput(in30Days, calendar));

      setFreezeMode("period");
      setDurationDays("30");
      setReason("");
      setError(null);
      setFreezeAddons(true);

      // Fetch member's active add-on subscriptions
      memberSubscriptionList(member.id)
        .then((subs) => {
          const list = Array.isArray(subs) ? subs : [];
          setActiveAddons(list.filter((s) => s.status === "active"));
        })
        .catch((err) => {
          console.warn("Could not load member active subscriptions:", err);
          setActiveAddons([]);
        });
    }
  }, [open, member, mode, calendar]);

  if (!open || !member) return null;

  const plannedDays = plannedFreezeDays(freezeMode, durationDays, startDateInput, endDateInput, calendar);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const startIso = parseInputToISO(startDateInput, calendar);
    if (!startIso) {
      setError("Please enter a valid freeze start date.");
      return;
    }

    let daysNum = 30;
    let endIso: string | null = null;

    if (freezeMode === "period") {
      const parsed = parseInt(durationDays, 10);
      if (isNaN(parsed) || parsed < 1 || parsed > 365) {
        setError("Freeze duration must be between 1 and 365 days.");
        return;
      }
      daysNum = parsed;
    } else if (freezeMode === "date_range") {
      endIso = parseInputToISO(endDateInput, calendar);
      if (!endIso) {
        setError("Please enter a valid freeze end date.");
        return;
      }
      const sDate = new Date(startIso);
      const eDate = new Date(endIso);
      if (sDate >= eDate) {
        setError("Freeze end date must be after freeze start date.");
        return;
      }
      daysNum = Math.max(1, Math.min(365, Math.round((eDate.getTime() - sDate.getTime()) / (1000 * 60 * 60 * 24))));
    } else if (freezeMode === "indefinite") {
      daysNum = 30; // fallback if needed
    }

    setLoading(true);
    setError(null);

    const cleanReason =
      freezeMode === "indefinite"
        ? reason.trim()
          ? `Indefinite freeze: ${reason.trim()}`
          : "Indefinite freeze"
        : reason.trim() || "Member requested freeze";

    const fullStartIso = startIso
      ? startIso.includes("T")
        ? startIso
        : `${startIso}T00:00:00.000Z`
      : new Date().toISOString();
    const fullEndIso = endIso
      ? endIso.includes("T")
        ? endIso
        : `${endIso}T23:59:59.999Z`
      : null;

    try {
      // 1. Freeze Member
      await freezeMember(member.id, {
        freeze_type: freezeMode,
        freeze_duration_days: freezeMode === "indefinite" ? 365 : daysNum,
        frozen_start_date: fullStartIso,
        frozen_until_date: freezeMode === "date_range" ? fullEndIso : null,
        reason: cleanReason,
      });

      // 2. Also freeze active add-ons if chosen
      if (freezeAddons && activeAddons.length > 0) {
        await Promise.all(
          activeAddons.map((sub) =>
            memberSubscriptionFreeze(sub.id, {
              freeze_type: freezeMode,
              freeze_duration_days: freezeMode === "period" ? daysNum : null,
              frozen_start_date: fullStartIso,
              frozen_until_date: freezeMode === "date_range" ? fullEndIso : null,
              frozen_reason: cleanReason,
            })
          )
        );
      }

      onFrozen();
      onClose();
    } catch (err: any) {
      const msg =
        err?.message ||
        (typeof err === "string" ? err : null) ||
        (typeof err?.data === "string" ? err.data : null) ||
        JSON.stringify(err) ||
        "Failed to freeze member";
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
          maxWidth: 480,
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
            padding: "16px 20px",
            borderBottom: "1px solid var(--c-27272e)",
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
          }}
        >
          <div>
            <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
              Freeze Member
            </h3>
            <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
              {member.full_name} (#{member.id})
            </span>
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
        <form onSubmit={handleSubmit} style={{ overflowY: "auto", padding: "18px 20px", display: "flex", flexDirection: "column", gap: 14 }}>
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
                max="365"
                className="input"
                value={durationDays}
                onChange={(e) => setDurationDays(e.target.value)}
                placeholder="e.g. 30"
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

          {/* Associated Subscriptions Freeze Option */}
          {activeAddons.length > 0 ? (
            <div
              style={{
                padding: "12px 14px",
                background: "var(--c-181820)",
                border: "1px solid var(--c-27272e)",
                borderRadius: 8,
              }}
            >
              <label style={{ display: "flex", alignItems: "flex-start", gap: 10, cursor: "pointer" }}>
                <input
                  type="checkbox"
                  checked={freezeAddons}
                  onChange={(e) => setFreezeAddons(e.target.checked)}
                  style={{ width: 16, height: 16, accentColor: "var(--c-ffffff)", marginTop: 2, cursor: "pointer" }}
                />
                <div>
                  <div style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>
                    Also freeze all active subscriptions ({activeAddons.length})
                  </div>
                  <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 2 }}>
                    {activeAddons.map((a) => a.service_name).join(", ")} will be frozen with the same method and duration.
                  </div>
                </div>
              </label>
            </div>
          ) : (
            <div style={{ fontSize: 12, color: "var(--c-64748b)", padding: "4px 2px" }}>
              Only the main membership will be frozen (no active more subscriptions).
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

          {/* The plan's freeze rule and this member's freeze history. Advisory only. */}
          {member && (
            <FreezeAdvisory
              memberId={member.id}
              label={activeAddons.length > 0 && freezeAddons ? "Membership" : undefined}
              plannedDays={plannedDays}
            />
          )}

          {/* Each add-on has its own freeze rule; warn about any this freeze would break. */}
          {member && freezeAddons &&
            activeAddons.map((sub) => (
              <FreezeAdvisory
                key={sub.id}
                memberId={member.id}
                subscriptionId={sub.id}
                label={sub.service_name}
                plannedDays={plannedDays}
                warningOnly
              />
            ))}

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
              {loading ? "Freezing..." : freezeAddons && activeAddons.length > 0 ? "Freeze Member & Subscriptions" : "Freeze Member"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

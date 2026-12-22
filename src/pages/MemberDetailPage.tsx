import { useEffect, useMemo, useState } from "react";
import {
  memberGetById,
  memberDelete,
  type MemberDto,
  serviceList,
  type ServiceDto,
  memberSubscriptionList,
  memberSubscriptionUnfreeze,
  memberSubscriptionCancel,
  type MemberAdditionalSubscriptionDto,
} from "../api/tauri";
import { formatDate } from "../utils/date";
import { useCalendar } from "../CalendarContext";
import MemberModal from "../components/MemberModal";
import ConfirmModal from "../components/ConfirmModal";
import HealthMetricsDisplay from "../components/HealthMetricsDisplay";
import MemberHistoryModal from "../components/MemberHistoryModal";
import MemberSubscriptionModal from "../components/MemberSubscriptionModal";
import MemberSubscriptionFreezeModal from "../components/MemberSubscriptionFreezeModal";
import MemberSubscriptionRenewModal from "../components/MemberSubscriptionRenewModal";
import AddonCorrectDatesModal from "../components/AddonCorrectDatesModal";
import { useAuth } from "../AuthContext";
import MemberFreezeModal from "../components/MemberFreezeModal";
import MemberUnfreezeModal from "../components/MemberUnfreezeModal";
import AccessMethodsManager from "../components/AccessMethodsManager";
import DeviceRecordPanel from "../components/DeviceRecordPanel";
import MemberRelationsPanel from "../components/MemberRelationsPanel";
import MemberGroupPanel from "../components/MemberGroupPanel";
import { useActiveAccessDevice } from "../utils/accessDevice";
import { useAddonSubscriptions } from "../utils/addonSubscriptionsConfig";
import TrainerSelect from "../components/TrainerSelect";
import { FreezeHistoryList } from "../components/FreezeAdvisory";
import { freezeHistory, freezeCheck, type FreezeHistoryDto } from "../api/tauri";
import { memberSubscriptionSetTrainer, memberTrainerGet, type PersonRefDto } from "../api/tauri";

export default function MemberDetailPage({
  id,
  onBack,
}: {
  id: number;
  onBack?: () => void;
}) {
  const [member, setMember] = useState<MemberDto | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [services, setServices] = useState<ServiceDto[]>([]);
  const [editing, setEditing] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [showPaymentHistory, setShowPaymentHistory] = useState(false);
  const [subscriptions, setSubscriptions] = useState<MemberAdditionalSubscriptionDto[]>([]);
  const [subModalOpen, setSubModalOpen] = useState(false);
  const [freezeModalSub, setFreezeModalSub] = useState<MemberAdditionalSubscriptionDto | null>(null);
  const [renewModalSub, setRenewModalSub] = useState<MemberAdditionalSubscriptionDto | null>(null);
  const [cancelModalSub, setCancelModalSub] = useState<MemberAdditionalSubscriptionDto | null>(null);
  const [correctModalSub, setCorrectModalSub] = useState<MemberAdditionalSubscriptionDto | null>(null);
  const { can } = useAuth();
  const canManageStaff = can("members.override");
  const [freezeMemberOpen, setFreezeMemberOpen] = useState(false);
  // An add-on unfreeze that would end its freeze before the minimum, awaiting a
  // second click. The rule is advisory, so it only asks.
  const [earlyUnfreeze, setEarlyUnfreeze] = useState<{ subId: number; days: number; min: number } | null>(null);
  const [showUnfreezeConfirm, setShowUnfreezeConfirm] = useState(false);
  const [feedback, setFeedback] = useState<{ type: "success" | "error"; message: string } | null>(null);
  const { terminalSelected } = useActiveAccessDevice();
  const addonSubscriptionsEnabled = useAddonSubscriptions();
  const { mode } = useCalendar();

  const loadSubscriptions = async () => {
    try {
      const subs = await memberSubscriptionList(id);
      setSubscriptions(subs);
      // Add-on freezes and unfreezes land here, so the history follows them.
      freezeHistory(id).then(setFreezes).catch(() => {});
    } catch (e) {
      console.error("Failed to load member subscriptions", e);
    }
  };

  const [trainer, setTrainer] = useState<PersonRefDto | null>(null);
  const [freezes, setFreezes] = useState<FreezeHistoryDto[]>([]);

  const loadMember = async () => {
    try {
      const [m, svc, t, fz] = await Promise.all([
        memberGetById(id),
        serviceList(),
        memberTrainerGet(id).catch(() => null),
        freezeHistory(id).catch(() => [] as FreezeHistoryDto[]),
      ]);
      setMember(m);
      setServices(svc);
      setTrainer(t);
      setFreezes(fz);
    } catch (e: any) {
      console.error("Failed to load member", { id, error: e });
      setError(e?.message || "Failed to load member");
    }
  };

  useEffect(() => {
    setLoading(true);
    setError(null);
    loadMember().finally(() => setLoading(false));
    loadSubscriptions();
  }, [id]);

  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);

  const service = useMemo(() => {
    if (!member?.service_id) return null;
    return services.find((s) => s.id === member.service_id) || null;
  }, [member, services]);

  const serviceName = service ? service.name : member?.service_id ? String(member.service_id) : "—";

  const remainingDays = useMemo(() => {
    if (!member?.subscription_end_date) return null;
    const end = new Date(member.subscription_end_date).getTime();
    const now = Date.now();
    const diff = Math.ceil((end - now) / (1000 * 60 * 60 * 24));
    return diff;
  }, [member?.subscription_end_date]);

  const initials = useMemo(() => {
    if (!member?.full_name) return "M";
    const parts = member.full_name.trim().split(" ");
    if (parts.length >= 2) {
      return (parts[0][0] + parts[1][0]).toUpperCase();
    }
    return member.full_name.slice(0, 2).toUpperCase();
  }, [member?.full_name]);

  const statusColor =
    member?.status === "active"
      ? "var(--c-4ade80)"
      : member?.status === "pending"
      ? "var(--c-fbbf24)"
      : member?.status === "frozen"
      ? "var(--c-38bdf8)"
      : "var(--c-f87171)";

  const tierBadge = useMemo(() => {
    const tier = (member?.membership_tier || "").toLowerCase();
    if (!tier) return null;
    const colors: Record<string, { bg: string; border: string; text: string }> = {
      silver: { bg: "rgba(var(--rgb-slate), 0.12)", border: "rgba(var(--rgb-slate), 0.3)", text: "var(--c-cbd5e1)" },
      gold: { bg: "rgba(var(--rgb-amber), 0.12)", border: "rgba(var(--rgb-amber), 0.3)", text: "var(--c-fbbf24)" },
      platinum: { bg: "rgba(var(--rgb-sky), 0.12)", border: "rgba(var(--rgb-sky), 0.3)", text: "var(--c-38bdf8)" },
      bright: { bg: "rgba(var(--rgb-green), 0.12)", border: "rgba(var(--rgb-green), 0.3)", text: "var(--c-4ade80)" },
    };
    const c = colors[tier] || { bg: "rgba(var(--rgb-slate), 0.12)", border: "rgba(var(--rgb-slate), 0.3)", text: "var(--c-94a3b8)" };
    return (
      <span
        style={{
          textTransform: "capitalize",
          padding: "3px 8px",
          borderRadius: 6,
          fontSize: 12,
          fontWeight: 600,
          border: `1px solid ${c.border}`,
          background: c.bg,
          color: c.text,
        }}
      >
        {tier} Tier
      </span>
    );
  }, [member?.membership_tier]);

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 18,
        width: "100%",
        maxWidth: "100%",
        minWidth: 0,
        boxSizing: "border-box",
        background: "var(--c-09090b)",
        padding: 24,
        borderRadius: 12,
        border: "1px solid var(--c-27272e)",
      }}
    >
      {/* Header Bar */}
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          flexWrap: "wrap",
          gap: 16,
          width: "100%",
          paddingBottom: 16,
          borderBottom: "1px solid var(--c-27272e)",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 14, flexWrap: "wrap" }}>
          {/* Avatar Monogram */}
          <div
            style={{
              width: 48,
              height: 48,
              borderRadius: 8,
              background: "var(--c-18181b)",
              border: "1px solid var(--c-27272e)",
              display: "grid",
              placeItems: "center",
              fontSize: 17,
              fontWeight: 700,
              color: "var(--c-ffffff)",
            }}
          >
            {initials}
          </div>

          <div>
            <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
              <h2 style={{ margin: 0, fontSize: 20, fontWeight: 700, color: "var(--c-ffffff)" }}>
                {member?.full_name ?? "Member Profile"}
              </h2>

              {member && (
                <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
                  <span
                    style={{
                      fontSize: 12,
                      fontWeight: 600,
                      color: statusColor,
                      textTransform: "capitalize",
                      padding: "2px 8px",
                      borderRadius: 6,
                      background: `color-mix(in srgb, ${statusColor} 9%, transparent)`,
                      border: `1px solid color-mix(in srgb, ${statusColor} 25%, transparent)`,
                    }}
                  >
                    {member.status}
                  </span>
                  {tierBadge}
                </div>
              )}
            </div>

            <div style={{ display: "flex", gap: 10, alignItems: "center", marginTop: 4, fontSize: 13, color: "var(--c-94a3b8)" }}>
              {member && (
                <>
                  <span>ID: <strong style={{ color: "var(--c-cbd5e1)", fontFamily: "monospace" }}>#{member.id}</strong></span>
                  <span>·</span>
                  <span>Registered: {formatDate(member.first_registered_at, calendar)}</span>
                </>
              )}
            </div>
          </div>
        </div>

        {/* Action Controls */}
        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <button className="button ghost" onClick={onBack} style={{ fontSize: 13, padding: "7px 14px" }}>
            ← Back
          </button>
          <button
            className="button ghost"
            onClick={() => setShowPaymentHistory(true)}
            style={{
              fontSize: 13,
              padding: "7px 14px",
              display: "flex",
              alignItems: "center",
              gap: 6,
            }}
          >
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
              <circle cx="12" cy="12" r="9" />
              <polyline points="12 7 12 12 15 14" />
            </svg>
            History
          </button>
          {can("members.freeze") && member && member.status === "active" && (
            <button
              className="button ghost"
              onClick={() => setFreezeMemberOpen(true)}
              style={{ fontSize: 13, padding: "7px 14px" }}
            >
              Freeze
            </button>
          )}
          {can("members.freeze") && member && member.status === "frozen" && (
            <button
              className="button ghost"
              onClick={() => setShowUnfreezeConfirm(true)}
              style={{
                fontSize: 13,
                padding: "7px 14px",
                color: "var(--c-ffffff)",
                border: "1px solid var(--c-ffffff)",
                background: "rgba(var(--rgb-ov), 0.08)",
              }}
            >
              Unfreeze
            </button>
          )}
          {can("members.edit") && (
            <button className="button ghost" onClick={() => setEditing(true)} style={{ fontSize: 13, padding: "7px 14px" }}>
              Edit
            </button>
          )}
          {can("members.delete") && (
            <button className="button danger" onClick={() => setConfirmDelete(true)} style={{ fontSize: 13, padding: "7px 14px" }}>
              Delete
            </button>
          )}
        </div>
      </div>

      {feedback && (
        <div
          style={{
            padding: "12px 16px",
            background: feedback.type === "success" ? "rgba(var(--rgb-green), 0.12)" : "rgba(239, 68, 68, 0.12)",
            border: feedback.type === "success" ? "1px solid rgba(var(--rgb-green), 0.3)" : "1px solid rgba(239, 68, 68, 0.3)",
            borderRadius: 8,
            color: feedback.type === "success" ? "var(--c-4ade80)" : "var(--c-fca5a5)",
            fontSize: 13,
            fontWeight: 500,
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
          }}
        >
          <span>{feedback.message}</span>
          <button
            onClick={() => setFeedback(null)}
            style={{
              background: "none",
              border: "none",
              color: "inherit",
              cursor: "pointer",
              fontSize: 14,
              padding: "0 4px",
            }}
          >
            ✕
          </button>
        </div>
      )}

      {loading ? (
        <div style={{ padding: "40px 16px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
          Loading member details...
        </div>
      ) : error ? (
        <div style={{ padding: "14px", background: "rgba(239, 68, 68, 0.12)", border: "1px solid rgba(239, 68, 68, 0.4)", borderRadius: 8, color: "var(--c-fca5a5)", fontSize: 13 }}>
          {error}
        </div>
      ) : member ? (
        <>
          {/* Main 2-Column Simple Layout */}
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "1.2fr 1fr",
              gap: 18,
              width: "100%",
              boxSizing: "border-box",
            }}
          >
            {/* Left Card: Member Profile */}
            <div
              style={{
                background: "var(--c-141417)",
                borderRadius: 10,
                padding: "20px 22px",
                border: "1px solid var(--c-27272e)",
              }}
            >
              <h4 style={{ margin: "0 0 16px 0", fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>
                Member Details
              </h4>

              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "14px 20px" }}>
                <DetailRow label="Phone" value={member.phone_number || "—"} isMono />
                <DetailRow
                  label="Telegram"
                  value={member.telegram_username ? `@${member.telegram_username.replace(/^@/, "")}` : "—"}
                  accent={member.telegram_username ? "var(--c-38bdf8)" : undefined}
                />
                <DetailRow label="Email" value={member.email || "—"} />
                <DetailRow
                  label="Age & Gender"
                  value={member.age != null ? `${member.age} yrs · ${member.gender || ""}` : member.gender || "—"}
                />
                <DetailRow label="Height" value={member.height ? `${member.height} cm` : "—"} />
                <DetailRow label="Blood Type" value={member.blood_type || "—"} />
                <DetailRow label="Trainer" value={trainer?.full_name ?? "—"} />
                {member.heard_from && <DetailRow label="Heard about us" value={member.heard_from} />}

                {member.objective && (
                  <div style={{ gridColumn: "1 / -1", paddingTop: 4 }}>
                    <div style={{ fontSize: 11, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em", marginBottom: 2 }}>
                      Fitness Objective
                    </div>
                    <div style={{ fontSize: 13.5, color: "var(--c-ffffff)" }}>
                      {member.objective}
                    </div>
                  </div>
                )}

                {member.remark && (
                  <div style={{ gridColumn: "1 / -1", paddingTop: 4 }}>
                    <div style={{ fontSize: 11, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em", marginBottom: 2 }}>
                      Remarks & Notes
                    </div>
                    <div style={{ fontSize: 13, color: "var(--c-cbd5e1)", lineHeight: 1.4 }}>
                      {member.remark}
                    </div>
                  </div>
                )}

                {/* Relations come from the shared phone number, so they live beside it. */}
                <div style={{ gridColumn: "1 / -1" }}>
                  <MemberRelationsPanel
                    memberId={member.id}
                    memberName={member.full_name}
                    phoneNumber={member.phone_number}
                  />
                </div>

                <div style={{ gridColumn: "1 / -1" }}>
                  <MemberGroupPanel memberId={member.id} />
                </div>
              </div>
            </div>

            {/* Right Card: Subscription */}
            <div
              style={{
                background: "var(--c-141417)",
                borderRadius: 10,
                padding: "20px 22px",
                border: "1px solid var(--c-27272e)",
                display: "flex",
                flexDirection: "column",
                gap: 14,
              }}
            >
              <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>
                Subscription
              </h4>

              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "14px 20px" }}>
                <div style={{ gridColumn: "1 / -1" }}>
                  <div style={{ fontSize: 11, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em", marginBottom: 2 }}>
                    Service Plan
                  </div>
                  <div style={{ fontSize: 15, fontWeight: 700, color: "var(--c-ffffff)" }}>
                    {serviceName}
                  </div>
                  {service && (
                    <div style={{ fontSize: 12, color: "var(--c-94a3b8)", marginTop: 2 }}>
                      {service.period} Days {service.price != null ? `· ${service.price} ETB` : ""}
                    </div>
                  )}
                </div>

                <DetailRow label="Start Date" value={formatDate(member.subscription_start_date, calendar)} />
                <DetailRow label="End Date" value={formatDate(member.subscription_end_date, calendar)} />

                <DetailRow
                  label="Subscription Term"
                  value={remainingDays == null ? "—" : remainingDays <= 0 ? "Expired" : `${remainingDays} Days Left`}
                  accent={remainingDays != null && remainingDays <= 0 ? "var(--c-f87171)" : remainingDays != null && remainingDays <= 7 ? "var(--c-fbbf24)" : "var(--c-4ade80)"}
                  bold
                />

                <DetailRow
                  label="Check-ins"
                  value={`${member.subscription_used_count} sessions`}
                  isMono
                />

                {/*
                  Only meaningful for the USB reader, where the template is stored in
                  this database. A terminal keeps its templates on the device, so this
                  row would read "Not Enrolled" for everyone; the Access Methods panel
                  below reports the truth in that mode instead.
                */}
                {!terminalSelected && (
                  <DetailRow
                    label="Biometric Scan"
                    value={Boolean(member.fingerprint_template) ? "Enrolled" : "Not Enrolled"}
                    accent={member.fingerprint_template ? "var(--c-4ade80)" : "var(--c-fbbf24)"}
                  />
                )}

                <DetailRow
                  label="Frozen Status"
                  value={
                    member.frozen
                      ? member.frozen_reason?.toLowerCase().includes("indefinite") ||
                        !member.freeze_duration_requested ||
                        member.freeze_duration_requested >= 365
                        ? "Frozen (Indefinite)"
                        : `Frozen (${member.freeze_duration_requested}d)`
                      : "Active"
                  }
                  accent={member.frozen ? "var(--c-ffffff)" : undefined}
                />
              </div>

              {member.status === "frozen" && (
                <div
                  style={{
                    background: "rgba(var(--rgb-ov), 0.06)",
                    border: "1px solid rgba(var(--rgb-ov), 0.2)",
                    borderRadius: 8,
                    padding: "12px 14px",
                    marginTop: 6,
                  }}
                >
                  <div style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>
                    {member.frozen_reason?.toLowerCase().includes("indefinite") ||
                    !member.freeze_duration_requested ||
                    member.freeze_duration_requested >= 365
                      ? "Frozen Indefinitely"
                      : `Frozen for ${member.freeze_duration_requested} days`}
                  </div>
                  {member.frozen_reason &&
                    !member.frozen_reason.toLowerCase().startsWith("indefinite freeze") && (
                      <div style={{ fontSize: 12, color: "var(--c-94a3b8)", marginTop: 4 }}>
                        Reason: {member.frozen_reason}
                      </div>
                    )}
                  {member.frozen_start_date && (
                    <div style={{ fontSize: 11.5, color: "var(--c-64748b)", marginTop: 3 }}>
                      Frozen since {formatDate(member.frozen_start_date, calendar)}
                    </div>
                  )}
                </div>
              )}
            </div>
          </div>

          {/*
            With a network terminal the templates live on the device, so the credential
            list is the source of truth for what this member can use to get in. With the
            USB reader this section is not shown at all.
          */}
          {terminalSelected && (
            <div
              style={{
                background: "var(--c-141417)",
                borderRadius: 10,
                padding: "20px 22px",
                border: "1px solid var(--c-27272e)",
                width: "100%",
                boxSizing: "border-box",
                display: "grid",
                gap: 14,
              }}
            >
              <div>
                <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>Door access</h4>
                <p style={{ margin: "3px 0 0", fontSize: 12.5, color: "var(--c-94a3b8)" }}>
                  How this member gets in, and what the terminal holds for them.
                </p>
              </div>
              <div
                style={{
                  display: "grid",
                  gridTemplateColumns: "repeat(auto-fit, minmax(320px, 1fr))",
                  gap: 18,
                  alignItems: "start",
                }}
              >
                <AccessMethodsManager
                  subjectType="member"
                  subjectId={member.id}
                  personName={member.full_name}
                />
                <DeviceRecordPanel subjectType="member" subjectId={member.id} />
              </div>
            </div>
          )}

          {/* Every freeze of the membership and add-ons, newest first. */}
          {freezes.length > 0 && (
            <div
              style={{
                background: "var(--c-141417)",
                borderRadius: 10,
                padding: "20px 22px",
                border: "1px solid var(--c-27272e)",
                width: "100%",
                boxSizing: "border-box",
                display: "grid",
                gap: 12,
              }}
            >
              <div style={{ display: "flex", alignItems: "baseline", gap: 10 }}>
                <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>Freeze history</h4>
                <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
                  {freezes.length} freeze{freezes.length === 1 ? "" : "s"} ·{" "}
                  {freezes.reduce((sum, f) => sum + f.days_used, 0)} days in total
                </span>
              </div>
              <FreezeHistoryList history={freezes} showPlan calendar={calendar} />
            </div>
          )}

          {/* Additional Subscriptions & Services Section */}
          {addonSubscriptionsEnabled && (
            <div
              style={{
                background: "var(--c-141417)",
              borderRadius: 10,
              padding: "20px 22px",
              border: "1px solid var(--c-27272e)",
              width: "100%",
              boxSizing: "border-box",
            }}
          >
            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                flexWrap: "wrap",
                gap: 12,
                marginBottom: 16,
              }}
            >
              <div>
                <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>
                  More Subscriptions
                </h4>
                <p style={{ margin: "3px 0 0", fontSize: 12.5, color: "var(--c-94a3b8)" }}>
                  Classes, personal training, spa & wellness, and other services subscribed by this member.
                </p>
              </div>

              <button
                type="button"
                className="button"
                onClick={() => setSubModalOpen(true)}
                style={{ fontSize: 12.5, padding: "6px 14px", fontWeight: 600 }}
              >
                + Add Subscription
              </button>
            </div>

            {subscriptions.length === 0 ? (
              <div
                style={{
                  padding: "24px 16px",
                  textAlign: "center",
                  background: "var(--c-0e0e11)",
                  borderRadius: 8,
                  border: "1px dashed var(--c-27272e)",
                  color: "var(--c-94a3b8)",
                  fontSize: 13,
                }}
              >
                No additional subscriptions active or recorded for this member. Click "+ Add Subscription" to subscribe.
              </div>
            ) : (
              <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(320px, 1fr))", gap: 14 }}>
                {subscriptions.map((sub) => {
                  const isFrozen = sub.status === "frozen";
                  const isExpired = sub.status === "expired";
                  const isCanceled = sub.status === "canceled";
                  const isActive = sub.status === "active";

                  const statusColor = isFrozen
                    ? "var(--c-38bdf8)"
                    : isActive
                    ? "var(--c-4ade80)"
                    : isExpired
                    ? "var(--c-f87171)"
                    : "var(--c-94a3b8)";

                  return (
                    <div
                      key={sub.id}
                      style={{
                        background: "var(--c-0e0e11)",
                        border: isFrozen
                          ? "1px solid rgba(var(--rgb-sky), 0.4)"
                          : isActive
                          ? "1px solid var(--c-27272e)"
                          : "1px solid rgba(var(--rgb-ov), 0.05)",
                        borderRadius: 8,
                        padding: "14px 16px",
                        display: "flex",
                        flexDirection: "column",
                        gap: 10,
                      }}
                    >
                      {/* Top row: Name, Category, Status Pill */}
                      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", gap: 10 }}>
                        <div>
                          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                            <div
                              style={{
                                width: 8,
                                height: 8,
                                borderRadius: "50%",
                                background: sub.service_color || "var(--c-38bdf8)",
                              }}
                            />
                            <span style={{ fontSize: 14, fontWeight: 700, color: "var(--c-ffffff)" }}>
                              {sub.service_name}
                            </span>
                          </div>
                          <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 2 }}>
                            <span style={{ textTransform: "capitalize" }}>{sub.service_category.replace("_", " ")}</span>
                            {sub.variant_name && <span style={{ color: "var(--c-cbd5e1)" }}> · {sub.variant_name}</span>}
                          </div>
                        </div>

                        <span
                          style={{
                            fontSize: 11.5,
                            fontWeight: 700,
                            color: statusColor,
                            background: `color-mix(in srgb, ${statusColor} 9%, transparent)`,
                            padding: "3px 8px",
                            borderRadius: 6,
                            textTransform: "capitalize",
                          }}
                        >
                          {sub.status}
                        </span>
                      </div>

                      {/* Term & Remaining Days */}
                      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "8px 12px", background: "var(--c-141417)", padding: "8px 12px", borderRadius: 6, fontSize: 12 }}>
                        <div>
                          <div style={{ color: "var(--c-94a3b8)", fontSize: 11 }}>Start Date</div>
                          <div style={{ color: "var(--c-ffffff)", fontWeight: 500 }}>{formatDate(sub.start_date, calendar)}</div>
                        </div>
                        <div>
                          <div style={{ color: "var(--c-94a3b8)", fontSize: 11 }}>End Date</div>
                          <div style={{ color: "var(--c-ffffff)", fontWeight: 500 }}>{formatDate(sub.end_date, calendar)}</div>
                        </div>
                        <div>
                          <div style={{ color: "var(--c-94a3b8)", fontSize: 11 }}>Days Left</div>
                          <div style={{ color: statusColor, fontWeight: 700 }}>
                            {isFrozen
                              ? `${sub.remaining_days}d (Frozen)`
                              : isExpired
                              ? "Expired"
                              : isCanceled
                              ? "Canceled"
                              : `${sub.remaining_days} days`}
                          </div>
                        </div>
                        <div>
                          <div style={{ color: "var(--c-94a3b8)", fontSize: 11 }}>Paid Amount</div>
                          <div style={{ color: "var(--c-ffffff)", fontWeight: 600 }}>
                            {sub.price_paid <= 0 ? "FREE" : `${sub.price_paid} ETB`}
                          </div>
                        </div>
                        {/* Trainer for this add-on: changeable in place, saved on pick. */}
                        <div style={{ gridColumn: "1 / -1" }}>
                          <div style={{ color: "var(--c-94a3b8)", fontSize: 11, marginBottom: 3 }}>Trainer</div>
                          <TrainerSelect
                            value={sub.trainer_staff_id ?? null}
                            onChange={async (staffId) => {
                              try {
                                await memberSubscriptionSetTrainer(sub.id, staffId);
                                loadSubscriptions();
                              } catch (e) {
                                console.error("Failed to set trainer", e);
                              }
                            }}
                            style={{ width: "100%", fontSize: 12, padding: "4px 8px" }}
                          />
                        </div>
                      </div>

                      {/* Frozen details */}
                      {isFrozen && (
                        <div style={{ fontSize: 11.5, color: "var(--c-38bdf8)", background: "rgba(var(--rgb-sky), 0.08)", padding: "6px 10px", borderRadius: 6 }}>
                          Frozen since {formatDate(sub.frozen_start_date || sub.updated_at, calendar)}
                          {sub.frozen_reason ? ` · ${sub.frozen_reason}` : ""}
                        </div>
                      )}

                      {/* Notes */}
                      {sub.notes && (
                        <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", fontStyle: "italic" }}>
                          {sub.notes}
                        </div>
                      )}

                      {/* Actions */}
                      <div style={{ display: "flex", gap: 8, marginTop: 4, flexWrap: "wrap" }}>
                        <button
                          type="button"
                          className="button ghost"
                          onClick={() => setRenewModalSub(sub)}
                          style={{ fontSize: 11.5, padding: "4px 10px", borderRadius: 6 }}
                        >
                          Renew / Extend
                        </button>

                        {canManageStaff && sub.status !== "canceled" && (
                          <button
                            type="button"
                            className="button ghost"
                            onClick={() => setCorrectModalSub(sub)}
                            style={{ fontSize: 11.5, padding: "4px 10px", borderRadius: 6 }}
                          >
                            Correct dates
                          </button>
                        )}

                        {isActive && (
                          <button
                            type="button"
                            className="button ghost"
                            onClick={() => setFreezeModalSub(sub)}
                            style={{ fontSize: 11.5, padding: "4px 10px", borderRadius: 6, color: "var(--c-38bdf8)" }}
                          >
                            Freeze
                          </button>
                        )}

                        {isFrozen && (
                          <button
                            type="button"
                            className="button ghost"
                            onClick={async () => {
                              try {
                                if (earlyUnfreeze?.subId !== sub.id) {
                                  const check = await freezeCheck(id, sub.id, null).catch(() => null);
                                  if (check?.early_unfreeze && check.rule.min_days != null) {
                                    setEarlyUnfreeze({
                                      subId: sub.id,
                                      days: check.current_frozen_days ?? 0,
                                      min: check.rule.min_days,
                                    });
                                    return;
                                  }
                                }
                                setEarlyUnfreeze(null);
                                await memberSubscriptionUnfreeze(sub.id);
                                loadSubscriptions();
                              } catch (err: any) {
                                alert(err?.message || "Failed to unfreeze");
                              }
                            }}
                            style={{ fontSize: 11.5, padding: "4px 10px", borderRadius: 6, color: "var(--c-4ade80)" }}
                          >
                            {earlyUnfreeze?.subId === sub.id ? "Unfreeze anyway" : "Unfreeze"}
                          </button>
                        )}
                        {isFrozen && earlyUnfreeze?.subId === sub.id && (
                          <span
                            style={{ fontSize: 11.5, color: "var(--c-fbbf24)", display: "inline-flex", alignItems: "center", gap: 6 }}
                          >
                            Frozen {earlyUnfreeze.days} day{earlyUnfreeze.days === 1 ? "" : "s"}; minimum is {earlyUnfreeze.min}.
                            <button
                              type="button"
                              className="button ghost"
                              onClick={() => setEarlyUnfreeze(null)}
                              style={{ fontSize: 11, padding: "2px 8px" }}
                            >
                              Keep frozen
                            </button>
                          </span>
                        )}

                        {!isCanceled && (
                          <button
                            type="button"
                            className="button ghost"
                            onClick={() => setCancelModalSub(sub)}
                            style={{ fontSize: 11.5, padding: "4px 10px", borderRadius: 6, color: "var(--c-f87171)" }}
                          >
                            Cancel
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        )}

        {/* Health Metrics Section */}
          <div style={{ width: "100%" }}>
            <HealthMetricsDisplay memberId={member.id} />
          </div>
        </>
      ) : null}

      {/* Edit Member Modal */}
      {editing && member ? (
        <MemberModal
          open={editing}
          onClose={() => setEditing(false)}
          initial={member}
          onSaved={(m) => {
            // The form closes itself when it is done; closing it here would cut off
            // the shared-phone question it may still ask.
            setMember(m);
            memberTrainerGet(m.id).then(setTrainer).catch(() => {});
          }}
        />
      ) : null}

      {/* Delete Confirmation Modal */}
      <ConfirmModal
        open={confirmDelete}
        title="Delete Member"
        message="Are you sure you want to delete this member record? This action cannot be undone."
        danger
        confirmLabel="Delete Member"
        onClose={() => setConfirmDelete(false)}
        onConfirm={async () => {
          if (!member) return;
          try {
            await memberDelete(member.id);
            onBack?.();
            window.dispatchEvent(new CustomEvent("members:refresh"));
          } catch (e: any) {
            console.error("Delete member failed", { id: member?.id, error: e });
            alert(e?.message || "Failed to delete member");
          } finally {
            setConfirmDelete(false);
          }
        }}
      />

      {/* History Modal */}
      {showPaymentHistory && member && (
        <MemberHistoryModal
          open={showPaymentHistory}
          onClose={() => setShowPaymentHistory(false)}
          memberId={member.id}
          memberName={member.full_name}
        />
      )}

      {/* Add Subscription Modal */}
      {subModalOpen && member && (
        <MemberSubscriptionModal
          open={subModalOpen}
          onClose={() => setSubModalOpen(false)}
          memberId={member.id}
          memberSubscriptionStartDate={member.subscription_start_date}
          memberSubscriptionEndDate={member.subscription_end_date}
          memberServiceId={member.service_id}
          onSubscribed={loadSubscriptions}
        />
      )}

      {/* Freeze Member Modal */}
      {member && freezeMemberOpen && (
        <MemberFreezeModal
          open={freezeMemberOpen}
          member={member}
          onClose={() => setFreezeMemberOpen(false)}
          onFrozen={() => {
            setFreezeMemberOpen(false);
            loadMember();
            if (addonSubscriptionsEnabled) {
              loadSubscriptions();
            }
            setFeedback({
              type: "success",
              message: `${member.full_name} has been frozen successfully.`,
            });
          }}
        />
      )}

      {/* Unfreeze Member Modal */}
      <MemberUnfreezeModal
        open={showUnfreezeConfirm}
        member={member}
        onClose={() => setShowUnfreezeConfirm(false)}
        onUnfrozen={({ addonsUnfrozen }) => {
          loadMember();
          loadSubscriptions();
          if (member) {
            setFeedback({
              type: "success",
              message:
                addonsUnfrozen > 0
                  ? `${member.full_name} and ${addonsUnfrozen} add-on subscription${addonsUnfrozen === 1 ? "" : "s"} have been unfrozen.`
                  : `${member.full_name} has been unfrozen successfully.`,
            });
          }
        }}
      />

      {/* Freeze Subscription Modal */}
      {freezeModalSub && (
        <MemberSubscriptionFreezeModal
          open={Boolean(freezeModalSub)}
          onClose={() => setFreezeModalSub(null)}
          subscription={freezeModalSub}
          onFrozen={loadSubscriptions}
        />
      )}

      {/* Renew Subscription Modal */}
      {renewModalSub && (
        <MemberSubscriptionRenewModal
          open={Boolean(renewModalSub)}
          onClose={() => setRenewModalSub(null)}
          subscription={renewModalSub}
          onRenewed={loadSubscriptions}
        />
      )}

      {correctModalSub && (
        <AddonCorrectDatesModal
          subscription={correctModalSub}
          onClose={() => setCorrectModalSub(null)}
          onSaved={loadSubscriptions}
        />
      )}

      {/* Cancel Subscription Confirmation Modal */}
      {cancelModalSub && (
        <ConfirmModal
          open={Boolean(cancelModalSub)}
          title="Cancel Subscription"
          message={`Are you sure you want to cancel the subscription to "${cancelModalSub.service_name}"?`}
          danger
          confirmLabel="Cancel Subscription"
          onClose={() => setCancelModalSub(null)}
          onConfirm={async () => {
            try {
              await memberSubscriptionCancel(cancelModalSub.id, "Cancelled by staff from member detail");
              setCancelModalSub(null);
              loadSubscriptions();
            } catch (err: any) {
              alert(err?.message || "Failed to cancel subscription");
            }
          }}
        />
      )}
    </div>
  );
}

function DetailRow({
  label,
  value,
  isMono,
  accent,
  bold,
}: {
  label: string;
  value: string;
  isMono?: boolean;
  accent?: string;
  bold?: boolean;
}) {
  return (
    <div>
      <div style={{ fontSize: 11, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em", marginBottom: 2 }}>
        {label}
      </div>
      <div
        style={{
          fontSize: 13.5,
          color: accent || "var(--c-ffffff)",
          fontFamily: isMono ? "monospace" : "inherit",
          fontWeight: bold ? 700 : 500,
        }}
      >
        {value}
      </div>
    </div>
  );
}

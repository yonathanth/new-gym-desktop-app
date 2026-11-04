import { useEffect, useMemo, useState } from "react";
import { useSponsored } from "../hooks/useSponsored";
import {
  isGroupPlan,
  memberCancelRenewal,
  memberGetById,
  memberQueuedPlan,
  memberRenewAhead,
  paymentMethodList,
  serviceList,
  settingsGet,
  smsSendRenewalThankYou,
  type CalculateDiscountResult,
  type MemberDto,
  type PaymentMethodDto,
  type QueuedPlanDto,
  type ServiceDto,
} from "../api/tauri";
import DiscountSelector from "./DiscountSelector";
import { useCalendar } from "../CalendarContext";
import { useAuth } from "../AuthContext";
import { formatDate } from "../utils/date";
import { getMemberFieldsConfig } from "../utils/memberFieldsConfig";
import { useSmsOptions } from "../hooks/useSmsOptions";

interface Props {
  memberId: number;
  /** The member's group, if any: renewing alone takes them out of it. */
  groupName?: string | null;
  onClose: () => void;
  /** Something changed: a renewal was taken or cancelled. */
  onDone: () => void;
}

const DAY = 86_400_000;

/**
 * Takes a renewal from a member still on their current period.
 *
 * The payment is booked now; the new period waits and starts where the current one
 * ends, so paying early never costs the member days and nobody has to move a start
 * date by hand. When one is already waiting, shows it instead, and lets an admin or
 * supervisor cancel it with a refund.
 */
export default function RenewAheadModal({ memberId, groupName, onClose, onDone }: Props) {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);
  const { can } = useAuth();
  const canManageStaff = can("members.override");
  const fieldsConfig = useMemo(() => getMemberFieldsConfig(), []);

  // Sponsored offerings are marked; only those allowed can pick one (the backend checks too).
  const { isSponsored, blocked: sponsoredBlocked } = useSponsored();
  const [member, setMember] = useState<MemberDto | null>(null);
  const [queued, setQueued] = useState<QueuedPlanDto | null>(null);
  const [services, setServices] = useState<ServiceDto[]>([]);
  const [paymentMethods, setPaymentMethods] = useState<PaymentMethodDto[]>([]);
  const [serviceId, setServiceId] = useState<number | null>(null);
  const [paymentMethodId, setPaymentMethodId] = useState<number | "">("");
  const [discount, setDiscount] = useState<CalculateDiscountResult | null>(null);
  const [includesTrainer, setIncludesTrainer] = useState(false);
  const [trainerAmount, setTrainerAmount] = useState("0");
  const smsOptions = useSmsOptions();
  const [sendSms, setSendSms] = useState(false);
  // Settings → SMS decides whether the box shows; when it does, it starts ticked.
  useEffect(() => setSendSms(smsOptions.thankYou), [smsOptions.thankYou]);
  const [cancelReason, setCancelReason] = useState("");
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    Promise.all([
      memberGetById(memberId),
      memberQueuedPlan(memberId),
      serviceList(),
      paymentMethodList(),
      settingsGet().catch(() => null),
    ])
      .then(([m, q, svcs, pms, settings]) => {
        if (cancelled) return;
        // Group plans renew together, from the Groups page.
        const solo = svcs.filter((s) => s.status === "active" && !isGroupPlan(s));
        setMember(m);
        setQueued(q);
        setServices(solo);
        setServiceId(solo.find((s) => s.id === m.service_id)?.id ?? solo[0]?.id ?? null);
        setPaymentMethods(pms.filter((p) => p.is_active));
        setTrainerAmount(String(settings?.trainer_add_on_default_amount ?? 0));
      })
      .catch((e: any) => !cancelled && setError(e?.message || String(e)))
      .finally(() => !cancelled && setLoading(false));
    return () => {
      cancelled = true;
    };
  }, [memberId]);

  const service = services.find((s) => s.id === serviceId) ?? null;
  const price = service ? Number(service.price) : 0;
  const charge = discount ? discount.final_amount : price;
  const fmt = (d: string | number | Date) => formatDate(d, calendar);
  const startsAt = member ? new Date(member.subscription_end_date) : null;
  const endsAt = startsAt && service ? new Date(startsAt.getTime() + service.period * DAY) : null;

  const confirm = async () => {
    if (!service) {
      setError("Choose a plan to renew with.");
      return;
    }
    if (charge > 0 && paymentMethodId === "") {
      setError("Choose a payment method.");
      return;
    }
    const trainer = fieldsConfig.trainer && includesTrainer ? parseFloat(trainerAmount) : 0;
    setSaving(true);
    setError(null);
    try {
      await memberRenewAhead(memberId, {
        new_service_id: service.id,
        payment_method_id: paymentMethodId === "" ? null : paymentMethodId,
        includes_trainer: fieldsConfig.trainer && includesTrainer,
        trainer_add_on_amount: Number.isFinite(trainer) && trainer > 0 ? trainer : 0,
        discount_code: discount?.discount_code ?? null,
        discount_amount: discount?.discount_amount ?? null,
      });
      if (smsOptions.thankYou && sendSms) {
        await smsSendRenewalThankYou(memberId).catch(() => {});
      }
      onDone();
      onClose();
    } catch (e: any) {
      setError(e?.message || "Renewal failed");
    } finally {
      setSaving(false);
    }
  };

  const cancelQueued = async () => {
    if (!cancelReason.trim()) {
      setError("Give a reason for cancelling the renewal.");
      return;
    }
    setSaving(true);
    setError(null);
    try {
      await memberCancelRenewal(memberId, cancelReason.trim());
      onDone();
      onClose();
    } catch (e: any) {
      setError(e?.message || "Could not cancel the renewal");
    } finally {
      setSaving(false);
    }
  };

  const note: React.CSSProperties = { fontSize: 12, color: "var(--c-94a3b8)", lineHeight: 1.6 };
  const field: React.CSSProperties = { background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal"
        onClick={(e) => e.stopPropagation()}
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 12,
          padding: 24,
          maxWidth: 480,
          width: "100%",
          boxShadow: "0 16px 40px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
        }}
      >
        <h3 style={{ margin: "0 0 4px", fontSize: 17, fontWeight: 700, color: "var(--c-ffffff)" }}>Renew early</h3>
        {member && (
          <div style={{ ...note, marginBottom: 14 }}>
            {member.full_name} · current period ends {fmt(member.subscription_end_date)}
          </div>
        )}

        {loading ? (
          <div style={note}>Loading…</div>
        ) : queued ? (
          <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            <div
              style={{
                padding: "12px 14px",
                background: "var(--c-18181c)",
                border: "1px solid var(--c-27272e)",
                borderRadius: 8,
              }}
            >
              <div style={{ fontSize: 14, fontWeight: 600, color: "var(--c-ffffff)" }}>
                {queued.service_name} · {queued.period_days} days
              </div>
              <div style={{ fontSize: 12.5, color: "var(--c-cbd5e1)", marginTop: 4 }}>
                Starts {fmt(queued.expected_start)} → {fmt(queued.expected_end)}
              </div>
              <div style={{ ...note, marginTop: 2 }}>
                Paid {queued.amount_paid != null ? `${queued.amount_paid.toLocaleString()} ETB` : "—"} on{" "}
                {fmt(queued.created_at)}
                {queued.queued_by ? ` · taken by ${queued.queued_by}` : ""}
              </div>
            </div>
            <div style={note}>
              This member has already renewed. The new period starts when the current one ends, or
              sooner if their visits run out.
            </div>
            {canManageStaff && (
              <>
                <label className="label" style={{ marginTop: 6 }}>
                  Cancel and refund — reason *
                </label>
                <input
                  className="input"
                  value={cancelReason}
                  onChange={(e) => setCancelReason(e.target.value)}
                  placeholder="e.g. Member moving away"
                  style={field}
                />
              </>
            )}
          </div>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            {groupName && (
              <div
                style={{
                  fontSize: 12,
                  color: "var(--c-fbbf24)",
                  padding: "8px 10px",
                  border: "1px solid color-mix(in srgb, var(--c-fbbf24) 30%, transparent)",
                  borderRadius: 6,
                }}
              >
                This member is in the group '{groupName}'. Renewing here continues them on their own
                from the next period. To renew together, use Groups.
              </div>
            )}
            <label className="label">Plan for the next period</label>
            <select
              className="select"
              value={serviceId ?? ""}
              onChange={(e) => {
                setDiscount(null);
                setServiceId(Number(e.target.value));
              }}
              style={field}
            >
              {services.map((s) => (
                <option key={s.id} value={s.id} disabled={sponsoredBlocked("service", s.id)}>
                  {s.name} · {s.period} days · {Number(s.price).toLocaleString()} ETB{isSponsored("service", s.id) ? " · ★ Sponsored" : ""}
                </option>
              ))}
            </select>

            {service && price > 0 && (
              <DiscountSelector
                key={service.id}
                targetType="membership"
                targetId={service.id}
                originalAmount={price}
                appliedDiscount={discount}
                onApplyDiscount={setDiscount}
              />
            )}

            {startsAt && endsAt && (
              <div
                style={{
                  padding: "10px 12px",
                  background: "var(--c-18181c)",
                  border: "1px solid var(--c-27272e)",
                  borderRadius: 8,
                  fontSize: 12.5,
                  color: "var(--c-cbd5e1)",
                  lineHeight: 1.6,
                }}
              >
                Starts {fmt(startsAt)} → {fmt(endsAt)}
                <div style={note}>
                  The current period is untouched. The new one begins when it ends
                  {service?.max_usage_count ? ", or as soon as the current visits run out" : ""}.
                </div>
              </div>
            )}

            <label className="label">Payment method</label>
            <select
              className="select"
              value={paymentMethodId}
              onChange={(e) => setPaymentMethodId(e.target.value === "" ? "" : Number(e.target.value))}
              style={field}
            >
              <option value="">Select payment method</option>
              {paymentMethods.map((pm) => (
                <option key={pm.id} value={pm.id}>
                  {pm.name}
                </option>
              ))}
            </select>

            {fieldsConfig.trainer && (
              <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <input
                  id="renew-ahead-trainer"
                  type="checkbox"
                  checked={includesTrainer}
                  onChange={(e) => setIncludesTrainer(e.target.checked)}
                  style={{ cursor: "pointer" }}
                />
                <label htmlFor="renew-ahead-trainer" className="label" style={{ margin: 0, cursor: "pointer" }}>
                  Includes personal trainer for this period
                </label>
              </div>
            )}
            {fieldsConfig.trainer && includesTrainer && (
              <div>
                <label className="label">Trainer add-on (ETB)</label>
                <input
                  className="input"
                  type="number"
                  min={0}
                  step={0.01}
                  value={trainerAmount}
                  onChange={(e) => setTrainerAmount(e.target.value)}
                  style={field}
                />
              </div>
            )}

            {smsOptions.thankYou && (
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <input
                id="renew-ahead-sms"
                type="checkbox"
                checked={sendSms}
                onChange={(e) => setSendSms(e.target.checked)}
                style={{ cursor: "pointer" }}
              />
              <label htmlFor="renew-ahead-sms" className="label" style={{ margin: 0, cursor: "pointer" }}>
                Send thank-you SMS confirmation
              </label>
            </div>
            )}

            <div style={{ fontSize: 13, fontWeight: 700, color: "var(--c-ffffff)", marginTop: 4 }}>
              To pay now: {charge.toLocaleString()} ETB
            </div>
          </div>
        )}

        {error && <div style={{ color: "var(--c-f87171)", fontSize: 13, marginTop: 10 }}>{error}</div>}

        <div style={{ display: "flex", justifyContent: "flex-end", gap: 10, marginTop: 20 }}>
          <button className="button ghost" onClick={onClose} style={{ fontSize: 13, padding: "8px 16px" }}>
            Close
          </button>
          {!loading && !queued && (
            <button className="button" disabled={saving} onClick={confirm} style={{ fontSize: 13, padding: "8px 16px" }}>
              {saving ? "Saving…" : "Take payment and renew"}
            </button>
          )}
          {!loading && queued && canManageStaff && (
            <button
              className="button"
              disabled={saving}
              onClick={cancelQueued}
              style={{ fontSize: 13, padding: "8px 16px" }}
            >
              {saving ? "Cancelling…" : "Cancel and refund"}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

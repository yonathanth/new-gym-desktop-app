import { useEffect, useMemo, useState } from "react";
import {
  freezeHistory,
  memberAddonPeriods,
  memberCorrections,
  memberPlanChanges,
  memberPlanHistory,
  memberQueuedPlan,
  memberSubscriptionList,
  type AddonPeriodDto,
  type PlanChangeDto,
  type FreezeHistoryDto,
  type MemberAdditionalSubscriptionDto,
  type PlanHistoryDto,
  type QueuedPlanDto,
  type SubscriptionCorrectionDto,
} from "../api/tauri";
import { formatDate } from "../utils/date";
import { useCalendar } from "../CalendarContext";

interface Props {
  memberId: number;
  /** Bumped by the parent's refresh button. */
  reloadKey: number;
}

type Phase = "current" | "ended" | "upcoming";

function phaseOf(start: string, end: string, now: number): Phase {
  if (new Date(start).getTime() > now) return "upcoming";
  if (new Date(end).getTime() < now) return "ended";
  return "current";
}

function days(start: string, end: string): number {
  return Math.max(0, Math.round((new Date(end).getTime() - new Date(start).getTime()) / 86_400_000));
}

const PHASE_STYLE: Record<Phase, { label: string; color: string }> = {
  current: { label: "Current", color: "var(--c-4ade80)" },
  upcoming: { label: "Upcoming", color: "var(--c-60a5fa)" },
  ended: { label: "Ended", color: "var(--c-94a3b8)" },
};

function PhaseChip({ phase }: { phase: Phase }) {
  const { label, color } = PHASE_STYLE[phase];
  return (
    <span
      style={{
        fontSize: 11,
        fontWeight: 600,
        color,
        padding: "2px 8px",
        borderRadius: 6,
        background: `color-mix(in srgb, ${color} 10%, transparent)`,
        border: `1px solid color-mix(in srgb, ${color} 28%, transparent)`,
        whiteSpace: "nowrap",
      }}
    >
      {label}
    </span>
  );
}

function Section({ title, count, children }: { title: string; count: number; children: React.ReactNode }) {
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
      <div style={{ display: "flex", alignItems: "baseline", gap: 8 }}>
        <h4 style={{ margin: 0, fontSize: 13.5, fontWeight: 700, color: "var(--c-ffffff)" }}>{title}</h4>
        <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>{count}</span>
      </div>
      {children}
    </div>
  );
}

function Empty({ text }: { text: string }) {
  return (
    <div
      style={{
        padding: "14px 16px",
        border: "1px dashed var(--c-27272e)",
        borderRadius: 8,
        fontSize: 12.5,
        color: "var(--c-94a3b8)",
      }}
    >
      {text}
    </div>
  );
}

const rowStyle: React.CSSProperties = {
  display: "grid",
  gridTemplateColumns: "minmax(0, 1fr) auto",
  gap: 12,
  alignItems: "center",
  padding: "12px 16px",
  background: "var(--c-18181c)",
  border: "1px solid var(--c-27272e)",
  borderRadius: 8,
};

/**
 * Which plans and add-ons a member has had, from when to when, and their freezes.
 *
 * Plan periods come from their own history table, so they survive an admin clearing
 * the finance records; the amount paid shows only while the payment is still there.
 */
export default function MemberPackageHistory({ memberId, reloadKey }: Props) {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);
  const [plans, setPlans] = useState<PlanHistoryDto[]>([]);
  const [addons, setAddons] = useState<MemberAdditionalSubscriptionDto[]>([]);
  const [addonPeriods, setAddonPeriods] = useState<AddonPeriodDto[]>([]);
  const [queued, setQueued] = useState<QueuedPlanDto | null>(null);
  const [corrections, setCorrections] = useState<SubscriptionCorrectionDto[]>([]);
  const [planChanges, setPlanChanges] = useState<PlanChangeDto[]>([]);
  const [freezes, setFreezes] = useState<FreezeHistoryDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    Promise.all([
      memberPlanHistory(memberId),
      memberSubscriptionList(memberId).catch(() => [] as MemberAdditionalSubscriptionDto[]),
      freezeHistory(memberId).catch(() => [] as FreezeHistoryDto[]),
      memberAddonPeriods(memberId).catch(() => [] as AddonPeriodDto[]),
      memberQueuedPlan(memberId).catch(() => null),
      memberCorrections(memberId).catch(() => [] as SubscriptionCorrectionDto[]),
      memberPlanChanges(memberId).catch(() => [] as PlanChangeDto[]),
    ])
      .then(([p, a, f, ap, q, c, pc]) => {
        if (cancelled) return;
        setPlans(p);
        setAddons(a);
        setAddonPeriods(ap);
        setFreezes(f);
        setQueued(q);
        setCorrections(c);
        setPlanChanges(pc);
      })
      .catch((e: unknown) => !cancelled && setError(e instanceof Error ? e.message : String(e)))
      .finally(() => !cancelled && setLoading(false));
    return () => {
      cancelled = true;
    };
  }, [memberId, reloadKey]);

  if (loading && plans.length === 0) {
    return (
      <div style={{ textAlign: "center", padding: "48px 0", color: "var(--c-94a3b8)", fontSize: 13.5 }}>
        Loading package history...
      </div>
    );
  }
  if (error) {
    return (
      <div
        style={{
          background: "rgba(239, 68, 68, 0.12)",
          border: "1px solid rgba(239, 68, 68, 0.35)",
          color: "var(--c-fca5a5)",
          borderRadius: 8,
          padding: 16,
          fontSize: 13,
        }}
      >
        {error}
      </div>
    );
  }

  const now = Date.now();
  const fmt = (d: string) => formatDate(d, calendar);
  // Newest first, so the one before each period in time is the next in the list.
  const subById = new Map(addons.map((a) => [a.id, a]));
  // The newest period of each subscription carries its live state (frozen, cancelled).
  const latestPeriodOf = new Map<number, number>();
  for (const p of addonPeriods) {
    if ((latestPeriodOf.get(p.subscription_id) ?? -1) < p.id) latestPeriodOf.set(p.subscription_id, p.id);
  }
  const labelFor = (i: number): string => {
    const older = plans[i + 1];
    if (!older) return "Joined";
    return older.service_id === plans[i].service_id ? "Renewed" : `Changed from ${older.service_name}`;
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 22 }}>
      <Section title="Membership plans" count={plans.length + (queued ? 1 : 0)}>
        {queued && (
          <div style={rowStyle}>
            <div style={{ minWidth: 0 }}>
              <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                <span style={{ fontSize: 14, fontWeight: 600, color: "var(--c-ffffff)" }}>{queued.service_name}</span>
                <PhaseChip phase="upcoming" />
              </div>
              <div style={{ fontSize: 12.5, color: "var(--c-cbd5e1)", marginTop: 4 }}>
                {fmt(queued.expected_start)} → {fmt(queued.expected_end)}
                <span style={{ color: "var(--c-94a3b8)" }}> · {queued.period_days} days</span>
              </div>
              <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 2 }}>
                Renewed early on {fmt(queued.created_at)}
                {queued.queued_by ? " by " + queued.queued_by : ""}; starts when the current period ends
              </div>
            </div>
            <div style={{ textAlign: "right", fontSize: 12.5 }}>
              {queued.amount_paid != null ? (
                <>
                  <div style={{ fontWeight: 700, color: "var(--c-ffffff)" }}>
                    {queued.amount_paid.toLocaleString(undefined, { minimumFractionDigits: 2 })} ETB
                  </div>
                  <div style={{ color: "var(--c-94a3b8)", fontSize: 11.5 }}>#TX-{queued.transaction_id}</div>
                </>
              ) : (
                <span style={{ color: "var(--c-94a3b8)" }}>—</span>
              )}
            </div>
          </div>
        )}
        {plans.length === 0 && !queued ? (
          <Empty text="No membership periods recorded yet." />
        ) : (
          plans.map((p, i) => (
            <div key={p.id} style={rowStyle}>
              <div style={{ minWidth: 0 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                  <span style={{ fontSize: 14, fontWeight: 600, color: "var(--c-ffffff)" }}>{p.service_name}</span>
                  <PhaseChip phase={phaseOf(p.start_date, p.end_date, now)} />
                </div>
                <div style={{ fontSize: 12.5, color: "var(--c-cbd5e1)", marginTop: 4 }}>
                  {fmt(p.start_date)} → {fmt(p.end_date)}
                  <span style={{ color: "var(--c-94a3b8)" }}> · {days(p.start_date, p.end_date)} days</span>
                </div>
                <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 2 }}>{labelFor(i)}</div>
              </div>
              <div style={{ textAlign: "right", fontSize: 12.5 }}>
                {p.amount_paid != null ? (
                  <>
                    <div style={{ fontWeight: 700, color: "var(--c-ffffff)" }}>
                      {p.amount_paid.toLocaleString(undefined, { minimumFractionDigits: 2 })} ETB
                    </div>
                    <div style={{ color: "var(--c-94a3b8)", fontSize: 11.5 }}>#TX-{p.transaction_id}</div>
                  </>
                ) : (
                  <span style={{ color: "var(--c-94a3b8)" }}>—</span>
                )}
              </div>
            </div>
          ))
        )}
      </Section>

      <Section title="Add-ons" count={addonPeriods.length}>
        {addonPeriods.length === 0 ? (
          <Empty text="No add-on subscriptions." />
        ) : (
          addonPeriods.map((p) => {
            const sub = subById.get(p.subscription_id);
            const isLatest = latestPeriodOf.get(p.subscription_id) === p.id;
            const frozen = isLatest && !!sub?.frozen;
            const canceled = isLatest && sub?.status === "canceled";
            return (
              <div key={p.id} style={rowStyle}>
                <div style={{ minWidth: 0 }}>
                  <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                    <span style={{ fontSize: 14, fontWeight: 600, color: "var(--c-ffffff)" }}>
                      {p.service_name}
                      {p.variant_name ? " · " + p.variant_name : ""}
                    </span>
                    {frozen ? (
                      <span style={{ fontSize: 11, fontWeight: 600, color: "var(--c-60a5fa)" }}>Frozen</span>
                    ) : (
                      <PhaseChip phase={canceled ? "ended" : phaseOf(p.start_date, p.end_date, now)} />
                    )}
                  </div>
                  <div style={{ fontSize: 12.5, color: "var(--c-cbd5e1)", marginTop: 4 }}>
                    {fmt(p.start_date)} → {fmt(p.end_date)}
                    <span style={{ color: "var(--c-94a3b8)" }}> · {days(p.start_date, p.end_date)} days</span>
                  </div>
                  {isLatest && sub?.trainer_name && (
                    <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 2 }}>Trainer: {sub.trainer_name}</div>
                  )}
                </div>
                <div style={{ textAlign: "right", fontSize: 12.5 }}>
                  <div style={{ fontWeight: 700, color: "var(--c-ffffff)" }}>
                    {p.price_paid > 0
                      ? p.price_paid.toLocaleString(undefined, { minimumFractionDigits: 2 }) + " ETB"
                      : "Free"}
                  </div>
                  {p.transaction_id != null && (
                    <div style={{ color: "var(--c-94a3b8)", fontSize: 11.5 }}>#TX-{p.transaction_id}</div>
                  )}
                </div>
              </div>
            );
          })
        )}
      </Section>

      {planChanges.length > 0 && (
        <Section title="Plan changes" count={planChanges.length}>
          {planChanges.map((c) => {
            const money = (n: number) => n.toLocaleString(undefined, { minimumFractionDigits: 2 }) + " ETB";
            const settled =
              c.settlement === "upgrade"
                ? "Paid " + money(c.amount_paid)
                : c.settlement === "refund"
                  ? "Refunded " + money(c.amount_refunded)
                  : c.settlement === "days"
                    ? c.extra_days + " extra days"
                    : "Nothing to pay";
            return (
              <div key={c.id} style={rowStyle}>
                <div style={{ minWidth: 0 }}>
                  <div style={{ fontSize: 13.5, fontWeight: 600, color: "var(--c-ffffff)" }}>
                    {c.from_service_name} → {c.to_service_name}
                  </div>
                  <div style={{ fontSize: 12.5, color: "var(--c-cbd5e1)", marginTop: 4 }}>
                    {c.start_mode === "original"
                      ? "From the original start, crediting all " + money(c.credit) + " paid"
                      : "Credit " + money(c.credit) + " (" + Math.round(c.unused_fraction * 100) + "% unused of " + money(c.paid_basis) + ")"}
                    · new plan {money(c.new_charge)}
                  </div>
                  <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 2 }}>
                    {fmt(c.created_at)}
                    {c.changed_by ? " · " + c.changed_by : ""}
                  </div>
                </div>
                <div style={{ textAlign: "right", fontSize: 12.5, fontWeight: 700, color: "var(--c-ffffff)" }}>{settled}</div>
              </div>
            );
          })}
        </Section>
      )}

      <Section title="Corrections" count={corrections.length}>
        {corrections.length === 0 ? (
          <Empty text="No plan or add-on dates changed by hand." />
        ) : (
          corrections.map((c) => (
            <div key={c.id} style={{ ...rowStyle, gridTemplateColumns: "minmax(0, 1fr)" }}>
              <div style={{ minWidth: 0 }}>
                <div style={{ fontSize: 13.5, fontWeight: 600, color: "var(--c-ffffff)" }}>
                  {c.kind === "addon" ? "Add-on" : "Membership"} · {c.summary}
                </div>
                <div style={{ fontSize: 12.5, color: "var(--c-cbd5e1)", marginTop: 4 }}>Reason: {c.reason}</div>
                <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 2 }}>
                  {fmt(c.created_at)}
                  {c.corrected_by ? " · " + c.corrected_by : ""}
                </div>
              </div>
            </div>
          ))
        )}
      </Section>

      <Section title="Freezes" count={freezes.length}>
        {freezes.length === 0 ? (
          <Empty text="Never frozen." />
        ) : (
          freezes.map((f) => (
            <div key={f.id} style={rowStyle}>
              <div style={{ minWidth: 0 }}>
                <div style={{ fontSize: 14, fontWeight: 600, color: "var(--c-ffffff)" }}>
                  {f.kind === "addon" ? "Add-on" : "Membership"}
                  {f.plan_name ? ` · ${f.plan_name}` : ""}
                </div>
                <div style={{ fontSize: 12.5, color: "var(--c-cbd5e1)", marginTop: 4 }}>
                  {fmt(f.start_date)} → {f.ongoing ? "now" : f.ended_at ? fmt(f.ended_at) : "—"}
                  <span style={{ color: "var(--c-94a3b8)" }}> · {f.days_used} days</span>
                </div>
                {f.reason && (
                  <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 2 }}>{f.reason}</div>
                )}
              </div>
              {f.ongoing && <PhaseChip phase="current" />}
            </div>
          ))
        )}
      </Section>
    </div>
  );
}

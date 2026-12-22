import { useEffect, useMemo, useState } from "react";
import { useSponsored } from "../hooks/useSponsored";
import {
  isGroupPlan,
  groupSizeFits,
  groupSizeLabel,
  memberGroupActivate,
  memberGroupAssignExisting,
  memberGroupCreate,
  memberGroupIndex,
  memberGroupRenew,
  memberList,
  paymentMethodList,
  serviceList,
  settingsGet,
  type CalculateDiscountResult,
  type GroupIndexEntry,
  type MemberGroupDto,
  type MemberSummaryDto,
  type PaymentMethodDto,
  type ServiceDto,
} from "../api/tauri";
import { ModalShell, ErrorBanner, UI } from "./ui/PageKit";
import DiscountSelector from "./DiscountSelector";
import ManageMemberButton from "./ManageMemberButton";
import { useCalendar } from "../CalendarContext";
import { formatDate, formatDateForInput, parseInputToISO } from "../utils/date";
import { getMemberFieldsConfig } from "../utils/memberFieldsConfig";

/**
 * - create: a new group, from new people and/or pending or inactive members, started
 *   now or registered pending;
 * - activate: starts `group`, registered pending, everyone on the same date;
 * - renew: the next period of `group`, everyone starting on the same date;
 * - assign: groups people already registered and books nothing (when switched on).
 */
export type GroupStartMode = "create" | "activate" | "renew" | "assign";

interface Props {
  mode: GroupStartMode;
  group?: MemberGroupDto | null;
  onClose: () => void;
  onDone: (g: MemberGroupDto) => void;
}

/** Someone taking a place in the group: already on file, or registered now. */
type Slot =
  | { kind: "existing"; id: number; name: string; phone: string; status: string; ends?: string }
  | { kind: "new"; key: number; name: string; phone: string };

const INPUT: React.CSSProperties = { background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" };
const CHECK_ROW: React.CSSProperties = {
  display: "flex",
  alignItems: "center",
  gap: 8,
  fontSize: 13,
  color: "var(--c-e2e8f0)",
  cursor: "pointer",
};

/** The member form's rule: 10 digits starting 09 or 07. */
const PHONE_RE = /^(09|07)\d{8}$/;

/** Why a phone being typed is already wrong, or null while it could still be right. */
function phoneProblem(phone: string): string | null {
  const p = phone.trim();
  if (!p) return null;
  if (!/^\d+$/.test(p)) return "Digits only";
  if (p.length >= 2 && !/^(09|07)/.test(p)) return "Must start with 09 or 07";
  if (p.length > 10) return "Must be 10 digits";
  if (p.length === 10 && !PHONE_RE.test(p)) return "Must start with 09 or 07 and be 10 digits";
  return null;
}

function blankSlot(key: number): Slot {
  return { kind: "new", key, name: "", phone: "" };
}

function isBlank(s: Slot): boolean {
  return s.kind === "new" && !s.name.trim() && !s.phone.trim();
}

function money(n: number) {
  return `${n.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} ETB`;
}

export default function GroupStartModal({ mode, group, onClose, onDone }: Props) {
  const { mode: calMode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: calMode as "gc" | "et" }), [calMode]);
  const fieldsConfig = useMemo(() => getMemberFieldsConfig(), []);
  // Who may be picked: starting a period needs people with no running subscription;
  // grouping people already registered may include those still active.
  const eligible =
    mode === "assign"
      ? ["pending", "inactive", "active"]
      : mode === "activate"
        ? ["pending"]
        : mode === "renew"
          ? ["pending", "inactive", "active", "frozen"]
          : ["pending", "inactive"];
  // As on the member form: unticked registers everyone pending.
  // Sponsored offerings are marked; only those allowed can pick one (the backend checks too).
  const { isSponsored, blocked: sponsoredBlocked } = useSponsored();
  const [activateNow, setActivateNow] = useState(false);
  const [paymentReceived, setPaymentReceived] = useState(true);
  // A pending group that paid when it registered is not charged again unless asked.
  const paidPending = mode === "activate" ? group?.paid_pending_at ?? null : null;
  const [chargeAgain, setChargeAgain] = useState(false);
  const takesPayment =
    mode === "renew" ||
    (mode === "create" && (activateNow || paymentReceived)) ||
    (mode === "activate" && (!paidPending || chargeAgain));

  const [plans, setPlans] = useState<ServiceDto[]>([]);
  const [planId, setPlanId] = useState<number | "">("");
  const [name, setName] = useState("");
  const [notes, setNotes] = useState("");
  const [date, setDate] = useState(() => formatDateForInput(new Date(), calendar));
  const [slots, setSlots] = useState<Slot[]>([]);
  const [search, setSearch] = useState("");
  const [results, setResults] = useState<MemberSummaryDto[]>([]);
  const [groupIndex, setGroupIndex] = useState<Map<number, GroupIndexEntry>>(new Map());
  const [paymentMethods, setPaymentMethods] = useState<PaymentMethodDto[]>([]);
  const [paymentMethodId, setPaymentMethodId] = useState<number | "">("");
  const [discount, setDiscount] = useState<CalculateDiscountResult | null>(null);
  const [regFee, setRegFee] = useState("0");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [nextKey, setNextKey] = useState(1);
  // After registering a group, its new members exist and can be given the details a
  // normal registration takes, before the dialog closes.
  const [registered, setRegistered] = useState<MemberGroupDto | null>(null);
  const [newIds, setNewIds] = useState<number[]>([]);

  useEffect(() => {
    (async () => {
      const [svcs, pms, idx, settings] = await Promise.all([
        serviceList().catch(() => [] as ServiceDto[]),
        paymentMethodList().catch(() => [] as PaymentMethodDto[]),
        memberGroupIndex().catch(() => [] as GroupIndexEntry[]),
        settingsGet().catch(() => null),
      ]);
      const groupPlans = svcs.filter((s) => s.status === "active" && isGroupPlan(s));
      setPlans(groupPlans);
      const preferred = groupPlans.find((s) => s.id === group?.service_id) ?? groupPlans[0];
      setPlanId(preferred?.id ?? "");
      const active = pms.filter((p) => p.is_active);
      setPaymentMethods(active);
      if (active.length > 0) setPaymentMethodId(active[0].id);
      setGroupIndex(new Map(idx.map((e) => [e.member_id, e])));
      if (settings && fieldsConfig.registrationFee) {
        setRegFee(String(settings.registration_fee_default_amount ?? 0));
      }
    })();
    if ((mode === "renew" || mode === "activate") && group) {
      setSlots(
        group.members.map((m) => ({
          kind: "existing" as const,
          id: m.member_id,
          name: m.full_name,
          phone: m.phone_number,
          status: m.status,
          ends: m.subscription_end_date,
        }))
      );
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Search members to add.
  useEffect(() => {
    const term = search.trim();
    if (!term) {
      setResults([]);
      return;
    }
    let alive = true;
    const t = setTimeout(() => {
      memberList({ search: term, limit: 12, offset: 0 })
        .then((res) => alive && setResults(res.data))
        .catch(() => alive && setResults([]));
    }, 200);
    return () => {
      alive = false;
      clearTimeout(t);
    };
  }, [search]);

  const plan = plans.find((p) => p.id === planId) ?? null;
  // `size` is the exact count, or the minimum on an "N or more" plan.
  const size = plan?.group_size ?? 0;
  const openEnded = !!plan?.group_open_ended;
  const maxPeople = openEnded ? 50 : size;
  const sizeFits = plan ? groupSizeFits(plan, slots.length) : false;
  // Who is charged for: everyone added on an "N or more" plan, else the plan's size.
  const headCount = openEnded ? slots.length : size;
  const perPerson = plan?.group_pricing === "per_person" || openEnded;
  const gross = plan ? (perPerson ? Number(plan.price) * headCount : Number(plan.price)) : 0;
  const discountOff = discount?.is_valid ? Math.min(discount.discount_amount, gross) : 0;
  const charge = Math.max(0, gross - discountOff);
  const newCount = slots.filter((s) => s.kind === "new").length;
  const fee = Number(regFee);
  const feeTotal =
    mode === "create" && takesPayment && fieldsConfig.registrationFee && Number.isFinite(fee) && fee > 0
      ? fee * newCount
      : 0;

  // A discount priced against another plan's charge, or another head count, no longer applies.
  useEffect(() => {
    setDiscount(null);
  }, [planId, headCount]);

  // Registering starts with a new-person row for every place in the group; picking an
  // existing member fills one of them instead. Rows already typed in are kept.
  useEffect(() => {
    if (mode !== "create" || size <= 0) return;
    setSlots((prev) => {
      let next = [...prev];
      let key = nextKey;
      while (next.length < size) next.push(blankSlot(key++));
      for (let i = next.length - 1; i >= 0 && next.length > size; i--) {
        if (isBlank(next[i])) next.splice(i, 1);
      }
      if (key !== nextKey) setNextKey(key);
      return next;
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode, size]);

  const taken = new Set(slots.filter((s) => s.kind === "existing").map((s) => (s as { id: number }).id));

  /** Why a search result cannot be added, or null if it can. */
  const blocker = (m: MemberSummaryDto): string | null => {
    if (taken.has(m.id)) return "Added";
    if (!eligible.includes(m.status)) return m.status;
    const g = groupIndex.get(m.id);
    if (g && g.group_id !== group?.id) return `In '${g.group_name}'`;
    return null;
  };

  function addExisting(m: MemberSummaryDto) {
    if (blocker(m)) return;
    const slot: Slot = { kind: "existing", id: m.id, name: m.full_name, phone: m.phone_number, status: m.status };
    setSlots((s) => {
      // Take the place of an empty new-person row if there is one.
      const blank = s.findIndex(isBlank);
      if (blank >= 0) return s.map((x, i) => (i === blank ? slot : x));
      return [...s, slot];
    });
    setSearch("");
  }

  function addNew() {
    setSlots((s) => [...s, { kind: "new", key: nextKey, name: "", phone: "" }]);
    setNextKey((k) => k + 1);
  }

  function removeSlot(i: number) {
    setSlots((s) => s.filter((_, j) => j !== i));
  }

  function updateNew(i: number, patch: Partial<{ name: string; phone: string }>) {
    setSlots((s) => s.map((slot, j) => (j === i && slot.kind === "new" ? { ...slot, ...patch } : slot)));
  }

  async function submit() {
    setError(null);
    if (!plan) return setError("Choose a group plan");
    if ((mode === "create" || mode === "assign") && !name.trim()) return setError("Give the group a name");
    if (!sizeFits)
      return setError(
        openEnded
          ? `'${plan.name}' is for ${size} or more people (up to 50); ${slots.length} added`
          : `'${plan.name}' is for exactly ${size} people; ${slots.length} added`
      );
    let n = 0;
    for (const s of slots) {
      if (s.kind !== "new") continue;
      n += 1;
      if (!s.name.trim()) return setError(`New person ${n}: full name is required`);
      if (!PHONE_RE.test(s.phone.trim())) {
        return setError(`New person ${n}: phone must start with 09 or 07 and be 10 digits`);
      }
    }
    const iso = parseInputToISO(date, calendar);
    if (!iso) {
      return setError(calMode === "gc" ? "Invalid date. Use yyyy-MM-dd." : "Invalid EC date. Use yyyy-MM-dd in Ethiopian calendar.");
    }
    const start = `${iso}T00:00:00Z`;
    const memberIds = slots.filter((s) => s.kind === "existing").map((s) => (s as { id: number }).id);
    const payment = takesPayment
      ? {
          payment_method_id: typeof paymentMethodId === "number" ? paymentMethodId : null,
          discount_code: discount?.is_valid ? discount.discount_code : null,
          discount_amount: discount?.is_valid ? discountOff : null,
        }
      : {};

    setSaving(true);
    try {
      let result: MemberGroupDto;
      if (mode === "create") {
        result = await memberGroupCreate({
          name: name.trim(),
          notes: notes.trim() || null,
          service_id: plan.id,
          member_ids: memberIds,
          new_members: slots
            .filter((s) => s.kind === "new")
            .map((s) => ({ full_name: s.name.trim(), phone_number: s.phone.trim() })),
          subscription_start_date: start,
          registration_fee_amount: feeTotal > 0 ? fee : null,
          activate_now: activateNow,
          record_payment: activateNow ? null : paymentReceived,
          ...payment,
        });
      } else if (mode === "activate" && group) {
        result = await memberGroupActivate(group.id, {
          service_id: plan.id,
          member_ids: memberIds,
          subscription_start_date: start,
          record_payment: paidPending ? chargeAgain : null,
          ...payment,
        });
      } else if (mode === "renew" && group) {
        result = await memberGroupRenew(group.id, {
          service_id: plan.id,
          member_ids: memberIds,
          subscription_start_date: start,
          ...payment,
        });
      } else {
        result = await memberGroupAssignExisting({
          name: name.trim(),
          notes: notes.trim() || null,
          service_id: plan.id,
          member_ids: memberIds,
          subscription_start_date: start,
        });
      }
      // Only people registered just now need their details taken.
      if (mode === "create" && result.members.some((m) => !memberIds.includes(m.member_id))) {
        setNewIds(result.members.filter((m) => !memberIds.includes(m.member_id)).map((m) => m.member_id));
        setRegistered(result);
      } else {
        onDone(result);
      }
    } catch (e: any) {
      setError(e?.message || String(e) || "Could not save the group");
    } finally {
      setSaving(false);
    }
  }

  const title =
    mode === "create"
      ? "Register a group"
      : mode === "activate"
        ? `Activate ${group?.name ?? "group"}`
        : mode === "renew"
          ? `Renew ${group?.name ?? "group"}`
          : "Group existing members";
  const sub =
    mode === "create"
      ? "Everyone starts on the same day, on one payment."
      : mode === "activate"
        ? "Everyone starts on the same day. Anyone left out leaves the group."
        : mode === "renew"
          ? "Pending and expired members start on the date below. Active and frozen members start when their current period ends. Anyone left out leaves the group."
          : "For people who registered before group plans. Their dates move to the start date below and no payment is recorded.";

  const dropped =
    (mode === "renew" || mode === "activate") && group ? group.members.filter((m) => !taken.has(m.member_id)) : [];

  if (registered) {
    return (
      <ModalShell
        title={`Registered ${registered.name}`}
        sub="Add anything else you normally take for each person: bio data, fingerprint, door access, add-ons."
        onClose={() => onDone(registered)}
        width={560}
        footer={
          <button className="button" onClick={() => onDone(registered)} style={{ fontSize: 13, padding: "8px 18px", fontWeight: 600 }}>
            Done
          </button>
        }
      >
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          {registered.members.filter((m) => newIds.includes(m.member_id)).map((m) => (
            <div
              key={m.member_id}
              style={{
                display: "flex",
                alignItems: "center",
                gap: 10,
                padding: "8px 10px",
                border: `1px solid ${UI.border}`,
                borderRadius: 8,
              }}
            >
              <span style={{ fontSize: 13, fontWeight: 600, color: UI.text, flex: 1, minWidth: 0 }}>
                {m.full_name} <span style={{ color: UI.faint, fontWeight: 400 }}>#{m.member_id}</span>
              </span>
              <span style={{ fontSize: 12, color: UI.muted, fontFamily: "monospace" }}>{m.phone_number}</span>
              <span style={{ fontSize: 11.5, color: UI.muted, textTransform: "capitalize" }}>{m.status}</span>
              <ManageMemberButton
                memberId={m.member_id}
                onSaved={(saved) =>
                  setRegistered((g) =>
                    g
                      ? {
                          ...g,
                          members: g.members.map((x) =>
                            x.member_id === saved.id
                              ? { ...x, full_name: saved.full_name, phone_number: saved.phone_number }
                              : x
                          ),
                        }
                      : g
                  )
                }
                style={{ fontSize: 12, padding: "4px 12px" }}
              />
            </div>
          ))}
        </div>
      </ModalShell>
    );
  }

  return (
    <ModalShell
      title={title}
      sub={sub}
      onClose={onClose}
      width={620}
      footer={
        <>
          <button className="button ghost" onClick={onClose} disabled={saving} style={{ fontSize: 13, padding: "8px 16px" }}>
            Cancel
          </button>
          <button className="button" onClick={submit} disabled={saving || !plan} style={{ fontSize: 13, padding: "8px 18px", fontWeight: 600 }}>
            {saving
              ? "Saving..."
              : mode === "create"
                ? activateNow
                  ? "Register and activate"
                  : "Register as pending"
                : mode === "activate"
                  ? "Activate group"
                  : mode === "renew"
                    ? "Renew group"
                    : "Group members"}
          </button>
        </>
      }
    >
      {error && <ErrorBanner>{error}</ErrorBanner>}

      {plans.length === 0 ? (
        <div style={{ fontSize: 13, color: UI.muted }}>
          No group plans yet. Create one on the Services page and tick "Group plan".
        </div>
      ) : (
        <>
          {(mode === "create" || mode === "assign") && (
            <div>
              <label className="label">Group name</label>
              <input
                className="input"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="e.g. Abebe family"
                style={INPUT}
              />
            </div>
          )}

          <div style={{ display: "grid", gridTemplateColumns: "2fr 1fr", gap: 12 }}>
            <div>
              <label className="label">Group plan</label>
              <select
                className="select"
                value={planId}
                onChange={(e) => setPlanId(e.target.value === "" ? "" : Number(e.target.value))}
                style={{ width: "100%", ...INPUT }}
              >
                {plans.map((p) => (
                  <option key={p.id} value={p.id} disabled={sponsoredBlocked("service", p.id)}>
                    {p.name} · {groupSizeLabel(p)} · {money(Number(p.price))}
                    {p.group_pricing === "per_person" || p.group_open_ended ? " each" : " total"}
                    {isSponsored("service", p.id) ? " · ★ Sponsored" : ""}
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="label">Start date</label>
              <input
                className="input"
                value={date}
                onChange={(e) => setDate(e.target.value)}
                placeholder="yyyy-MM-dd"
                style={INPUT}
              />
            </div>
          </div>

          <div>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "baseline" }}>
              <label className="label" style={{ marginBottom: 0 }}>
                People
              </label>
              <span style={{ fontSize: 12, color: sizeFits ? UI.green : UI.muted }}>
                {openEnded ? `${slots.length} (at least ${size})` : `${slots.length} of ${size}`}
              </span>
            </div>
            <div style={{ display: "flex", flexDirection: "column", gap: 6, marginTop: 6 }}>
              {slots.map((s, i) =>
                s.kind === "existing" ? (
                  <div
                    key={`m${s.id}`}
                    style={{
                      display: "flex",
                      alignItems: "center",
                      gap: 10,
                      padding: "7px 10px",
                      border: `1px solid ${UI.border}`,
                      borderRadius: 8,
                    }}
                  >
                    <span style={{ fontSize: 13, fontWeight: 600, color: UI.text, flex: 1, minWidth: 0 }}>
                      {s.name} <span style={{ color: UI.faint, fontWeight: 400 }}>#{s.id}</span>
                    </span>
                    <span style={{ fontSize: 12, color: UI.muted, fontFamily: "monospace" }}>{s.phone}</span>
                    <span
                      style={{
                        fontSize: 11.5,
                        textTransform: "capitalize",
                        color: eligible.includes(s.status) ? UI.muted : UI.amber,
                      }}
                      title={eligible.includes(s.status) ? undefined : `Must be ${eligible.join(" or ")} for this`}
                    >
                      {s.status}
                    </span>
                    {mode === "renew" && (s.status === "active" || s.status === "frozen") && (
                      <span
                        style={{ fontSize: 11, color: UI.green, whiteSpace: "nowrap" }}
                        title="Their current period runs to the end; the group renewal starts after it, as a renewal paid ahead."
                      >
                        {s.status === "frozen"
                          ? "Starts after freeze & period end"
                          : s.ends
                            ? `Starts ${formatDate(s.ends, calendar)}`
                            : "Starts when current ends"}
                      </span>
                    )}
                    <button type="button" className="button ghost" onClick={() => removeSlot(i)} style={{ fontSize: 12, padding: "2px 8px" }}>
                      Remove
                    </button>
                  </div>
                ) : (
                  <div key={`n${s.key}`} style={{ display: "grid", gridTemplateColumns: "1.4fr 1fr auto", gap: 8, alignItems: "center" }}>
                    <input
                      className="input"
                      value={s.name}
                      onChange={(e) => updateNew(i, { name: e.target.value })}
                      placeholder="Full name (new member)"
                      style={INPUT}
                    />
                    <div style={{ position: "relative" }}>
                      <input
                        className="input"
                        value={s.phone}
                        onChange={(e) => updateNew(i, { phone: e.target.value.trim() })}
                        placeholder="09xxxxxxxx"
                        inputMode="numeric"
                        maxLength={10}
                        autoComplete="off"
                        spellCheck={false}
                        style={{ ...INPUT, borderColor: phoneProblem(s.phone) ? UI.red : INPUT.borderColor }}
                      />
                      {phoneProblem(s.phone) && (
                        <div style={{ fontSize: 11, color: UI.red, marginTop: 2 }}>{phoneProblem(s.phone)}</div>
                      )}
                    </div>
                    <button type="button" className="button ghost" onClick={() => removeSlot(i)} style={{ fontSize: 12, padding: "6px 8px" }}>
                      Remove
                    </button>
                  </div>
                )
              )}
            </div>

            {(slots.length < maxPeople || slots.some(isBlank)) && (
              <div style={{ marginTop: 8, display: "flex", flexDirection: "column", gap: 6 }}>
                <div style={{ display: "flex", gap: 8 }}>
                  <input
                    className="input"
                    value={search}
                    onChange={(e) => setSearch(e.target.value)}
                    placeholder={
                      mode === "assign"
                        ? "Find a member by name, phone or ID"
                        : mode === "activate"
                          ? "Find a pending member"
                          : mode === "renew"
                            ? "Find a member to add"
                            : "Find a pending or inactive member"
                    }
                    style={{ flex: 1, ...INPUT }}
                  />
                  {mode === "create" && slots.length < maxPeople && (
                    <button type="button" className="button ghost" onClick={addNew} style={{ fontSize: 12, padding: "6px 12px", whiteSpace: "nowrap" }}>
                      + New person
                    </button>
                  )}
                </div>
                {results.length > 0 && (
                  <div style={{ border: `1px solid ${UI.border}`, borderRadius: 8, overflow: "hidden" }}>
                    {results.map((m) => {
                      const why = blocker(m);
                      return (
                        <button
                          key={m.id}
                          type="button"
                          disabled={!!why}
                          onClick={() => addExisting(m)}
                          style={{
                            display: "flex",
                            width: "100%",
                            gap: 10,
                            alignItems: "center",
                            padding: "7px 10px",
                            background: "none",
                            border: "none",
                            borderBottom: `1px solid ${UI.border}`,
                            color: why ? UI.faint : UI.text,
                            cursor: why ? "not-allowed" : "pointer",
                            textAlign: "left",
                            fontSize: 13,
                          }}
                        >
                          <span style={{ flex: 1 }}>
                            {m.full_name} <span style={{ color: UI.faint }}>#{m.id}</span>
                          </span>
                          <span style={{ fontFamily: "monospace", fontSize: 12, color: UI.muted }}>{m.phone_number}</span>
                          <span style={{ fontSize: 11.5, textTransform: "capitalize", color: why ? UI.amber : UI.muted, minWidth: 70, textAlign: "right" }}>
                            {why ?? m.status}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>
            )}
            {mode === "create" && newCount > 0 && (
              <div style={{ fontSize: 12, color: UI.muted, marginTop: 6 }}>
                After registering, you can add each new person's full details, fingerprint and door access with Manage.
              </div>
            )}
            {dropped.length > 0 && (
              <div style={{ fontSize: 12, color: UI.amber, marginTop: 6 }}>
                Leaving the group: {dropped.map((m) => m.full_name).join(", ")}
              </div>
            )}
          </div>

          {(mode === "create" || mode === "assign") && (
            <div>
              <label className="label">Notes (optional)</label>
              <input className="input" value={notes} onChange={(e) => setNotes(e.target.value)} style={INPUT} />
            </div>
          )}

          {mode === "create" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
              <label style={CHECK_ROW}>
                <input type="checkbox" checked={activateNow} onChange={(e) => setActivateNow(e.target.checked)} />
                <span style={{ fontWeight: 600, color: UI.green }}>Activate now</span>
              </label>
              {!activateNow && (
                <>
                  <div style={{ fontSize: 12, color: UI.muted }}>
                    Everyone is registered pending. Activate the group from the Groups page when they start.
                  </div>
                  <label style={CHECK_ROW}>
                    <input type="checkbox" checked={paymentReceived} onChange={(e) => setPaymentReceived(e.target.checked)} />
                    <span style={{ fontWeight: 600, color: UI.blue }}>Payment received</span>
                  </label>
                  {paymentReceived && (
                    <div style={{ fontSize: 12, color: UI.muted }}>
                      Records the income today even though they stay pending. Activating the group later will not
                      charge it again.
                    </div>
                  )}
                </>
              )}
            </div>
          )}

          {mode === "activate" && paidPending && (
            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
              <div style={{ fontSize: 12.5, color: UI.green }}>
                Already paid on {formatDate(paidPending, calendar)}. Activating will not charge again.
              </div>
              <label style={CHECK_ROW}>
                <input type="checkbox" checked={chargeAgain} onChange={(e) => setChargeAgain(e.target.checked)} />
                <span>Take another payment</span>
              </label>
            </div>
          )}

          {takesPayment && plan && (
            <>
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
                <div>
                  <label className="label">Payment method</label>
                  <select
                    className="select"
                    value={paymentMethodId}
                    onChange={(e) => setPaymentMethodId(e.target.value === "" ? "" : Number(e.target.value))}
                    style={{ width: "100%", ...INPUT }}
                  >
                    <option value="">None</option>
                    {paymentMethods.map((pm) => (
                      <option key={pm.id} value={pm.id}>
                        {pm.name}
                      </option>
                    ))}
                  </select>
                </div>
                {mode === "create" && fieldsConfig.registrationFee && (
                  <div>
                    <label className="label">Registration fee per new person (ETB)</label>
                    <input
                      className="input"
                      type="number"
                      min={0}
                      value={regFee}
                      onChange={(e) => setRegFee(e.target.value)}
                      style={INPUT}
                    />
                  </div>
                )}
              </div>

              {gross > 0 && (
                <DiscountSelector
                  targetType="membership"
                  targetId={plan.id}
                  originalAmount={gross}
                  appliedDiscount={discount}
                  onApplyDiscount={setDiscount}
                />
              )}

              <div
                style={{
                  border: `1px solid ${UI.border}`,
                  borderRadius: 8,
                  padding: "10px 12px",
                  fontSize: 13,
                  color: UI.text2,
                  display: "grid",
                  gap: 4,
                }}
              >
                <div style={{ display: "flex", justifyContent: "space-between" }}>
                  <span>
                    {perPerson ? `${money(Number(plan.price))} × ${headCount} people` : "Group price"}
                  </span>
                  <span>{money(gross)}</span>
                </div>
                {discountOff > 0 && (
                  <div style={{ display: "flex", justifyContent: "space-between", color: UI.green }}>
                    <span>Discount ({discount?.discount_code})</span>
                    <span>-{money(discountOff)}</span>
                  </div>
                )}
                {feeTotal > 0 && (
                  <div style={{ display: "flex", justifyContent: "space-between" }}>
                    <span>Registration fees ({newCount} new)</span>
                    <span>{money(feeTotal)}</span>
                  </div>
                )}
                <div style={{ display: "flex", justifyContent: "space-between", fontWeight: 700, color: UI.text }}>
                  <span>To collect</span>
                  <span>{money(charge + feeTotal)}</span>
                </div>
                <div style={{ fontSize: 12, color: UI.muted }}>
                  {perPerson
                    ? `Recorded as ${headCount} payments, one for each person.`
                    : "Recorded as one payment for the group."}
                </div>
              </div>
            </>
          )}
        </>
      )}
    </ModalShell>
  );
}

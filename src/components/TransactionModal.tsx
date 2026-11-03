import { useEffect, useMemo, useRef, useState } from "react";
import type {
  TransactionDto,
  CreateTransactionInput,
  PaymentMethodDto,
  IncomeCategoryDto,
  ExpenseCategoryDto,
  ServiceDto,
  MemberSummaryDto,
} from "../api/tauri";
import { transactionCreate, smsSendRenewalThankYou } from "../api/tauri";
import { parseInputToISO, formatDateForInput, todayLocalISO } from "../utils/date";
import { useCalendar } from "../CalendarContext";
import { useMemberSearch } from "../hooks/useMemberSearch";
import { Chip, ErrorBanner, ModalShell, SegTabs, UI } from "./ui/PageKit";
import { useSmsOptions } from "../hooks/useSmsOptions";

type Kind = "income" | "expense";

interface Props {
  open: boolean;
  onClose: () => void;
  /** Which side the form opens on; the toggle still switches. */
  initialKind?: Kind;
  onSaved?: (tx: TransactionDto) => void;
  paymentMethods: PaymentMethodDto[];
  incomeCategories: IncomeCategoryDto[];
  expenseCategories: ExpenseCategoryDto[];
  services: ServiceDto[];
}

const label: React.CSSProperties = { display: "block", fontSize: 12.5, fontWeight: 600, color: UI.text3, marginBottom: 6 };

function ymdOffset(days: number): string {
  const d = new Date();
  d.setDate(d.getDate() + days);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

/**
 * Records a manual income or expense. Amount first, then one-click choices for
 * category, payment method and date; a member and plan are optional for income.
 * Reversals are not made here: they are recorded from the income or expense they
 * reverse, so they always point at the right record.
 */
export default function TransactionModal({
  open,
  onClose,
  initialKind = "income",
  onSaved,
  paymentMethods,
  incomeCategories,
  expenseCategories,
  services,
}: Props) {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);
  const toInput = (ymd: string) => (mode === "gc" ? ymd : formatDateForInput(ymd, calendar));

  const [kind, setKind] = useState<Kind>(initialKind);
  const [amount, setAmount] = useState("");
  const [date, setDate] = useState("");
  const [description, setDescription] = useState("");
  const [categoryId, setCategoryId] = useState<number | "">("");
  const [paymentMethodId, setPaymentMethodId] = useState<number | "">("");

  // Income: who paid and for which plan.
  const [memberId, setMemberId] = useState<number | "">("");
  const [memberSearch, setMemberSearch] = useState("");
  const [showMembers, setShowMembers] = useState(false);
  // The member chosen from the search results; the id alone is what gets saved.
  const [picked, setPicked] = useState<MemberSummaryDto | null>(null);
  const { results: memberMatches } = useMemberSearch(memberSearch, { enabled: open && showMembers, limit: 8 });
  const [serviceId, setServiceId] = useState<number | "">("");
  const [periodStart, setPeriodStart] = useState("");
  const [periodEnd, setPeriodEnd] = useState("");
  const [paymentStatus, setPaymentStatus] = useState("paid");
  const smsOptions = useSmsOptions(open);
  const [sendThankYou, setSendThankYou] = useState(false);
  // Settings → SMS decides whether the box shows; when it does, it starts ticked.
  useEffect(() => setSendThankYou(smsOptions.thankYou), [smsOptions.thankYou]);

  // Expense: who was paid.
  const [vendor, setVendor] = useState("");

  const [receiptUrl, setReceiptUrl] = useState("");
  const [more, setMore] = useState(false);
  const [saving, setSaving] = useState<null | "close" | "again">(null);
  const [error, setError] = useState<string | null>(null);
  const [savedCount, setSavedCount] = useState(0);
  const amountRef = useRef<HTMLInputElement>(null);

  const reset = (k: Kind, keepDate = false) => {
    setKind(k);
    setAmount("");
    if (!keepDate) setDate(toInput(todayLocalISO()));
    setDescription("");
    setCategoryId("");
    setMemberId("");
    setPicked(null);
    setMemberSearch("");
    setServiceId("");
    setPeriodStart("");
    setPeriodEnd("");
    setPaymentStatus("paid");
    setSendThankYou(smsOptions.thankYou);
    setVendor("");
    setReceiptUrl("");
    setError(null);
    window.setTimeout(() => amountRef.current?.focus(), 0);
  };

  useEffect(() => {
    if (!open) return;
    reset(initialKind);
    setPaymentMethodId(paymentMethods.find((p) => p.is_active)?.id ?? "");
    setMore(false);
    setSavedCount(0);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !showMembers) onClose();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [open, onClose, showMembers]);

  useEffect(() => {
    if (!showMembers) return;
    const onDoc = (e: MouseEvent) => {
      if (!(e.target as HTMLElement).closest("[data-member-combobox]")) setShowMembers(false);
    };
    document.addEventListener("mousedown", onDoc);
    return () => document.removeEventListener("mousedown", onDoc);
  }, [showMembers]);

  // Choosing a member's plan fills the price and the period it pays for.
  useEffect(() => {
    if (kind !== "income" || typeof serviceId !== "number") return;
    const svc = services.find((s) => s.id === serviceId);
    if (!svc) return;
    setAmount(String(svc.price));
    const member = picked && picked.id === memberId ? picked : undefined;
    const rawStart = member?.subscription_start_date?.slice(0, 10) || todayLocalISO();
    const start = new Date(`${rawStart}T00:00:00`);
    const end = new Date(start);
    end.setDate(end.getDate() + svc.period);
    const endYmd = `${end.getFullYear()}-${String(end.getMonth() + 1).padStart(2, "0")}-${String(end.getDate()).padStart(2, "0")}`;
    setPeriodStart(toInput(rawStart));
    setPeriodEnd(toInput(endYmd));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [serviceId, memberId, kind]);

  if (!open) return null;

  const isIncome = kind === "income";
  const categories = (isIncome ? incomeCategories : expenseCategories).filter((c) => c.is_active || c.id === categoryId);
  const methods = paymentMethods.filter((p) => p.is_active || p.id === paymentMethodId);
  const member = picked && picked.id === memberId ? picked : undefined;
  const plan = typeof serviceId === "number" ? services.find((s) => s.id === serviceId) : undefined;
  const category = categories.find((c) => c.id === categoryId);

  // What the record will be called when the description is left empty.
  const autoDescription = isIncome
    ? [plan ? plan.name : category?.name ?? "Income", member?.full_name].filter(Boolean).join(" — ")
    : [category?.name ?? "Expense", vendor.trim()].filter(Boolean).join(" — ");

  const todayIn = toInput(todayLocalISO());
  const yesterdayIn = toInput(ymdOffset(-1));

  const submit = async (then: "close" | "again") => {
    setError(null);
    const amt = parseFloat(amount);
    if (!Number.isFinite(amt) || amt <= 0) return setError("Enter an amount greater than 0.");
    const parsedDate = parseInputToISO(date, calendar);
    if (!parsedDate) return setError(mode === "gc" ? "Enter a valid date." : "Enter a valid Ethiopian date (yyyy-MM-dd).");
    let ps: string | null = null;
    let pe: string | null = null;
    if (isIncome && member) {
      if (periodStart) {
        ps = parseInputToISO(periodStart, calendar);
        if (!ps) return setError("The period start date is not valid.");
      }
      if (periodEnd) {
        pe = parseInputToISO(periodEnd, calendar);
        if (!pe) return setError("The period end date is not valid.");
      }
    }

    const input: CreateTransactionInput = {
      transaction_type: kind,
      amount: amt,
      transaction_date: `${parsedDate}T00:00:00Z`,
      description: description.trim() || autoDescription,
      member_id: isIncome && member ? member.id : null,
      service_id: isIncome && plan ? plan.id : null,
      payment_method_id: typeof paymentMethodId === "number" ? paymentMethodId : null,
      income_category_id: isIncome && typeof categoryId === "number" ? categoryId : null,
      payment_status: isIncome ? paymentStatus : "paid",
      subscription_period_start: ps ? `${ps}T00:00:00Z` : null,
      subscription_period_end: pe ? `${pe}T00:00:00Z` : null,
      expense_category_id: !isIncome && typeof categoryId === "number" ? categoryId : null,
      vendor: !isIncome ? vendor.trim() || null : null,
      receipt_url: receiptUrl.trim() || null,
      reference_transaction_id: null,
    };

    setSaving(then);
    try {
      const created = await transactionCreate(input);
      if (isIncome && member && smsOptions.thankYou && sendThankYou) {
        smsSendRenewalThankYou(member.id).catch((e) => console.error("Failed to send thank-you SMS:", e));
      }
      onSaved?.(created);
      if (then === "again") {
        setSavedCount((n) => n + 1);
        reset(kind, true);
      } else {
        onClose();
      }
    } catch (e: any) {
      setError(e?.message || "Could not save the record");
    } finally {
      setSaving(null);
    }
  };

  const accent = isIncome ? UI.green : UI.red;

  return (
    <ModalShell
      title={isIncome ? "Record Income" : "Record Expense"}
      sub={savedCount > 0 ? <span style={{ color: UI.green }}>{savedCount} saved — add the next one</span> : isIncome ? "Money that came in" : "Money that went out"}
      onClose={onClose}
      width={560}
      footer={
        <>
          <button type="button" className="button ghost" onClick={onClose} disabled={saving !== null} style={{ padding: "8px 16px", marginRight: "auto" }}>
            Cancel
          </button>
          <button type="button" className="button ghost" onClick={() => submit("again")} disabled={saving !== null} style={{ padding: "8px 16px" }}>
            {saving === "again" ? "Saving…" : "Save & add another"}
          </button>
          <button type="button" className="button" onClick={() => submit("close")} disabled={saving !== null} style={{ padding: "8px 20px", fontWeight: 700 }}>
            {saving === "close" ? "Saving…" : isIncome ? "Save income" : "Save expense"}
          </button>
        </>
      }
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          submit("close");
        }}
        style={{ display: "grid", gap: 16 }}
      >
        <SegTabs
          value={kind}
          onChange={(k) => {
            if (k !== kind) {
              setCategoryId("");
              setKind(k);
            }
          }}
          tabs={[
            { id: "income", label: "Income" },
            { id: "expense", label: "Expense" },
          ]}
        />

        {error && <ErrorBanner>{error}</ErrorBanner>}

        {/* Amount and date, the two things every record needs. */}
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))", gap: 12 }}>
          <div>
            <label style={label}>Amount *</label>
            <div style={{ position: "relative" }}>
              <input
                ref={amountRef}
                className="input"
                type="number"
                min="0"
                step="0.01"
                inputMode="decimal"
                value={amount}
                onChange={(e) => setAmount(e.target.value)}
                placeholder="0.00"
                style={{ fontSize: 20, fontWeight: 700, paddingRight: 48, fontFamily: "monospace", borderColor: amount ? accent : undefined }}
              />
              <span style={{ position: "absolute", right: 12, top: "50%", transform: "translateY(-50%)", fontSize: 12, color: UI.faint, fontWeight: 600 }}>ETB</span>
            </div>
          </div>
          <div>
            <label style={label}>Date *</label>
            <input
              className="input"
              type={mode === "gc" ? "date" : "text"}
              value={date}
              onChange={(e) => setDate(e.target.value)}
              placeholder={mode === "gc" ? "yyyy-MM-dd" : "yyyy-MM-dd (Ethiopian)"}
            />
            <div style={{ display: "flex", gap: 6, marginTop: 6 }}>
              <Chip on={date === todayIn} label="Today" onClick={() => setDate(todayIn)} />
              <Chip on={date === yesterdayIn} label="Yesterday" onClick={() => setDate(yesterdayIn)} />
            </div>
          </div>
        </div>

        {/* Category as one-click chips. */}
        <div>
          <label style={label}>Category</label>
          {categories.length === 0 ? (
            <div style={{ fontSize: 12, color: UI.faint }}>No {isIncome ? "income" : "expense"} categories yet. Add them under Settings → Finance.</div>
          ) : (
            <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
              {categories.map((c) => (
                <Chip key={c.id} on={categoryId === c.id} label={c.name} onClick={() => setCategoryId(categoryId === c.id ? "" : c.id)} />
              ))}
            </div>
          )}
        </div>

        {isIncome ? (
          <>
            {/* Optional member; picking one offers their plan, which fills the price. */}
            <div data-member-combobox style={{ position: "relative" }}>
              <label style={label}>Member (optional)</label>
              {member ? (
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    gap: 10,
                    padding: "8px 12px",
                    background: UI.surfaceRaised,
                    border: `1px solid ${UI.border}`,
                    borderRadius: 8,
                  }}
                >
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div style={{ fontSize: 13, fontWeight: 600, color: UI.text, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{member.full_name}</div>
                    <div style={{ fontSize: 11.5, color: UI.faint }}>
                      {member.phone_number}
                      {member.service_name ? ` · ${member.service_name}` : ""}
                    </div>
                  </div>
                  <button
                    type="button"
                    className="button ghost"
                    onClick={() => {
                      setMemberId("");
                      setPicked(null);
                      setServiceId("");
                      setMemberSearch("");
                    }}
                    style={{ fontSize: 12, padding: "4px 10px" }}
                  >
                    Change
                  </button>
                </div>
              ) : (
                <input
                  className="input"
                  value={memberSearch}
                  placeholder="Search by name, phone or ID — leave empty for walk-in income"
                  onChange={(e) => {
                    setMemberSearch(e.target.value);
                    setShowMembers(true);
                  }}
                  onFocus={() => setShowMembers(true)}
                />
              )}
              {showMembers && !member && memberMatches.length > 0 && (
                <div
                  style={{
                    position: "absolute",
                    top: "100%",
                    left: 0,
                    right: 0,
                    marginTop: 4,
                    background: "var(--c-18181c)",
                    border: `1px solid ${UI.border}`,
                    borderRadius: 8,
                    maxHeight: 240,
                    overflowY: "auto",
                    zIndex: 20,
                    boxShadow: "0 12px 28px rgba(var(--rgb-shade), calc(0.45 * var(--shade-k)))",
                  }}
                >
                  {memberMatches.map((m) => (
                    <button
                      key={m.id}
                      type="button"
                      onClick={() => {
                        setPicked(m);
                        setMemberId(m.id);
                        setMemberSearch(m.full_name);
                        setShowMembers(false);
                      }}
                      style={{
                        display: "flex",
                        width: "100%",
                        gap: 10,
                        alignItems: "baseline",
                        textAlign: "left",
                        background: "transparent",
                        border: "none",
                        padding: "8px 12px",
                        cursor: "pointer",
                        font: "inherit",
                        color: UI.text2,
                      }}
                      onMouseEnter={(e) => (e.currentTarget.style.background = "rgba(var(--rgb-ov), 0.06)")}
                      onMouseLeave={(e) => (e.currentTarget.style.background = "transparent")}
                    >
                      <span style={{ fontSize: 13, flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{m.full_name}</span>
                      <span style={{ fontSize: 11.5, color: UI.faint, fontFamily: "monospace" }}>{m.phone_number}</span>
                    </button>
                  ))}
                </div>
              )}
            </div>

            {member && (
              <div style={{ display: "grid", gap: 12, padding: 12, background: UI.surfaceDeep, border: `1px solid ${UI.border}`, borderRadius: 8 }}>
                <div>
                  <label style={label}>Plan paid for (optional)</label>
                  <select className="select" value={serviceId} onChange={(e) => setServiceId(e.target.value === "" ? "" : Number(e.target.value))}>
                    <option value="">Not a plan payment</option>
                    {services.map((s) => (
                      <option key={s.id} value={s.id}>
                        {s.name} — {Number(s.price).toLocaleString()} ETB
                      </option>
                    ))}
                  </select>
                  {plan && <div style={{ fontSize: 11.5, color: UI.faint, marginTop: 4 }}>Amount and period filled from the plan; change them if needed.</div>}
                </div>
                {plan && (
                  <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(160px, 1fr))", gap: 12 }}>
                    <div>
                      <label style={label}>Period from</label>
                      <input className="input" type={mode === "gc" ? "date" : "text"} value={periodStart} onChange={(e) => setPeriodStart(e.target.value)} />
                    </div>
                    <div>
                      <label style={label}>Period to</label>
                      <input className="input" type={mode === "gc" ? "date" : "text"} value={periodEnd} onChange={(e) => setPeriodEnd(e.target.value)} />
                    </div>
                  </div>
                )}
                {smsOptions.thankYou && (
                  <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12.5, color: UI.text3, cursor: "pointer" }}>
                    <input type="checkbox" checked={sendThankYou} onChange={(e) => setSendThankYou(e.target.checked)} style={{ accentColor: "var(--c-ffffff)" }} />
                    Send a thank-you SMS
                  </label>
                )}
              </div>
            )}
          </>
        ) : (
          <div>
            <label style={label}>Paid to (optional)</label>
            <input className="input" value={vendor} onChange={(e) => setVendor(e.target.value)} placeholder="e.g. Ethio Telecom, landlord, equipment supplier" />
          </div>
        )}

        {/* Payment method as chips. */}
        {methods.length > 0 && (
          <div>
            <label style={label}>Payment method</label>
            <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
              {methods.map((p) => (
                <Chip key={p.id} on={paymentMethodId === p.id} label={p.name} onClick={() => setPaymentMethodId(paymentMethodId === p.id ? "" : p.id)} />
              ))}
            </div>
          </div>
        )}

        <div>
          <label style={label}>Description</label>
          <input className="input" value={description} onChange={(e) => setDescription(e.target.value)} placeholder={autoDescription || "What was this for?"} />
          {!description.trim() && autoDescription && (
            <div style={{ fontSize: 11.5, color: UI.faint, marginTop: 4 }}>
              Left empty, it will be saved as “{autoDescription}”.
            </div>
          )}
        </div>

        <button
          type="button"
          onClick={() => setMore((v) => !v)}
          style={{ background: "none", border: "none", padding: 0, textAlign: "left", cursor: "pointer", fontSize: 12.5, fontWeight: 600, color: UI.text3 }}
        >
          {more ? "▾" : "▸"} More options <span style={{ color: UI.faint, fontWeight: 500 }}>({isIncome ? "payment status, " : ""}receipt)</span>
        </button>
        {more && (
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))", gap: 12 }}>
            {isIncome && (
              <div>
                <label style={label}>Payment status</label>
                <select className="select" value={paymentStatus} onChange={(e) => setPaymentStatus(e.target.value)}>
                  <option value="paid">Paid</option>
                  <option value="pending">Pending (not paid yet)</option>
                </select>
              </div>
            )}
            <div>
              <label style={label}>Receipt reference</label>
              <input className="input" value={receiptUrl} onChange={(e) => setReceiptUrl(e.target.value)} placeholder="Receipt no., link or file path" />
            </div>
          </div>
        )}
        <button type="submit" style={{ display: "none" }} />
      </form>
    </ModalShell>
  );
}

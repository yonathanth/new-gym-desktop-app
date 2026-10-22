import { useEffect, useMemo, useRef, useState } from "react";
import { transactionCreate, type PaymentMethodDto, type TransactionDto } from "../api/tauri";
import { useCalendar } from "../CalendarContext";
import { formatDate, formatDateForInput, parseInputToISO, todayLocalISO } from "../utils/date";
import { Chip, ErrorBanner, ModalShell, UI } from "./ui/PageKit";

const label: React.CSSProperties = { display: "block", fontSize: 12.5, fontWeight: 600, color: UI.text3, marginBottom: 6 };

/**
 * Reverses all or part of one record. Records cannot be edited, so this is how a
 * mistake, a duplicate or money given back is fixed: an income is reversed with a negative
 * return, an expense with a positive return. It can never
 * exceed what is left of the record after earlier returns.
 */
export default function ReturnModal({
  record,
  alreadyReturned,
  paymentMethods,
  onClose,
  onSaved,
}: {
  record: TransactionDto;
  alreadyReturned: number;
  paymentMethods: PaymentMethodDto[];
  onClose: () => void;
  onSaved: (tx: TransactionDto) => void;
}) {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);
  const isIncome = record.transaction_type === "income";
  const remaining = Math.max(0, Math.round((record.amount - alreadyReturned) * 100) / 100);

  const [amount, setAmount] = useState(String(remaining));
  const [date, setDate] = useState(mode === "gc" ? todayLocalISO() : formatDateForInput(todayLocalISO(), calendar));
  const [reason, setReason] = useState("");
  const [methodId, setMethodId] = useState<number | "">(record.payment_method_id ?? "");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const reasonRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    reasonRef.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onClose]);

  const amt = parseFloat(amount);
  const isFull = Number.isFinite(amt) && Math.abs(amt - remaining) < 0.005;
  const methods = paymentMethods.filter((p) => p.is_active || p.id === methodId);
  // Mistakes first: records cannot be edited, so a reversal is how they are fixed.
  const reasons = isIncome
    ? ["Recorded by mistake", "Wrong amount entered", "Duplicate entry", "Money given back to payer"]
    : ["Recorded by mistake", "Wrong amount entered", "Duplicate entry", "Money returned by supplier"];

  const submit = async () => {
    setError(null);
    if (!Number.isFinite(amt) || amt <= 0) return setError("Enter an amount greater than 0.");
    if (amt > remaining + 0.005) return setError(`At most ${remaining.toFixed(2)} ETB can be reversed on this record.`);
    if (!reason.trim()) return setError("Give a short reason so the reversal makes sense later.");
    const parsed = parseInputToISO(date, calendar);
    if (!parsed) return setError("Enter a valid date.");
    setSaving(true);
    try {
      const tx = await transactionCreate({
        transaction_type: isIncome ? "negative_return" : "positive_return",
        amount: amt,
        transaction_date: `${parsed}T00:00:00Z`,
        description: `${isFull ? "Reversal" : "Partial reversal"} of #${record.id}: ${reason.trim()}`,
        member_id: record.member_id ?? null,
        payment_method_id: typeof methodId === "number" ? methodId : null,
        reference_transaction_id: record.id,
        notes: reason.trim(),
      });
      onSaved(tx);
    } catch (e: any) {
      setError(e?.message || "Could not record the reversal");
      setSaving(false);
    }
  };

  return (
    <ModalShell
      title={isIncome ? "Reverse this income" : "Reverse this expense"}
      sub={
        isIncome
          ? "Takes the amount back out of income: for mistakes, duplicates or money given back (negative return)"
          : "Takes the amount back out of expenses: for mistakes, duplicates or money returned (positive return)"
      }
      onClose={onClose}
      width={500}
      footer={
        <>
          <button type="button" className="button ghost" onClick={onClose} disabled={saving} style={{ padding: "8px 16px" }}>
            Cancel
          </button>
          <button type="button" className="button" onClick={submit} disabled={saving || remaining <= 0} style={{ padding: "8px 20px", fontWeight: 700 }}>
            {saving ? "Saving…" : `Reverse ${Number.isFinite(amt) ? amt.toLocaleString() : 0} ETB`}
          </button>
        </>
      }
    >
      {/* The record being reversed. Long descriptions wrap instead of pushing the date out. */}
      <div
        style={{
          background: UI.surfaceDeep,
          border: `1px solid ${UI.border}`,
          borderRadius: 8,
          padding: "12px 14px",
          display: "grid",
          gap: 6,
          fontSize: 12.5,
          minWidth: 0,
        }}
      >
        <div style={{ display: "flex", alignItems: "flex-start", justifyContent: "space-between", gap: 10, minWidth: 0 }}>
          <span style={{ color: UI.text, fontWeight: 600, flex: 1, minWidth: 0, overflowWrap: "anywhere", lineHeight: 1.4 }}>
            #{record.id} · {record.description || (isIncome ? "Income" : "Expense")}
          </span>
          <span style={{ color: UI.muted, whiteSpace: "nowrap", flexShrink: 0 }}>{formatDate(record.transaction_date, calendar)}</span>
        </div>
        {(record.member_name || record.group_name || record.vendor) && (
          <div style={{ color: UI.muted, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
            {record.member_name || (record.group_name ? `Group: ${record.group_name}` : record.vendor)}
          </div>
        )}
        <div style={{ display: "grid", gridTemplateColumns: "repeat(3, minmax(0, 1fr))", gap: 8, marginTop: 4 }}>
          {[
            { k: "Recorded", v: record.amount },
            { k: "Already reversed", v: alreadyReturned },
            { k: "Can reverse", v: remaining },
          ].map((x) => (
            <div key={x.k} style={{ display: "grid", minWidth: 0 }}>
              <span style={{ fontSize: 11, color: UI.faint, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{x.k}</span>
              <span style={{ fontFamily: "monospace", fontWeight: 700, color: x.k === "Can reverse" ? UI.text : UI.text3 }}>{x.v.toFixed(2)}</span>
            </div>
          ))}
        </div>
      </div>

      {error && <ErrorBanner>{error}</ErrorBanner>}

      {remaining <= 0 ? (
        <div style={{ fontSize: 13, color: UI.muted }}>This record has already been reversed in full.</div>
      ) : (
        <>
          <div>
            <label style={label}>Amount to reverse *</label>
            <div style={{ position: "relative" }}>
              <input
                className="input"
                type="number"
                min="0"
                max={remaining}
                step="0.01"
                value={amount}
                onChange={(e) => setAmount(e.target.value)}
                style={{ fontSize: 18, fontWeight: 700, fontFamily: "monospace", paddingRight: 48 }}
              />
              <span style={{ position: "absolute", right: 12, top: "50%", transform: "translateY(-50%)", fontSize: 12, color: UI.faint, fontWeight: 600 }}>ETB</span>
            </div>
            <div style={{ display: "flex", gap: 6, marginTop: 6, flexWrap: "wrap" }}>
              <Chip on={isFull} label={`Full (${remaining.toLocaleString()})`} onClick={() => setAmount(String(remaining))} />
              <Chip on={Number.isFinite(amt) && Math.abs(amt - remaining / 2) < 0.005} label="Half" onClick={() => setAmount(String(Math.round((remaining / 2) * 100) / 100))} />
            </div>
          </div>

          <div>
            <label style={label}>Reason *</label>
            <input ref={reasonRef} className="input" value={reason} onChange={(e) => setReason(e.target.value)} placeholder="Why is this being reversed?" />
            <div style={{ display: "flex", gap: 6, marginTop: 6, flexWrap: "wrap" }}>
              {reasons.map((r) => (
                <Chip key={r} on={reason === r} label={r} onClick={() => setReason(r)} />
              ))}
            </div>
          </div>

          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(180px, 1fr))", gap: 12 }}>
            <div>
              <label style={label}>Date</label>
              <input className="input" type={mode === "gc" ? "date" : "text"} value={date} onChange={(e) => setDate(e.target.value)} />
            </div>
            {methods.length > 0 && (
              <div>
                <label style={label}>Money moved by (if any)</label>
                <select className="select" value={methodId} onChange={(e) => setMethodId(e.target.value === "" ? "" : Number(e.target.value))}>
                  <option value="">Not specified</option>
                  {methods.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name}
                    </option>
                  ))}
                </select>
              </div>
            )}
          </div>
        </>
      )}
    </ModalShell>
  );
}

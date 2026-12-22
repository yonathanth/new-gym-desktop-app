import { useState } from "react";
import {
  transactionCorrectDetails,
  type ExpenseCategoryDto,
  type IncomeCategoryDto,
  type PaymentMethodDto,
  type TransactionDto,
} from "../api/tauri";
import { ErrorBanner, ModalShell, UI } from "./ui/PageKit";

const label: React.CSSProperties = { display: "block", fontSize: 12.5, fontWeight: 600, color: UI.text3, marginBottom: 6 };

/**
 * Puts right how a record was paid, what it counts as and what it says. The amount
 * and date can't change here: a wrong amount or date is reversed and recorded again,
 * so totals already reported never move. The reason is kept on the record as a note.
 */
export default function CorrectDetailsModal({
  record,
  paymentMethods,
  incomeCategories,
  expenseCategories,
  onClose,
  onSaved,
}: {
  record: TransactionDto;
  paymentMethods: PaymentMethodDto[];
  incomeCategories: IncomeCategoryDto[];
  expenseCategories: ExpenseCategoryDto[];
  onClose: () => void;
  onSaved: (tx: TransactionDto) => void;
}) {
  const incomeSide = record.transaction_type === "income" || record.transaction_type === "negative_return";
  const expense = record.transaction_type === "expense";
  const [methodId, setMethodId] = useState<number | "">(record.payment_method_id ?? "");
  const [categoryId, setCategoryId] = useState<number | "">(
    (incomeSide ? record.income_category_id : record.expense_category_id) ?? ""
  );
  const [description, setDescription] = useState(record.description ?? "");
  const [vendor, setVendor] = useState(record.vendor ?? "");
  const [reason, setReason] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // Inactive choices stay listed when the record already uses them.
  const methods = paymentMethods.filter((m) => m.is_active || m.id === record.payment_method_id);
  const categories = (incomeSide ? incomeCategories : expenseCategories).filter(
    (c) => c.is_active || c.id === (incomeSide ? record.income_category_id : record.expense_category_id)
  );

  async function save() {
    setError(null);
    if (!reason.trim()) return setError("Say why this record is being corrected");
    if (!description.trim()) return setError("The description can't be empty");
    setSaving(true);
    try {
      const updated = await transactionCorrectDetails(record.id, {
        payment_method_id: typeof methodId === "number" ? methodId : null,
        income_category_id: incomeSide && typeof categoryId === "number" ? categoryId : null,
        expense_category_id: !incomeSide && typeof categoryId === "number" ? categoryId : null,
        description: description.trim(),
        vendor: expense ? vendor.trim() || null : null,
        reason: reason.trim(),
      });
      onSaved(updated);
    } catch (e) {
      setError((e as { message?: string })?.message || String(e) || "Could not save the correction");
    } finally {
      setSaving(false);
    }
  }

  return (
    <ModalShell
      title={`Correct record #${record.id}`}
      sub={`${record.amount.toFixed(2)} ETB. The amount and date stay as they are; for those, reverse the record and record it again.`}
      onClose={onClose}
      width={480}
      footer={
        <>
          <button className="button ghost" onClick={onClose} disabled={saving} style={{ fontSize: 13, padding: "8px 16px" }}>
            Cancel
          </button>
          <button className="button" onClick={save} disabled={saving} style={{ fontSize: 13, padding: "8px 18px", fontWeight: 600 }}>
            {saving ? "Saving..." : "Save correction"}
          </button>
        </>
      }
    >
      {error && <ErrorBanner>{error}</ErrorBanner>}

      <div>
        <label style={label}>Payment method</label>
        <select
          className="select"
          value={methodId}
          onChange={(e) => setMethodId(e.target.value === "" ? "" : Number(e.target.value))}
          style={{ width: "100%" }}
        >
          {record.payment_method_id == null && <option value="">None</option>}
          {methods.map((m) => (
            <option key={m.id} value={m.id}>
              {m.name}
            </option>
          ))}
        </select>
      </div>

      {(incomeSide || expense) && (
        <div>
          <label style={label}>{incomeSide ? "Income category" : "Expense category"}</label>
          <select
            className="select"
            value={categoryId}
            onChange={(e) => setCategoryId(e.target.value === "" ? "" : Number(e.target.value))}
            style={{ width: "100%" }}
          >
            {categoryId === "" && <option value="">None</option>}
            {categories.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
        </div>
      )}

      <div>
        <label style={label}>Description</label>
        <input className="input" value={description} onChange={(e) => setDescription(e.target.value)} />
      </div>

      {expense && (
        <div>
          <label style={label}>Vendor</label>
          <input className="input" value={vendor} onChange={(e) => setVendor(e.target.value)} />
        </div>
      )}

      <div>
        <label style={label}>Reason for the correction</label>
        <input
          className="input"
          value={reason}
          maxLength={500}
          onChange={(e) => setReason(e.target.value)}
          placeholder="e.g. Paid by Telebirr, entered as cash by mistake"
        />
        <div style={{ fontSize: 12, color: UI.muted, marginTop: 6 }}>
          Kept on the record as a note, with your name, and in the activity log.
        </div>
      </div>
    </ModalShell>
  );
}

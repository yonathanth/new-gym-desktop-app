import { useEffect, useRef, useState } from "react";
import { transactionUndoReversal, type TransactionDto } from "../api/tauri";
import { Chip, ErrorBanner, ModalShell, UI } from "./ui/PageKit";

const label: React.CSSProperties = { display: "block", fontSize: 12.5, fontWeight: 600, color: UI.text3, marginBottom: 6 };

const REASONS = ["Reversed by mistake", "Wrong record reversed", "Wrong amount reversed"];

/**
 * Undoes a reversal recorded by mistake. Nothing is erased: the reversal stays, and a
 * new record puts the same amount back on the same date.
 */
export default function UndoReversalModal({
  reversal,
  onClose,
  onSaved,
}: {
  reversal: TransactionDto;
  onClose: () => void;
  onSaved: (tx: TransactionDto) => void;
}) {
  const isIncome = reversal.transaction_type === "negative_return";
  const [reason, setReason] = useState("");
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

  const submit = async () => {
    setError(null);
    if (!reason.trim()) return setError("Give a short reason so the history makes sense later.");
    setSaving(true);
    try {
      onSaved(await transactionUndoReversal(reversal.id, reason.trim()));
    } catch (e: any) {
      setError(e?.message || "Could not undo the reversal");
      setSaving(false);
    }
  };

  return (
    <ModalShell
      title="Undo this reversal"
      sub={`Puts ${reversal.amount.toLocaleString()} ETB back into ${isIncome ? "income" : "expenses"}, on the date of the reversal`}
      onClose={onClose}
      width={460}
      footer={
        <>
          <button type="button" className="button ghost" onClick={onClose} disabled={saving} style={{ padding: "8px 16px" }}>
            Cancel
          </button>
          <button type="button" className="button" onClick={submit} disabled={saving} style={{ padding: "8px 20px", fontWeight: 700 }}>
            {saving ? "Saving…" : "Undo reversal"}
          </button>
        </>
      }
    >
      <div style={{ fontSize: 13, color: UI.text3, lineHeight: 1.5, overflowWrap: "anywhere" }}>
        #{reversal.id} · {reversal.description}
      </div>

      {error && <ErrorBanner>{error}</ErrorBanner>}

      <div>
        <label style={label}>Reason *</label>
        <input
          ref={reasonRef}
          className="input"
          value={reason}
          maxLength={500}
          onChange={(e) => setReason(e.target.value)}
          placeholder="Why is this being undone?"
        />
        <div style={{ display: "flex", gap: 6, marginTop: 6, flexWrap: "wrap" }}>
          {REASONS.map((r) => (
            <Chip key={r} on={reason === r} label={r} onClick={() => setReason(r)} />
          ))}
        </div>
      </div>

      <div style={{ fontSize: 12, color: UI.muted }}>
        All the records stay in the history. No message is sent to the member.
      </div>
    </ModalShell>
  );
}

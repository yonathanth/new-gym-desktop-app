import { useMemo, useState } from "react";
import { memberSubscriptionCorrect, type MemberAdditionalSubscriptionDto } from "../api/tauri";
import { useCalendar } from "../CalendarContext";
import { formatDateForInput, parseInputToISO } from "../utils/date";

interface Props {
  subscription: MemberAdditionalSubscriptionDto;
  onClose: () => void;
  onSaved: () => void;
}

/**
 * Moves an add-on's dates by hand, for a mistake nobody paid for. Admins and
 * supervisors only; the reason stays on the member's history with their name.
 */
export default function AddonCorrectDatesModal({ subscription, onClose, onSaved }: Props) {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);
  const [start, setStart] = useState(() => formatDateForInput(new Date(subscription.start_date), calendar));
  const [end, setEnd] = useState(() => formatDateForInput(new Date(subscription.end_date), calendar));
  const [reason, setReason] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const toIso = (input: string) => {
    const iso = parseInputToISO(input, calendar);
    if (!iso) return null;
    return iso.includes("T") ? iso : `${iso}T00:00:00Z`;
  };

  const save = async () => {
    const s = toIso(start);
    const e = toIso(end);
    if (!s || !e) {
      setError(mode === "gc" ? "Enter dates as yyyy-MM-dd." : "Enter valid Ethiopian calendar dates.");
      return;
    }
    if (!reason.trim()) {
      setError("Give a reason for changing the dates.");
      return;
    }
    setSaving(true);
    setError(null);
    try {
      await memberSubscriptionCorrect(subscription.id, { start_date: s, end_date: e, reason: reason.trim() });
      onSaved();
      onClose();
    } catch (err: any) {
      setError(err?.message || "Could not change the dates");
    } finally {
      setSaving(false);
    }
  };

  const field: React.CSSProperties = { background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", width: "100%" };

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
          maxWidth: 440,
          width: "100%",
          boxShadow: "0 16px 40px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
        }}
      >
        <h3 style={{ margin: "0 0 4px", fontSize: 17, fontWeight: 700, color: "var(--c-ffffff)" }}>Correct dates</h3>
        <div style={{ fontSize: 12, color: "var(--c-94a3b8)", marginBottom: 14, lineHeight: 1.6 }}>
          {subscription.service_name}. No payment is recorded for this change; it is kept on the
          member's history with your name and the reason. To add paid time, use Renew / Extend.
        </div>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
          <div>
            <label className="label">Start ({mode.toUpperCase()})</label>
            <input className="input" value={start} onChange={(e) => setStart(e.target.value)} style={field} />
          </div>
          <div>
            <label className="label">End ({mode.toUpperCase()})</label>
            <input className="input" value={end} onChange={(e) => setEnd(e.target.value)} style={field} />
          </div>
        </div>
        <label className="label" style={{ marginTop: 12 }}>
          Reason *
        </label>
        <input
          className="input"
          value={reason}
          onChange={(e) => setReason(e.target.value)}
          placeholder="e.g. Start date entered wrongly at sale"
          style={field}
        />
        {error && <div style={{ color: "var(--c-f87171)", fontSize: 13, marginTop: 10 }}>{error}</div>}
        <div style={{ display: "flex", justifyContent: "flex-end", gap: 10, marginTop: 20 }}>
          <button className="button ghost" onClick={onClose} style={{ fontSize: 13, padding: "8px 16px" }}>
            Cancel
          </button>
          <button className="button" disabled={saving} onClick={save} style={{ fontSize: 13, padding: "8px 16px" }}>
            {saving ? "Saving…" : "Save dates"}
          </button>
        </div>
      </div>
    </div>
  );
}

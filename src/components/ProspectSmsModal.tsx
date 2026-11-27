import { useEffect, useState } from "react";
import { smsProspectSend, type SmsBatchResult } from "../api/tauri";
import SmsLengthHint from "./SmsLengthHint";
import { DEFAULT_PROSPECT_MESSAGE, prospectSmsPreview } from "../utils/prospectSms";

export interface ProspectSmsTarget {
  id: number;
  name: string;
  phone: string;
  days: number;
  service?: string | null;
  smsCount?: number;
  lastSmsAt?: string | null;
}

function errorText(e: unknown, fallback: string): string {
  const err = e as { message?: string; data?: unknown };
  return err?.message ?? (typeof err?.data === "string" ? err.data : null) ?? (String(e) || fallback);
}

/**
 * Writes and sends an SMS to one or more prospects. {name}, {days} (since they were
 * added), {service} and {gym} are filled in for each.
 */
export default function ProspectSmsModal({
  targets,
  onClose,
  onSent,
}: {
  targets: ProspectSmsTarget[];
  onClose: () => void;
  onSent: (r: SmsBatchResult) => void;
}) {
  const [message, setMessage] = useState(DEFAULT_PROSPECT_MESSAGE);
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !sending) onClose();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onClose, sending]);

  const first = targets[0];
  const preview = prospectSmsPreview(message, first ? { name: first.name, days: first.days, service: first.service } : undefined);
  const textedBefore = targets.filter((t) => (t.smsCount ?? 0) > 0).length;

  const send = async () => {
    if (!message.trim() || targets.length === 0) return;
    setSending(true);
    setError(null);
    try {
      const r = await smsProspectSend(
        targets.map((t) => t.id),
        message
      );
      onSent(r);
    } catch (e) {
      setError(errorText(e, "Sending failed"));
    } finally {
      setSending(false);
    }
  };

  const tag = (t: string) => (
    <button
      key={t}
      type="button"
      className="button ghost"
      onClick={() => setMessage((m) => `${m.trimEnd()} ${t}`.trim())}
      style={{ fontSize: 11, padding: "2px 8px", borderRadius: 4 }}
    >
      +{t}
    </button>
  );

  return (
    <div className="modal-backdrop" onClick={() => !sending && onClose()}>
      <div
        className="modal"
        onClick={(e) => e.stopPropagation()}
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 12,
          padding: 24,
          width: "min(520px, calc(100vw - 32px))",
          boxShadow: "0 16px 40px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
        }}
      >
        <h3 style={{ margin: "0 0 4px", fontSize: 17, fontWeight: 700, color: "var(--c-ffffff)" }}>
          {targets.length === 1 ? `SMS to ${first.name}` : `SMS to ${targets.length} prospects`}
        </h3>
        <p style={{ margin: "0 0 16px", color: "var(--c-94a3b8)", fontSize: 13 }}>
          {targets.length === 1
            ? first.phone
            : targets
                .slice(0, 3)
                .map((t) => t.name)
                .join(", ") + (targets.length > 3 ? ` and ${targets.length - 3} more` : "")}
        </p>

        {textedBefore > 0 && (
          <p
            style={{
              margin: "0 0 12px",
              fontSize: 12.5,
              color: "var(--c-fbbf24)",
              background: "rgba(251, 191, 36, 0.08)",
              border: "1px solid rgba(251, 191, 36, 0.3)",
              borderRadius: 8,
              padding: "8px 10px",
            }}
          >
            {targets.length === 1
              ? `Already texted ${first.smsCount} time(s)${first.lastSmsAt ? `, last on ${new Date(first.lastSmsAt).toLocaleDateString()}` : ""}.`
              : `${textedBefore} of them were texted before.`}
          </p>
        )}

        <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center", marginBottom: 6 }}>
          <span style={{ fontSize: 12, fontWeight: 600, color: "var(--c-94a3b8)" }}>Message</span>
          {["{name}", "{service}", "{days}", "{gym}"].map(tag)}
        </div>
        <textarea
          className="input"
          rows={4}
          autoFocus
          value={message}
          onChange={(e) => setMessage(e.target.value)}
          style={{
            background: "var(--c-0c0c0e)",
            borderColor: "var(--c-27272e)",
            fontSize: 13,
            width: "100%",
            resize: "vertical",
            fontFamily: "inherit",
            lineHeight: 1.5,
          }}
        />
        <p style={{ fontSize: 12, color: "var(--c-cbd5e1)", margin: "6px 0 0" }}>Preview: {preview}</p>
        <SmsLengthHint text={preview} style={{ marginTop: 6 }} />
        <p style={{ fontSize: 12, color: "var(--c-94a3b8)", margin: "6px 0 0" }}>
          {"{days}"} is the number of days since they were added. Only Ethio Telecom numbers (09…) can receive SMS.
        </p>

        {error && <p style={{ margin: "12px 0 0", fontSize: 13, color: "var(--c-fca5a5)" }}>{error}</p>}

        <div style={{ display: "flex", justifyContent: "flex-end", gap: 10, marginTop: 18 }}>
          <button className="button ghost" onClick={onClose} disabled={sending} style={{ fontSize: 13, padding: "8px 16px" }}>
            Cancel
          </button>
          <button className="button" onClick={send} disabled={sending || !message.trim()} style={{ fontSize: 13, padding: "8px 16px" }}>
            {sending ? "Sending…" : targets.length === 1 ? "Send SMS" : `Send to ${targets.length}`}
          </button>
        </div>
      </div>
    </div>
  );
}

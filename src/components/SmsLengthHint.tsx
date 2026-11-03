import { smsLengthNote } from "../utils/smsLength";

/**
 * Goes under a message box: a quiet character count, or an amber notice once the
 * message is longer than one SMS.
 */
export default function SmsLengthHint({ text, style }: { text: string; style?: React.CSSProperties }) {
  const note = smsLengthNote(text);
  if (!note.warn) {
    return <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", textAlign: "right", ...style }}>{note.text}</div>;
  }
  return (
    <div
      role="alert"
      style={{
        display: "flex",
        gap: 8,
        alignItems: "flex-start",
        fontSize: 12,
        lineHeight: 1.45,
        color: "var(--c-fbbf24)",
        background: "rgba(251, 191, 36, 0.08)",
        border: "1px solid rgba(251, 191, 36, 0.3)",
        borderRadius: 8,
        padding: "8px 10px",
        ...style,
      }}
    >
      <span aria-hidden="true" style={{ flexShrink: 0 }}>⚠</span>
      <span>{note.text}</span>
    </div>
  );
}

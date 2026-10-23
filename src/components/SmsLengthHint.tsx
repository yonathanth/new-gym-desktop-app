import { smsLengthNote } from "../utils/smsLength";

/** The character count under a message box, warning once it is more than one SMS. */
export default function SmsLengthHint({ text, style }: { text: string; style?: React.CSSProperties }) {
  const note = smsLengthNote(text);
  return (
    <span
      role={note.warn ? "alert" : undefined}
      style={{ fontSize: 11.5, lineHeight: 1.4, color: note.warn ? "var(--c-fbbf24)" : "var(--c-94a3b8)", ...style }}
    >
      {note.warn ? "⚠ " : ""}
      {note.text}
    </span>
  );
}

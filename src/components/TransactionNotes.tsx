import { useEffect, useState } from "react";
import { transactionNoteAdd, transactionNotes, type TransactionNoteDto } from "../api/tauri";
import { useCalendar } from "../CalendarContext";
import { formatDate } from "../utils/date";

const MAX_LEN = 1000;

/** Stored as UTC "YYYY-MM-DD HH:MM:SS"; shown in this computer's time. */
function noteTime(created: string, calendar: { calendar: "gc" | "et" }): string {
  const d = new Date(created.includes("T") ? created : `${created.replace(" ", "T")}Z`);
  if (Number.isNaN(d.getTime())) return created;
  const time = d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
  return `${formatDate(d, calendar)} · ${time}`;
}

function errorText(e: unknown): string {
  const m = (e as { message?: string })?.message ?? (typeof e === "string" ? e : "");
  return m || "Could not save the note";
}

/**
 * The notes on one transaction, oldest first, with a box to add another. Notes are
 * permanent, so there is nothing to edit or delete; the box says so before saving.
 */
export default function TransactionNotes({
  transactionId,
  onAdded,
}: {
  transactionId: number;
  /** After a note is saved, e.g. to refresh the list's note markers. */
  onAdded?: () => void;
}) {
  const { mode } = useCalendar();
  const calendar = { calendar: mode as "gc" | "et" };
  const [notes, setNotes] = useState<TransactionNoteDto[] | null>(null);
  const [draft, setDraft] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    setNotes(null);
    setDraft("");
    setError(null);
    transactionNotes(transactionId)
      .then((n) => alive && setNotes(n))
      .catch((e) => {
        if (!alive) return;
        setNotes([]);
        setError(errorText(e));
      });
    return () => {
      alive = false;
    };
  }, [transactionId]);

  const text = draft.trim();
  const tooLong = draft.length > MAX_LEN;

  const save = async () => {
    if (!text || tooLong || saving) return;
    setSaving(true);
    setError(null);
    try {
      const note = await transactionNoteAdd(transactionId, text);
      setNotes((n) => [...(n ?? []), note]);
      setDraft("");
      onAdded?.();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div style={{ marginTop: 14, display: "grid", gap: 8 }}>
      <div style={{ display: "flex", alignItems: "baseline", justifyContent: "space-between", gap: 8 }}>
        <span style={{ fontSize: 12, fontWeight: 700, color: "var(--c-cbd5e1)", textTransform: "uppercase", letterSpacing: "0.04em" }}>
          Notes
        </span>
        {notes && notes.length > 0 && (
          <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>{notes.length}</span>
        )}
      </div>

      {notes == null ? (
        <div style={{ fontSize: 12.5, color: "var(--c-64748b)" }}>Loading…</div>
      ) : notes.length === 0 ? (
        <div style={{ fontSize: 12.5, color: "var(--c-64748b)" }}>No notes yet.</div>
      ) : (
        <div style={{ display: "grid", gap: 8, maxHeight: 240, overflowY: "auto", paddingRight: 2 }}>
          {notes.map((n) => (
            <div key={n.id} style={{ display: "flex", gap: 10, alignItems: "flex-start" }}>
              <div
                aria-hidden="true"
                style={{
                  width: 26,
                  height: 26,
                  borderRadius: "50%",
                  flexShrink: 0,
                  display: "grid",
                  placeItems: "center",
                  fontSize: 11.5,
                  fontWeight: 700,
                  color: "var(--c-e2e8f0)",
                  background: "var(--c-27272e)",
                  textTransform: "uppercase",
                }}
              >
                {n.author_name.slice(0, 1)}
              </div>
              <div
                style={{
                  flex: 1,
                  minWidth: 0,
                  background: "var(--c-0c0c0e)",
                  border: "1px solid var(--c-27272e)",
                  borderRadius: 8,
                  padding: "8px 10px",
                }}
              >
                <div style={{ display: "flex", alignItems: "baseline", gap: 6, flexWrap: "wrap", marginBottom: 3 }}>
                  <span style={{ fontSize: 12.5, fontWeight: 600, color: "var(--c-ffffff)" }}>{n.author_name}</span>
                  {n.author_role && (
                    <span style={{ fontSize: 10.5, color: "var(--c-94a3b8)", textTransform: "capitalize" }}>{n.author_role}</span>
                  )}
                  <span style={{ fontSize: 11, color: "var(--c-64748b)", marginLeft: "auto" }}>{noteTime(n.created_at, calendar)}</span>
                </div>
                <div style={{ fontSize: 13, color: "var(--c-e2e8f0)", whiteSpace: "pre-wrap", overflowWrap: "anywhere", lineHeight: 1.45 }}>
                  {n.body}
                </div>
              </div>
            </div>
          ))}
        </div>
      )}

      <div style={{ display: "grid", gap: 6 }}>
        <textarea
          className="textarea"
          rows={2}
          value={draft}
          disabled={saving}
          placeholder="Add a note…"
          aria-label="New note"
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
              e.preventDefault();
              save();
            }
          }}
          style={{ resize: "vertical", fontSize: 13, minHeight: 56 }}
        />
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <span style={{ fontSize: 11.5, color: tooLong ? "var(--c-f87171)" : "var(--c-64748b)", flex: 1 }}>
            {tooLong
              ? `${draft.length - MAX_LEN} characters too long`
              : "Notes can't be edited or deleted once added. Ctrl+Enter to add."}
          </span>
          <button
            type="button"
            className="button"
            onClick={save}
            disabled={!text || tooLong || saving}
            style={{ fontSize: 12.5, padding: "6px 14px" }}
          >
            {saving ? "Adding…" : "Add note"}
          </button>
        </div>
        {error && <div style={{ fontSize: 12.5, color: "var(--c-f87171)" }}>{error}</div>}
      </div>
    </div>
  );
}

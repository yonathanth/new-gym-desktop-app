import { useEffect, useState } from "react";
import {
  MAX_REMINDER_DAYS,
  smsServiceReminderDaysList,
  smsServiceReminderDaysSet,
  type ServiceReminderDaysDto,
} from "../api/tauri";

const row: React.CSSProperties = {
  display: "grid",
  gridTemplateColumns: "minmax(0, 1fr) 150px auto",
  gap: 8,
  alignItems: "center",
  padding: "6px 0",
  borderTop: "1px solid var(--c-1f1f26)",
};

/** "7, 3, 0" → [0, 3, 7]; null when something is not a whole number in range. */
function parse(text: string): number[] | null {
  const parts = text.split(/[\s,]+/).filter(Boolean);
  const nums = parts.map((s) => Number(s));
  if (nums.some((n) => !Number.isInteger(n) || n < 0 || n > MAX_REMINDER_DAYS)) return null;
  return [...new Set(nums)].sort((a, b) => a - b);
}

const show = (days: number[]) => [...days].sort((a, b) => b - a).join(", ");

/**
 * Renewal reminder days per membership package, under the gym-wide days. A yearly plan
 * can be reminded a month ahead while a monthly one only a few days ahead; a package
 * left empty follows the gym-wide days.
 */
export default function PackageReminderDays({
  gymWide,
  onShowToast,
}: {
  /** The gym-wide days as typed above, for the placeholder. */
  gymWide: string;
  onShowToast: (msg: string) => void;
}) {
  const [rows, setRows] = useState<ServiceReminderDaysDto[] | null>(null);
  const [text, setText] = useState<Record<number, string>>({});
  const [busy, setBusy] = useState<number | null>(null);
  const [error, setError] = useState<{ id: number; message: string } | null>(null);

  useEffect(() => {
    smsServiceReminderDaysList()
      .then((list) => {
        setRows(list);
        setText(Object.fromEntries(list.map((s) => [s.service_id, s.reminder_days ? show(s.reminder_days) : ""])));
      })
      .catch(() => setRows([]));
  }, []);

  async function save(s: ServiceReminderDaysDto) {
    const days = parse(text[s.service_id] ?? "");
    if (days === null) {
      setError({ id: s.service_id, message: `Whole numbers of days, 0 to ${MAX_REMINDER_DAYS}` });
      return;
    }
    setBusy(s.service_id);
    setError(null);
    try {
      const saved = await smsServiceReminderDaysSet(s.service_id, days);
      setRows((list) => list?.map((r) => (r.service_id === saved.service_id ? saved : r)) ?? null);
      setText((t) => ({ ...t, [s.service_id]: saved.reminder_days ? show(saved.reminder_days) : "" }));
      onShowToast(
        saved.reminder_days ? `${saved.name}: reminders ${show(saved.reminder_days)} days before` : `${saved.name}: gym-wide days`
      );
    } catch (e) {
      setError({ id: s.service_id, message: (e as { message?: string })?.message || "Could not save" });
    } finally {
      setBusy(null);
    }
  }

  if (!rows || rows.length === 0) return null;
  const savedText = (s: ServiceReminderDaysDto) => (s.reminder_days ? show(s.reminder_days) : "");

  return (
    <div style={{ marginTop: 12 }}>
      <span style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 2 }}>
        Per package
      </span>
      <p style={{ margin: "0 0 6px", fontSize: 11.5, color: "var(--c-64748b)" }}>
        Leave empty to use the days above. Up to {MAX_REMINDER_DAYS} days ahead, e.g. 30, 7 for a yearly plan.
      </p>
      {rows.map((s) => {
        const changed = (text[s.service_id] ?? "").trim() !== savedText(s);
        return (
          <div key={s.service_id}>
            <div style={row}>
              <span style={{ minWidth: 0 }}>
                <span style={{ display: "block", fontSize: 13, color: "var(--c-e2e8f0)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {s.name}
                </span>
                <span style={{ fontSize: 11.5, color: "var(--c-64748b)" }}>
                  {s.period_days} days{s.status !== "active" ? ` · ${s.status}` : ""}
                </span>
              </span>
              <input
                className="input"
                value={text[s.service_id] ?? ""}
                onChange={(e) => setText((t) => ({ ...t, [s.service_id]: e.target.value }))}
                onKeyDown={(e) => e.key === "Enter" && changed && save(s)}
                placeholder={gymWide.trim() || "gym-wide"}
                aria-label={`Reminder days for ${s.name}`}
                style={{ fontSize: 12.5, padding: "5px 8px" }}
              />
              <button
                type="button"
                className="button ghost"
                onClick={() => save(s)}
                disabled={!changed || busy === s.service_id}
                style={{ fontSize: 12, padding: "5px 12px", visibility: changed ? "visible" : "hidden" }}
              >
                {busy === s.service_id ? "Saving…" : "Save"}
              </button>
            </div>
            {error?.id === s.service_id && (
              <div style={{ fontSize: 11.5, color: "var(--c-f87171)", paddingBottom: 4 }}>{error.message}</div>
            )}
          </div>
        );
      })}
    </div>
  );
}

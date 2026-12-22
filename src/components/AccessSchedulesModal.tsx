import { useEffect, useState } from "react";
import {
  accessScheduleCreate,
  accessScheduleDelete,
  accessScheduleList,
  accessScheduleResend,
  accessScheduleUpdate,
  type AccessScheduleDto,
  type AccessWindows,
  type ServiceDto,
} from "../api/tauri";
import { ErrorBanner, ModalShell, UI } from "./ui/PageKit";

const INPUT: React.CSSProperties = { background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" };
/** Monday first on screen; the data is Sunday first. */
const DAYS: { idx: number; label: string }[] = [
  { idx: 1, label: "Monday" },
  { idx: 2, label: "Tuesday" },
  { idx: 3, label: "Wednesday" },
  { idx: 4, label: "Thursday" },
  { idx: 5, label: "Friday" },
  { idx: 6, label: "Saturday" },
  { idx: 0, label: "Sunday" },
];
const MAX_RANGES = 3;

const toTime = (m: number) => `${String(Math.floor(m / 60)).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
const fromTime = (t: string) => {
  const [h, m] = t.split(":").map(Number);
  return Number.isFinite(h) && Number.isFinite(m) ? h * 60 + m : 0;
};
const emptyWeek = (): AccessWindows => Array.from({ length: 7 }, () => []);

function terminalState(s: AccessScheduleDto): { text: string; color: string } {
  if (s.terminal_error) return { text: s.terminal_error, color: UI.red };
  if (s.terminal_synced_at) return { text: "On the door terminal", color: UI.green };
  return { text: "Waiting for the door terminal", color: UI.amber };
}

/**
 * Door hours for restricted plans such as off-peak. Each set of hours is written to
 * the door terminal, which turns people on a plan using it away outside those hours.
 */
export default function AccessSchedulesModal({
  onClose,
  plans,
  canEdit,
}: {
  onClose: () => void;
  plans: ServiceDto[];
  canEdit: boolean;
}) {
  const [list, setList] = useState<AccessScheduleDto[]>([]);
  const [editing, setEditing] = useState<AccessScheduleDto | "new" | null>(null);
  const [name, setName] = useState("");
  const [week, setWeek] = useState<AccessWindows>(emptyWeek());
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  async function load() {
    try {
      setList(await accessScheduleList());
    } catch (e: any) {
      setError(e?.message || "Could not load door hours");
    }
  }
  useEffect(() => {
    load();
  }, []);

  function startEdit(s: AccessScheduleDto | "new") {
    setError(null);
    setEditing(s);
    if (s === "new") {
      setName("Off-peak");
      // A common starting point: weekdays 06:00-16:00.
      setWeek(Array.from({ length: 7 }, (_, d) => (d >= 1 && d <= 5 ? [[360, 960]] : [])) as AccessWindows);
    } else {
      setName(s.name);
      setWeek(s.windows.map((d) => d.map((r) => [r[0], r[1]] as [number, number])));
    }
  }

  const setDay = (idx: number, ranges: [number, number][]) =>
    setWeek((w) => w.map((d, i) => (i === idx ? ranges : d)));

  function copyToWeekdays(from: number) {
    setWeek((w) => w.map((d, i) => (i >= 1 && i <= 5 ? w[from].map((r) => [r[0], r[1]] as [number, number]) : d)));
  }

  async function save() {
    if (!editing) return;
    setSaving(true);
    setError(null);
    try {
      if (editing === "new") await accessScheduleCreate({ name, windows: week });
      else await accessScheduleUpdate(editing.id, { name, windows: week });
      setEditing(null);
      await load();
    } catch (e: any) {
      setError(e?.message || "Could not save the hours");
    } finally {
      setSaving(false);
    }
  }

  async function remove(s: AccessScheduleDto) {
    setError(null);
    try {
      await accessScheduleDelete(s.id);
      await load();
    } catch (e: any) {
      setError(e?.message || "Could not remove the hours");
    }
  }

  async function resend(s: AccessScheduleDto) {
    setError(null);
    setNotice(null);
    try {
      const n = await accessScheduleResend(s.id);
      setNotice(
        n === 0
          ? `Nobody on a plan using '${s.name}' is on the door terminal yet.`
          : `Re-sending ${n} ${n === 1 ? "person" : "people"} on '${s.name}' to the door terminal.`,
      );
    } catch (e: any) {
      setError(e?.message || "Could not re-send to the door terminal");
    }
  }

  const planNames = (s: AccessScheduleDto) =>
    s.service_ids.map((id) => plans.find((p) => p.id === id)?.name ?? `#${id}`).join(", ");

  const btn: React.CSSProperties = { fontSize: 12, padding: "4px 10px" };

  return (
    <ModalShell
      title="Door hours"
      sub="Hours for plans like off-peak. The door terminal only lets people on these plans in during their hours, even when this computer is off."
      onClose={onClose}
      width={640}
      footer={
        editing ? (
          <>
            <button className="button ghost" onClick={() => setEditing(null)} disabled={saving} style={{ fontSize: 13, padding: "8px 16px" }}>
              Back
            </button>
            <button className="button" onClick={save} disabled={saving} style={{ fontSize: 13, padding: "8px 18px", fontWeight: 600 }}>
              {saving ? "Saving..." : "Save hours"}
            </button>
          </>
        ) : (
          <>
            <button className="button ghost" onClick={onClose} style={{ fontSize: 13, padding: "8px 16px" }}>
              Close
            </button>
            {canEdit && (
              <button className="button" onClick={() => startEdit("new")} style={{ fontSize: 13, padding: "8px 18px", fontWeight: 600 }}>
                Add hours
              </button>
            )}
          </>
        )
      }
    >
      {error && <ErrorBanner>{error}</ErrorBanner>}
      {notice && !editing && <div style={{ fontSize: 12.5, color: UI.green, marginBottom: 8 }}>{notice}</div>}

      {!editing && (
        <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          {list.length === 0 && (
            <div style={{ fontSize: 13, color: UI.muted }}>
              No door hours yet. Add some, then choose them on a plan under "Door hours".
            </div>
          )}
          {list.map((s) => {
            const st = terminalState(s);
            return (
              <div key={s.id} style={{ border: `1px solid ${UI.border}`, borderRadius: 8, padding: "10px 12px" }}>
                <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                  <span style={{ fontSize: 14, fontWeight: 600, color: UI.text, flex: 1 }}>{s.name}</span>
                  {canEdit && (
                    <>
                      {s.service_ids.length > 0 && (
                        <button
                          className="button ghost"
                          style={btn}
                          title="Send everyone on these plans to the door terminal again, so these hours are the only ones they have"
                          onClick={() => resend(s)}
                        >
                          Re-send people
                        </button>
                      )}
                      <button className="button ghost" style={btn} onClick={() => startEdit(s)}>
                        Edit
                      </button>
                      <button
                        className="button ghost"
                        style={btn}
                        disabled={s.service_ids.length > 0}
                        title={s.service_ids.length > 0 ? "Plans use these hours" : undefined}
                        onClick={() => remove(s)}
                      >
                        Remove
                      </button>
                    </>
                  )}
                </div>
                <div style={{ fontSize: 12.5, color: UI.text3, marginTop: 4 }}>{s.summary}</div>
                <div style={{ fontSize: 11.5, color: UI.muted, marginTop: 4 }}>
                  {s.service_ids.length > 0 ? `Plans: ${planNames(s)}` : "No plan uses these hours yet"}
                  {" · "}
                  <span style={{ color: st.color }}>{st.text}</span>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {editing && (
        <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
          <div>
            <label className="label">Name</label>
            <input className="input" value={name} onChange={(e) => setName(e.target.value)} style={{ width: "100%", ...INPUT }} />
          </div>
          <div style={{ fontSize: 11.5, color: UI.muted }}>
            Up to {MAX_RANGES} time ranges a day, for example 15:00-17:00 and 19:00-21:00. A day with no range means no
            entry that day. People already inside are not sent out when a range ends.
          </div>
          {DAYS.map(({ idx, label }) => {
            const ranges = week[idx] ?? [];
            return (
              <div key={idx} style={{ display: "flex", alignItems: "flex-start", gap: 10, borderTop: `1px solid ${UI.rowBorder}`, paddingTop: 8 }}>
                <div style={{ width: 90, fontSize: 13, color: UI.text2, paddingTop: 6 }}>{label}</div>
                <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 6 }}>
                  {ranges.length === 0 && <div style={{ fontSize: 12.5, color: UI.faint, paddingTop: 6 }}>No entry</div>}
                  {ranges.map((r, i) => (
                    <div key={i} style={{ display: "flex", alignItems: "center", gap: 6 }}>
                      <input
                        type="time"
                        className="input"
                        value={toTime(r[0])}
                        onChange={(e) => setDay(idx, ranges.map((x, j) => (j === i ? [fromTime(e.target.value), x[1]] : x)))}
                        style={{ width: 120, ...INPUT }}
                      />
                      <span style={{ color: UI.muted }}>to</span>
                      <input
                        type="time"
                        className="input"
                        value={toTime(r[1])}
                        onChange={(e) => setDay(idx, ranges.map((x, j) => (j === i ? [x[0], fromTime(e.target.value)] : x)))}
                        style={{ width: 120, ...INPUT }}
                      />
                      <button className="button ghost" style={btn} onClick={() => setDay(idx, ranges.filter((_, j) => j !== i))}>
                        ✕
                      </button>
                    </div>
                  ))}
                </div>
                <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                  <button
                    className="button ghost"
                    style={btn}
                    disabled={ranges.length >= MAX_RANGES}
                    onClick={() => {
                      const last = ranges[ranges.length - 1];
                      const start = last ? Math.min(last[1] + 60, 22 * 60) : 6 * 60;
                      setDay(idx, [...ranges, [start, Math.min(start + 120, 23 * 60 + 59)]]);
                    }}
                  >
                    + Range
                  </button>
                  {idx === 1 && (
                    <button className="button ghost" style={btn} onClick={() => copyToWeekdays(1)}>
                      Copy to Tue-Fri
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </ModalShell>
  );
}

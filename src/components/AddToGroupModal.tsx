import { useEffect, useMemo, useState } from "react";
import {
  memberGroupAddMember,
  memberGroupIndex,
  memberList,
  type GroupIndexEntry,
  type MemberGroupDto,
  type MemberSummaryDto,
} from "../api/tauri";
import { ModalShell, ErrorBanner, UI } from "./ui/PageKit";
import { useCalendar } from "../CalendarContext";
import { formatDateForInput, parseInputToISO } from "../utils/date";

const INPUT: React.CSSProperties = { background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" };
const ALLOWED = ["pending", "inactive", "active"];

/**
 * Adds one person to a group to correct a mistake at the desk. They move onto the
 * group's plan from the date chosen; nothing is charged. The backend re-checks room,
 * status, other groups and renewals paid ahead.
 */
export default function AddToGroupModal({
  group,
  onClose,
  onDone,
}: {
  group: MemberGroupDto;
  onClose: () => void;
  onDone: (g: MemberGroupDto) => void;
}) {
  const { mode: calMode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: calMode as "gc" | "et" }), [calMode]);
  const [search, setSearch] = useState("");
  const [results, setResults] = useState<MemberSummaryDto[]>([]);
  const [picked, setPicked] = useState<MemberSummaryDto | null>(null);
  const [date, setDate] = useState(() => formatDateForInput(new Date(), calendar));
  const [groupIndex, setGroupIndex] = useState<Map<number, GroupIndexEntry>>(new Map());
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    memberGroupIndex()
      .then((idx) => setGroupIndex(new Map(idx.map((e) => [e.member_id, e]))))
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    const term = search.trim();
    if (!term) {
      setResults([]);
      return;
    }
    let alive = true;
    const t = setTimeout(() => {
      memberList({ search: term, limit: 12, offset: 0 })
        .then((res) => alive && setResults(res.data))
        .catch(() => alive && setResults([]));
    }, 200);
    return () => {
      alive = false;
      clearTimeout(t);
    };
  }, [search]);

  const blocker = (m: MemberSummaryDto): string | null => {
    if (group.members.some((x) => x.member_id === m.id)) return "In this group";
    const g = groupIndex.get(m.id);
    if (g) return `In '${g.group_name}'`;
    if (m.status === "frozen") return "Frozen: unfreeze first";
    if (!ALLOWED.includes(m.status)) return m.status;
    return null;
  };

  function pick(m: MemberSummaryDto) {
    if (blocker(m)) return;
    setPicked(m);
    setSearch("");
    setResults([]);
    // Prefilled with their current start, which a correction usually keeps.
    if (m.subscription_start_date) setDate(formatDateForInput(new Date(m.subscription_start_date), calendar));
  }

  async function submit() {
    setError(null);
    if (!picked) return setError("Choose who to add");
    const iso = parseInputToISO(date, calendar);
    if (!iso) {
      return setError(calMode === "gc" ? "Invalid date. Use yyyy-MM-dd." : "Invalid EC date. Use yyyy-MM-dd in Ethiopian calendar.");
    }
    setSaving(true);
    try {
      onDone(await memberGroupAddMember(group.id, { member_id: picked.id, subscription_start_date: `${iso}T00:00:00Z` }));
    } catch (e: unknown) {
      setError((e as { message?: string })?.message || String(e) || "Could not add them to the group");
    } finally {
      setSaving(false);
    }
  }

  return (
    <ModalShell
      title={`Add to ${group.name}`}
      sub={`A correction: they move onto ${group.service_name ?? "the group's plan"} from the start date below. No payment is recorded, and nobody else in the group changes.`}
      onClose={onClose}
      width={520}
      footer={
        <>
          <button className="button ghost" onClick={onClose} disabled={saving} style={{ fontSize: 13, padding: "8px 16px" }}>
            Cancel
          </button>
          <button className="button" onClick={submit} disabled={saving || !picked} style={{ fontSize: 13, padding: "8px 18px", fontWeight: 600 }}>
            {saving ? "Saving..." : "Add to group"}
          </button>
        </>
      }
    >
      {error && <ErrorBanner>{error}</ErrorBanner>}
      <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div>
          <label className="label">Member</label>
          {picked ? (
            <div
              style={{
                display: "flex",
                alignItems: "center",
                gap: 10,
                padding: "7px 10px",
                border: `1px solid ${UI.border}`,
                borderRadius: 8,
              }}
            >
              <span style={{ fontSize: 13, fontWeight: 600, color: UI.text, flex: 1 }}>
                {picked.full_name} <span style={{ color: UI.faint, fontWeight: 400 }}>#{picked.id}</span>
              </span>
              <span style={{ fontSize: 11.5, color: UI.muted, textTransform: "capitalize" }}>{picked.status}</span>
              <button type="button" className="button ghost" onClick={() => setPicked(null)} style={{ fontSize: 12, padding: "2px 8px" }}>
                Change
              </button>
            </div>
          ) : (
            <>
              <input
                className="input"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Find a member by name, phone or ID"
                style={INPUT}
                autoFocus
              />
              {results.length > 0 && (
                <div style={{ display: "flex", flexDirection: "column", gap: 4, marginTop: 6 }}>
                  {results.map((m) => {
                    const why = blocker(m);
                    return (
                      <button
                        key={m.id}
                        type="button"
                        className="button ghost"
                        disabled={!!why}
                        onClick={() => pick(m)}
                        style={{ display: "flex", justifyContent: "space-between", fontSize: 12.5, padding: "6px 10px", textAlign: "left" }}
                      >
                        <span>
                          {m.full_name} <span style={{ color: UI.faint }}>#{m.id} · {m.phone_number}</span>
                        </span>
                        <span style={{ color: why ? UI.amber : UI.muted, textTransform: "capitalize" }}>{why ?? m.status}</span>
                      </button>
                    );
                  })}
                </div>
              )}
            </>
          )}
        </div>
        <div>
          <label className="label">Start date on the group plan</label>
          <input className="input" value={date} onChange={(e) => setDate(e.target.value)} placeholder="yyyy-MM-dd" style={INPUT} />
          <div style={{ fontSize: 11.5, color: UI.muted, marginTop: 4 }}>
            The end date follows from the plan's length. Their visit count starts again from zero.
          </div>
        </div>
      </div>
    </ModalShell>
  );
}

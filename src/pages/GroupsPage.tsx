import { useAuth } from "../AuthContext";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  memberGroupList,
  memberGroupRemoveMember,
  memberGroupUpdate,
  settingsGet,
  type MemberGroupDto,
} from "../api/tauri";
import { useCalendar } from "../CalendarContext";
import { formatDate } from "../utils/date";
import GroupStartModal, { type GroupStartMode } from "../components/GroupStartModal";
import AddToGroupModal from "../components/AddToGroupModal";
import StartGroupMembersModal from "../components/StartGroupMembersModal";
import ManageMemberButton from "../components/ManageMemberButton";
import { memberGroupGet } from "../api/tauri";
import {
  Badge,
  CARD,
  EmptyState,
  ErrorBanner,
  ModalShell,
  Page,
  PageHeader,
  PageTitle,
  SearchInput,
  UI,
  type Tone,
} from "../components/ui/PageKit";

const STATUS_TONE: Record<string, Tone> = {
  active: "good",
  pending: "warn",
  frozen: "info",
  inactive: "bad",
};

/** Groups of members who registered on a group plan together. */
export default function GroupsPage({
  focusGroupId,
  startMemberId,
}: {
  focusGroupId?: number;
  /** From the Members page: open this pending member's start dialog in the focused group. */
  startMemberId?: number;
}) {
  const { can } = useAuth();
  const canCreate = can("groups.create");
  const canAssign = can("groups.assign");
  const { mode } = useCalendar();
  // Open to every role while a manager has it switched on in Settings.
  const [assignEnabled, setAssignEnabled] = useState(false);
  useEffect(() => {
    settingsGet()
      .then((s) => setAssignEnabled(Boolean(s.group_assign_enabled)))
      .catch(() => setAssignEnabled(false));
  }, []);
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);

  const [groups, setGroups] = useState<MemberGroupDto[]>([]);
  const [search, setSearch] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [start, setStart] = useState<{ mode: GroupStartMode; group?: MemberGroupDto } | null>(null);
  const [editing, setEditing] = useState<MemberGroupDto | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const load = async () => {
    setLoading(true);
    try {
      setGroups(await memberGroupList(search.trim() || undefined));
      setError(null);
    } catch (e: any) {
      setError(e?.message || "Could not load groups");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    const t = setTimeout(load, 200);
    return () => clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [search]);

  const replace = (g: MemberGroupDto) =>
    setGroups((list) => (list.some((x) => x.id === g.id) ? list.map((x) => (x.id === g.id ? g : x)) : [g, ...list]));

  return (
    <Page>
      <PageHeader
        left={
          <PageTitle
            title="Groups"
            sub="People who registered on a group plan together. Each is managed on their own; renew them here to keep them together."
          />
        }
        right={
          <>
            {canAssign && assignEnabled && (
              <button
                className="button ghost"
                onClick={() => setStart({ mode: "assign" })}
                title="Group people who already registered, without recording a payment"
                style={{ fontSize: 13, padding: "8px 14px" }}
              >
                Group existing members
              </button>
            )}
            {canCreate && (
              <button className="button" onClick={() => setStart({ mode: "create" })} style={{ fontSize: 13, padding: "8px 16px", fontWeight: 600 }}>
                Register group
              </button>
            )}
          </>
        }
      />

      <div style={{ display: "flex", gap: 12, alignItems: "center", flexWrap: "wrap" }}>
        <SearchInput value={search} onChange={setSearch} placeholder="Search group, member name, phone or ID" />
        <span style={{ fontSize: 13, color: UI.muted }}>
          {loading ? "Loading..." : `${groups.length} group${groups.length === 1 ? "" : "s"}`}
        </span>
      </div>

      {notice && (
        <div
          style={{
            fontSize: 13,
            color: UI.green,
            border: `1px solid color-mix(in srgb, ${UI.green} 30%, transparent)`,
            borderRadius: 8,
            padding: "8px 12px",
          }}
        >
          {notice}
        </div>
      )}
      {error && <ErrorBanner>{error}</ErrorBanner>}

      {!loading && groups.length === 0 ? (
        <div style={CARD}>
          <EmptyState
            title={search ? "No groups match" : "No groups yet"}
            sub={
              search
                ? "Try a member's name, phone number or ID."
                : "Create a group plan on the Services page, then register a group here."
            }
          />
        </div>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          {groups.map((g) => (
            <GroupCard
              key={g.id}
              group={g}
              focused={g.id === focusGroupId}
              calendar={calendar}
              onRenew={() => setStart({ mode: "renew", group: g })}
              onActivate={() => setStart({ mode: "activate", group: g })}
              startMemberId={g.id === focusGroupId ? startMemberId : undefined}
              onEdit={() => setEditing(g)}
              onChanged={replace}
              onError={setError}
            />
          ))}
        </div>
      )}

      {start && (
        <GroupStartModal
          mode={start.mode}
          group={start.group}
          onClose={() => setStart(null)}
          onDone={(g) => {
            setStart(null);
            replace(g);
            setNotice(
              start.mode === "renew"
                ? `Renewed '${g.name}'.`
                : start.mode === "activate"
                  ? `Activated '${g.name}'.`
                  : start.mode === "assign"
                    ? `Grouped ${g.members.length} members as '${g.name}'.`
                    : g.members.every((m) => m.status === "pending")
                      ? `Registered '${g.name}' as pending. Activate it here when they start.`
                      : `Registered '${g.name}'.`
            );
            window.dispatchEvent(new CustomEvent("members:refresh"));
          }}
        />
      )}

      {editing && (
        <EditGroupModal
          group={editing}
          onClose={() => setEditing(null)}
          onSaved={(g) => {
            setEditing(null);
            replace(g);
          }}
        />
      )}
    </Page>
  );
}

function GroupCard({
  group,
  focused,
  calendar,
  onRenew,
  onActivate,
  startMemberId,
  onEdit,
  onChanged,
  onError,
}: {
  group: MemberGroupDto;
  focused: boolean;
  calendar: { calendar: "gc" | "et" };
  onRenew: () => void;
  onActivate: () => void;
  startMemberId?: number;
  onEdit: () => void;
  onChanged: (g: MemberGroupDto) => void;
  onError: (m: string) => void;
}) {
  const { can } = useAuth();
  const canEdit = can("groups.edit");
  const canRenew = can("groups.renew");
  const canActivate = can("groups.activate");
  const canRemove = can("groups.remove_member");
  const canAdd = can("groups.add_member");
  const [adding, setAdding] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const [showPast, setShowPast] = useState(false);
  const [confirmRemove, setConfirmRemove] = useState<number | null>(null);
  // People in a group can start on different days: whose start dialog is open.
  const [starting, setStarting] = useState<number[] | null>(null);
  const opened = useRef(false);
  useEffect(() => {
    if (opened.current || startMemberId == null) return;
    if (group.members.some((m) => m.member_id === startMemberId && m.status === "pending")) {
      opened.current = true;
      setStarting([startMemberId]);
    }
  }, [startMemberId, group.members]);

  useEffect(() => {
    if (focused) ref.current?.scrollIntoView({ block: "center" });
  }, [focused]);

  // A group registered pending is activated, not renewed: activation honours a
  // payment already taken at registration.
  const pending = group.members.length > 0 && group.members.every((m) => m.status === "pending");
  const readyToRenew =
    !pending && group.members.length > 0 && group.members.every((m) => m.status === "pending" || m.status === "inactive");
  const short = group.group_size != null && group.members.length < group.group_size;
  // Some have started and some are still waiting to.
  const waiting = group.members.filter((m) => m.status === "pending").length;
  const partlyStarted = !pending && waiting > 0;
  const canStartMembers = canActivate && group.service_id != null;
  // Room for a correction: below the exact size, or below the 50 ceiling when open-ended.
  const hasRoom =
    group.group_size != null && group.members.length < (group.group_open_ended ? 50 : group.group_size);

  const openMember = (id: number) =>
    window.dispatchEvent(new CustomEvent("app:navigate", { detail: { route: "member_detail", id } }));

  async function remove(memberId: number) {
    try {
      onChanged(await memberGroupRemoveMember(group.id, memberId));
    } catch (e: any) {
      onError(e?.message || "Could not take the member out");
    } finally {
      setConfirmRemove(null);
    }
  }

  return (
    <div ref={ref} style={{ ...CARD, borderColor: focused ? UI.text2 : UI.border, padding: "14px 16px" }}>
      <div style={{ display: "flex", alignItems: "flex-start", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
        <div style={{ minWidth: 0 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <span style={{ fontSize: 15, fontWeight: 700, color: UI.text }}>{group.name}</span>
            <span style={{ fontSize: 12, color: UI.faint, fontFamily: "monospace" }}>#{group.id}</span>
            {group.service_name && (
              <Badge tone="accent">
                <span style={{ textTransform: "none" }}>
                  {group.service_name}
                  {group.group_size != null ? ` · group of ${group.group_size}${group.group_open_ended ? " or more" : ""}` : ""}
                </span>
              </Badge>
            )}
            {pending && (
              <Badge tone="warn">
                <span style={{ textTransform: "none" }}>
                  Pending{group.paid_pending_at ? ` · paid ${formatDate(group.paid_pending_at, calendar)}` : " · not paid"}
                </span>
              </Badge>
            )}
            {partlyStarted && (
              <Badge tone="warn">
                <span style={{ textTransform: "none" }}>
                  {waiting} waiting to start{group.paid_pending_at ? " · paid" : ""}
                </span>
              </Badge>
            )}
            {short && (
              <Badge tone="warn">
                <span style={{ textTransform: "none" }}>
                  {group.members.length} of {group.group_size}{group.group_open_ended ? "+" : ""}
                </span>
              </Badge>
            )}
          </div>
          <div style={{ fontSize: 12, color: UI.muted, marginTop: 3 }}>
            Since {formatDate(group.created_at, calendar)}
            {group.notes ? ` · ${group.notes}` : ""}
          </div>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          {canAdd && !pending && hasRoom && (
            <button
              className="button ghost"
              onClick={() => setAdding(true)}
              title="Correction: add someone to this group without charging"
              style={{ fontSize: 12, padding: "6px 12px" }}
            >
              Add person
            </button>
          )}
          {canEdit && (
            <button className="button ghost" onClick={onEdit} style={{ fontSize: 12, padding: "6px 12px" }}>
              Edit
            </button>
          )}
          {pending ? (
            canActivate && (
              <button className="button" onClick={onActivate} style={{ fontSize: 12, padding: "6px 12px", fontWeight: 600 }}>
                Activate group
              </button>
            )
          ) : (
            canRenew && (
            <button
              className={readyToRenew ? "button" : "button ghost"}
              onClick={onRenew}
              title={readyToRenew ? undefined : "Active and frozen members renew ahead: their group period starts when their current one ends"}
              style={{ fontSize: 12, padding: "6px 12px", fontWeight: 600 }}
            >
              Renew group
            </button>
            )
          )}
        </div>
      </div>

      <div style={{ marginTop: 10, display: "flex", flexDirection: "column" }}>
        {group.members.length === 0 && (
          <div style={{ fontSize: 13, color: UI.muted, padding: "6px 0" }}>Nobody is in this group now.</div>
        )}
        {group.members.map((m) => (
          <div
            key={m.member_id}
            style={{
              display: "grid",
              gridTemplateColumns: "minmax(140px, 2fr) minmax(100px, 1fr) 90px minmax(120px, 1fr) auto",
              gap: 10,
              alignItems: "center",
              padding: "8px 0",
              borderTop: `1px solid ${UI.rowBorder}`,
              fontSize: 13,
            }}
          >
            <button
              type="button"
              onClick={() => openMember(m.member_id)}
              style={{ background: "none", border: "none", padding: 0, textAlign: "left", color: UI.text, fontWeight: 600, cursor: "pointer", fontSize: 13 }}
            >
              {m.full_name} <span style={{ color: UI.faint, fontWeight: 400 }}>#{m.member_id}</span>
            </button>
            <span style={{ color: UI.text3, fontFamily: "monospace", fontSize: 12 }}>{m.phone_number}</span>
            <span>
              <Badge tone={STATUS_TONE[m.status] ?? "neutral"}>{m.status}</Badge>
            </span>
            <span style={{ color: UI.muted, fontSize: 12 }}>Ends {formatDate(m.subscription_end_date, calendar)}</span>
            <span style={{ display: "flex", gap: 6, justifyContent: "flex-end" }}>
            {m.status === "pending" && canStartMembers && (
              <button
                className="button"
                onClick={() => setStarting([m.member_id])}
                title="Start this person on their own date. The rest of the group stays as it is."
                style={{ fontSize: 11.5, padding: "3px 10px", fontWeight: 600 }}
              >
                Start
              </button>
            )}
            <ManageMemberButton
              memberId={m.member_id}
              onSaved={() => {
                memberGroupGet(group.id).then(onChanged).catch(() => {});
              }}
            />
            {confirmRemove === m.member_id ? (
              <span style={{ display: "flex", gap: 6 }}>
                <button className="button ghost" onClick={() => remove(m.member_id)} style={{ fontSize: 11.5, padding: "3px 8px", color: UI.red }}>
                  Take out
                </button>
                <button className="button ghost" onClick={() => setConfirmRemove(null)} style={{ fontSize: 11.5, padding: "3px 8px" }}>
                  Keep
                </button>
              </span>
            ) : canRemove ? (
              <button
                className="button ghost"
                onClick={() => setConfirmRemove(m.member_id)}
                title="Take this member out of the group. Their subscription is not changed."
                style={{ fontSize: 11.5, padding: "3px 8px" }}
              >
                Remove
              </button>
            ) : null}
            </span>
          </div>
        ))}
      </div>

      {group.past_members.length > 0 && (
        <div style={{ marginTop: 6 }}>
          <button
            type="button"
            onClick={() => setShowPast((v) => !v)}
            style={{ background: "none", border: "none", padding: 0, color: UI.muted, fontSize: 12, cursor: "pointer" }}
          >
            {showPast ? "Hide" : "Show"} {group.past_members.length} former member{group.past_members.length === 1 ? "" : "s"}
          </button>
          {showPast &&
            group.past_members.map((m) => (
              <div key={`${m.member_id}-${m.left_at}`} style={{ display: "flex", gap: 10, fontSize: 12.5, color: UI.muted, padding: "4px 0" }}>
                <button
                  type="button"
                  onClick={() => openMember(m.member_id)}
                  style={{ background: "none", border: "none", padding: 0, color: UI.text3, cursor: "pointer", fontSize: 12.5 }}
                >
                  {m.full_name} #{m.member_id}
                </button>
                <span>left {m.left_at ? formatDate(m.left_at, calendar) : ""}</span>
              </div>
            ))}
        </div>
      )}

      {starting && (
        <StartGroupMembersModal
          group={group}
          initialMemberIds={starting}
          onClose={() => setStarting(null)}
          onDone={(g) => {
            setStarting(null);
            onChanged(g);
            window.dispatchEvent(new CustomEvent("members:refresh"));
          }}
        />
      )}

      {adding && (
        <AddToGroupModal
          group={group}
          onClose={() => setAdding(false)}
          onDone={(g) => {
            setAdding(false);
            onChanged(g);
          }}
        />
      )}
    </div>
  );
}

function EditGroupModal({
  group,
  onClose,
  onSaved,
}: {
  group: MemberGroupDto;
  onClose: () => void;
  onSaved: (g: MemberGroupDto) => void;
}) {
  const [name, setName] = useState(group.name);
  const [notes, setNotes] = useState(group.notes ?? "");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function save() {
    setSaving(true);
    setError(null);
    try {
      onSaved(await memberGroupUpdate(group.id, { name: name.trim(), notes: notes.trim() || null }));
    } catch (e: any) {
      setError(e?.message || "Could not save");
    } finally {
      setSaving(false);
    }
  }

  return (
    <ModalShell
      title="Edit group"
      onClose={onClose}
      width={440}
      footer={
        <>
          <button className="button ghost" onClick={onClose} disabled={saving} style={{ fontSize: 13, padding: "8px 16px" }}>
            Cancel
          </button>
          <button className="button" onClick={save} disabled={saving || !name.trim()} style={{ fontSize: 13, padding: "8px 18px", fontWeight: 600 }}>
            {saving ? "Saving..." : "Save"}
          </button>
        </>
      }
    >
      {error && <ErrorBanner>{error}</ErrorBanner>}
      <div>
        <label className="label">Group name</label>
        <input className="input" value={name} onChange={(e) => setName(e.target.value)} />
      </div>
      <div>
        <label className="label">Notes</label>
        <input className="input" value={notes} onChange={(e) => setNotes(e.target.value)} />
      </div>
    </ModalShell>
  );
}

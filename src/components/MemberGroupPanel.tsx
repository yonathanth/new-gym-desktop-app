import { useEffect, useState } from "react";
import { memberGroupForMember, type MemberGroupDto } from "../api/tauri";

const LABEL: React.CSSProperties = { fontSize: 11, color: "var(--c-94a3b8)" };

/**
 * The group this member started a group plan with, and who else is in it.
 * Renders nothing for someone not in a group.
 */
export default function MemberGroupPanel({ memberId }: { memberId: number }) {
  const [group, setGroup] = useState<MemberGroupDto | null>(null);

  useEffect(() => {
    let alive = true;
    memberGroupForMember(memberId)
      .then((g) => alive && setGroup(g))
      .catch(() => alive && setGroup(null));
    return () => {
      alive = false;
    };
  }, [memberId]);

  if (!group) return null;
  const others = group.members.filter((m) => m.member_id !== memberId);

  return (
    <div style={{ marginTop: 4 }}>
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
        <span style={{ ...LABEL, textTransform: "uppercase", letterSpacing: "0.05em" }}>Group</span>
        <button
          type="button"
          className="button ghost"
          style={{ fontSize: 11, padding: "3px 9px" }}
          onClick={() =>
            window.dispatchEvent(
              new CustomEvent("app:navigate", { detail: { route: "groups", params: { groupId: group.id } } })
            )
          }
        >
          Open group
        </button>
      </div>
      <div style={{ fontSize: 13.5, fontWeight: 600, color: "var(--c-ffffff)", marginTop: 4 }}>
        {group.name}
        {group.service_name && (
          <span style={{ fontWeight: 400, color: "var(--c-94a3b8)", fontSize: 12 }}> · {group.service_name}</span>
        )}
      </div>
      {others.length > 0 && (
        <div style={{ display: "flex", flexWrap: "wrap", gap: 6, marginTop: 6 }}>
          {others.map((m) => (
            <button
              key={m.member_id}
              type="button"
              className="button ghost"
              title={`${m.full_name} (#${m.member_id}) · ${m.status}`}
              onClick={() =>
                window.dispatchEvent(
                  new CustomEvent("app:navigate", { detail: { route: "member_detail", id: m.member_id } })
                )
              }
              style={{ fontSize: 12, padding: "3px 9px" }}
            >
              {m.full_name}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

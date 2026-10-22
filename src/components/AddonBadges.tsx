import { useEffect, useState } from "react";
import { memberAddonBadges, type MemberAddonBadgeDto } from "../api/tauri";
import { formatDate } from "../utils/date";

/**
 * Add-on subscriptions per member, for a list of rows on screen.
 *
 * One query for all the ids, re-run only when the set of ids changes (not on every
 * render), and again when a page announces a change with `members:refresh`.
 */
export function useMemberAddonBadges(memberIds: number[]): Map<number, MemberAddonBadgeDto[]> {
  const [byMember, setByMember] = useState<Map<number, MemberAddonBadgeDto[]>>(new Map());
  const key = [...new Set(memberIds)].sort((a, b) => a - b).join(",");
  const [tick, setTick] = useState(0);

  useEffect(() => {
    const bump = () => setTick((t) => t + 1);
    window.addEventListener("members:refresh", bump);
    return () => window.removeEventListener("members:refresh", bump);
  }, []);

  useEffect(() => {
    const ids = key ? key.split(",").map(Number) : [];
    if (ids.length === 0) {
      setByMember(new Map());
      return;
    }
    let cancelled = false;
    memberAddonBadges(ids)
      .then((rows) => {
        if (cancelled) return;
        const map = new Map<number, MemberAddonBadgeDto[]>();
        for (const r of rows) {
          const list = map.get(r.member_id) ?? [];
          list.push(r);
          map.set(r.member_id, list);
        }
        setByMember(map);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [key, tick]);

  return byMember;
}

/** Colour and label for an add-on subscription's state. */
const ADDON_STATUS: Record<string, { color: string; label: string }> = {
  active: { color: "var(--c-4ade80)", label: "Active" },
  frozen: { color: "var(--c-93c5fd)", label: "Frozen" },
  expired: { color: "var(--c-f87171)", label: "Expired" },
  canceled: { color: "var(--c-64748b)", label: "Canceled" },
};

/**
 * A member's add-ons as compact pills: the add-on's colour, its name, and a status
 * dot. Live ones first; at most three shown, the rest counted. Details on hover.
 */
export default function AddonBadges({
  list,
  calendar,
  emptyText = "—",
  max = 3,
}: {
  list: MemberAddonBadgeDto[];
  calendar: Parameters<typeof formatDate>[1];
  /** What to show with no add-ons; null shows nothing. */
  emptyText?: string | null;
  /** Pills shown before the rest are counted as "+N". */
  max?: number;
}) {
  if (list.length === 0) {
    return emptyText == null ? null : <span style={{ color: "var(--c-475569)", fontSize: 12 }}>{emptyText}</span>;
  }
  const rank = (st: string) => (st === "active" ? 0 : st === "frozen" ? 1 : st === "expired" ? 2 : 3);
  const sorted = [...list].sort((a, b) => rank(a.status) - rank(b.status));
  const shown = sorted.slice(0, max);
  const hidden = sorted.slice(max);
  return (
    <div style={{ display: "flex", flexWrap: "wrap", gap: 4 }}>
      {shown.map((a, i) => {
        const st = ADDON_STATUS[a.status] ?? { color: "var(--c-94a3b8)", label: a.status };
        const faded = a.status === "expired" || a.status === "canceled";
        return (
          <span
            key={i}
            title={`${a.service_name}${a.variant_name ? ` · ${a.variant_name}` : ""} — ${st.label}${
              a.status === "canceled" ? "" : `, ${a.status === "expired" ? "ended" : "until"} ${formatDate(a.end_date, calendar)}`
            }`}
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: 5,
              maxWidth: 140,
              padding: "2px 8px 2px 6px",
              borderRadius: 999,
              fontSize: 11,
              fontWeight: 600,
              color: faded ? "var(--c-94a3b8)" : "var(--c-e2e8f0)",
              background: "rgba(var(--rgb-ov), 0.04)",
              border: `1px solid ${faded ? "var(--c-27272e)" : "rgba(var(--rgb-ov), 0.12)"}`,
              opacity: a.status === "canceled" ? 0.6 : 1,
            }}
          >
            <span
              style={{
                width: 7,
                height: 7,
                borderRadius: "50%",
                flexShrink: 0,
                background: st.color,
                boxShadow: a.status === "active" ? `0 0 6px color-mix(in srgb, ${st.color} 53%, transparent)` : "none",
              }}
            />
            <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{a.service_name}</span>
          </span>
        );
      })}
      {hidden.length > 0 && (
        <span
          title={hidden.map((a) => `${a.service_name} — ${ADDON_STATUS[a.status]?.label ?? a.status}`).join("\n")}
          style={{ fontSize: 11, color: "var(--c-94a3b8)", padding: "2px 4px" }}
        >
          +{hidden.length}
        </span>
      )}
    </div>
  );
}

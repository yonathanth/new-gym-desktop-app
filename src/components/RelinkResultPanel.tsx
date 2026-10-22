import { useState } from "react";
import type { RelinkItem, RelinkResult } from "../api/tauri";

const CARD: React.CSSProperties = {
  background: "var(--c-141417)",
  border: "1px solid var(--c-27272e)",
  borderRadius: 10,
  padding: 16,
};

function who(i: RelinkItem): string {
  const device = `Device user ${i.device_pin}${i.device_name ? ` "${i.device_name}"` : ""}`;
  if (!i.subject_type || i.subject_id == null) return device;
  const app = `${i.subject_type === "staff" ? "staff" : "member"} #${i.subject_id}${i.app_name ? ` "${i.app_name}"` : ""}`;
  return `${device} → ${app}`;
}

/** What one press of Relink all did, with the people it left for a human. */
export default function RelinkResultPanel({ result, onClose }: { result: RelinkResult; onClose: () => void }) {
  const groups: Array<{ key: string; title: string; hint: string; items: RelinkItem[]; color: string }> = [
    {
      key: "mismatch",
      title: "Names don't match",
      hint: "The ID belongs to someone with a different name. Check them and link by hand if right.",
      items: result.name_mismatch,
      color: "var(--c-fbbf24)",
    },
    {
      key: "elsewhere",
      title: "Already linked to another device user",
      hint: "Left as they are.",
      items: result.already_linked_elsewhere,
      color: "var(--c-94a3b8)",
    },
    {
      key: "none",
      title: "No matching member or staff",
      hint: "Probably added directly at the terminal. Link by hand from 'Only on terminal'.",
      items: result.no_record,
      color: "var(--c-94a3b8)",
    },
    {
      key: "linked",
      title: "Linked",
      hint: "",
      items: result.linked,
      color: "var(--c-4ade80)",
    },
  ];
  const [open, setOpen] = useState<string | null>(result.name_mismatch.length > 0 ? "mismatch" : null);
  const nothing =
    result.linked.length + result.name_mismatch.length + result.no_record.length + result.already_linked_elsewhere.length ===
    0;

  return (
    <div style={{ ...CARD, display: "grid", gap: 10 }}>
      <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
        <strong style={{ fontSize: 14, color: "var(--c-ffffff)" }}>Relink all</strong>
        <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
          Nothing was sent to the terminal.
        </span>
        <button type="button" className="button ghost" onClick={onClose} style={{ marginLeft: "auto", fontSize: 11, padding: "3px 9px" }}>
          Close
        </button>
      </div>
      {nothing ? (
        <div style={{ fontSize: 13, color: "var(--c-cbd5e1)" }}>
          {result.roster_size === 0
            ? "The terminal hasn't sent its list of users yet. Press 'Read terminal again', wait for it to finish, then try again."
            : "Nothing to link. Everyone on the terminal is already linked."}
        </div>
      ) : (
        <div style={{ fontSize: 13, color: "var(--c-e2e8f0)" }}>
          Linked <strong>{result.linked.length}</strong>
          {" · "}
          {result.name_mismatch.length} name{result.name_mismatch.length === 1 ? "" : "s"} don't match
          {" · "}
          {result.no_record.length} without a matching record
          {result.already_linked_elsewhere.length > 0 && ` · ${result.already_linked_elsewhere.length} already linked elsewhere`}
        </div>
      )}
      {groups
        .filter((g) => g.items.length > 0)
        .map((g) => (
          <div key={g.key}>
            <button
              type="button"
              onClick={() => setOpen(open === g.key ? null : g.key)}
              style={{ background: "none", border: "none", padding: 0, cursor: "pointer", color: g.color, fontSize: 12.5, fontWeight: 600 }}
            >
              {open === g.key ? "▾" : "▸"} {g.title} ({g.items.length})
            </button>
            {open === g.key && (
              <div style={{ marginTop: 6, display: "grid", gap: 4 }}>
                {g.hint && <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)" }}>{g.hint}</div>}
                {g.items.map((i) => (
                  <div key={`${g.key}-${i.device_pin}`} style={{ fontSize: 12.5, color: "var(--c-cbd5e1)" }}>
                    {who(i)}
                  </div>
                ))}
              </div>
            )}
          </div>
        ))}
    </div>
  );
}

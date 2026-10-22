import { useEffect, useState } from "react";
import {
  memberLinkRelation,
  memberRelations,
  membersOnPhone,
  type MemberOnPhoneDto,
} from "../api/tauri";

/**
 * The relation each candidate has *to the member being saved*. `memberLinkRelation(
 * memberId, otherId, r)` records "other is the r of member", which is exactly how the
 * chips read ("Abebe is Sara's parent").
 */
const CHOICES: Array<{ key: string; label: string; noun: string }> = [
  { key: "parent", label: "Parent", noun: "parent" },
  { key: "child", label: "Child", noun: "child" },
  { key: "spouse", label: "Spouse", noun: "spouse" },
  { key: "sibling", label: "Sibling", noun: "sibling" },
  { key: "guardian", label: "Guardian", noun: "guardian" },
  { key: "dependent", label: "Dependent", noun: "dependent" },
  { key: "other", label: "Other", noun: "relative" },
];

function initials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  return ((parts[0]?.[0] ?? "") + (parts[1]?.[0] ?? "")).toUpperCase() || "?";
}

function firstName(name: string): string {
  return name.trim().split(/\s+/)[0] || name;
}

/**
 * Asks how a member relates to the others already on their phone number.
 *
 * Shown right after a save, while the person is still at the desk and knows who the
 * number belongs to. Every candidate defaults to "not related": a shared number is a
 * hint, not proof, so nothing is linked unless someone picks it. Renders nothing and
 * finishes straight away when there is nobody new to ask about.
 */
export default function LinkRelativesModal({
  memberId,
  memberName,
  phoneNumber,
  onDone,
}: {
  memberId: number;
  memberName: string;
  phoneNumber: string;
  onDone: () => void;
}) {
  const [candidates, setCandidates] = useState<MemberOnPhoneDto[] | null>(null);
  const [picked, setPicked] = useState<Record<number, string | null>>({});
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const [onPhone, linked] = await Promise.all([
          membersOnPhone(phoneNumber.trim(), memberId),
          memberRelations(memberId),
        ]);
        if (cancelled) return;
        // Already linked people were answered before; asking again is just noise.
        const known = new Set(linked.map((r) => r.member_id));
        const fresh = onPhone.filter((c) => !known.has(c.id));
        if (fresh.length === 0) {
          onDone();
          return;
        }
        setCandidates(fresh);
      } catch {
        // Linking is optional; never block finishing the save on it.
        if (!cancelled) onDone();
      }
    })();
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [memberId, phoneNumber]);

  if (!candidates) return null;

  const chosen = Object.entries(picked).filter(([, r]) => r) as Array<[string, string]>;

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      for (const [otherId, relation] of chosen) {
        await memberLinkRelation(memberId, Number(otherId), relation);
      }
      onDone();
    } catch (e) {
      setError(String(e));
      setSaving(false);
    }
  };

  const me = firstName(memberName);

  return (
    <div className="modal-backdrop">
      <div
        className="modal"
        onClick={(e) => e.stopPropagation()}
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 14,
          padding: 0,
          maxWidth: 480,
          width: "100%",
          maxHeight: "90vh",
          display: "flex",
          flexDirection: "column",
          boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.7 * var(--shade-k)))",
          overflow: "hidden",
        }}
      >
        {/* Header */}
        <div style={{ padding: "22px 24px 14px", display: "flex", gap: 14, alignItems: "flex-start" }}>
          <div
            style={{
              width: 40,
              height: 40,
              borderRadius: 12,
              flexShrink: 0,
              display: "grid",
              placeItems: "center",
              background: "rgba(var(--rgb-silver), 0.07)",
              border: "1px solid rgba(var(--rgb-silver), 0.18)",
              color: "var(--c-e2e8f0)",
            }}
          >
            <PeopleIcon />
          </div>
          <div style={{ display: "grid", gap: 4 }}>
            <h3 style={{ margin: 0, fontSize: 16.5, fontWeight: 700, color: "var(--c-ffffff)" }}>
              Shared phone number
            </h3>
            <p style={{ margin: 0, fontSize: 12.5, color: "var(--c-94a3b8)", lineHeight: 1.55 }}>
              <span style={{ fontFamily: "monospace", color: "var(--c-e2e8f0)" }}>{phoneNumber}</span> is also
              used by {candidates.length === 1 ? "someone else" : `${candidates.length} other members`}.
              Are they related to {me}?
            </p>
          </div>
        </div>

        {/* Candidates */}
        <div style={{ padding: "4px 24px 8px", overflowY: "auto", display: "grid", gap: 10 }}>
          {candidates.map((c) => {
            const relation = picked[c.id] ?? null;
            const choice = CHOICES.find((x) => x.key === relation);
            return (
              <div
                key={c.id}
                style={{
                  borderRadius: 12,
                  padding: 14,
                  background: "var(--c-0c0c0e)",
                  border: `1px solid ${relation ? "rgba(var(--rgb-silver), 0.28)" : "var(--c-27272e)"}`,
                  display: "grid",
                  gap: 12,
                  transition: "border-color 140ms ease",
                }}
              >
                <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
                  <div
                    style={{
                      width: 36,
                      height: 36,
                      borderRadius: "50%",
                      display: "grid",
                      placeItems: "center",
                      fontSize: 12.5,
                      fontWeight: 700,
                      color: "var(--c-09090b)",
                      background: "var(--c-e2e8f0)",
                      flexShrink: 0,
                    }}
                  >
                    {initials(c.full_name)}
                  </div>
                  <div style={{ display: "grid", gap: 2, minWidth: 0 }}>
                    <span style={{ fontSize: 14, fontWeight: 600, color: "var(--c-ffffff)" }}>{c.full_name}</span>
                    <span style={{ fontSize: 11.5, color: relation ? "var(--c-e2e8f0)" : "var(--c-64748b)" }}>
                      {choice
                        ? `${firstName(c.full_name)} is ${me}'s ${choice.noun}`
                        : `Member #${c.id} · ${c.status}`}
                    </span>
                  </div>
                </div>

                <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
                  {CHOICES.map((x) => {
                    const active = relation === x.key;
                    return (
                      <button
                        key={x.key}
                        type="button"
                        onClick={() => setPicked((p) => ({ ...p, [c.id]: active ? null : x.key }))}
                        style={{
                          fontSize: 12,
                          fontWeight: 600,
                          padding: "5px 11px",
                          borderRadius: 999,
                          cursor: "pointer",
                          border: `1px solid ${active ? "var(--c-e2e8f0)" : "var(--c-2e2e36)"}`,
                          background: active ? "var(--c-e2e8f0)" : "transparent",
                          color: active ? "var(--c-09090b)" : "var(--c-cbd5e1)",
                          transition: "all 120ms ease",
                        }}
                      >
                        {x.label}
                      </button>
                    );
                  })}
                </div>
              </div>
            );
          })}
        </div>

        {error && <div style={{ padding: "0 24px", fontSize: 12, color: "var(--c-fca5a5)" }}>{error}</div>}

        {/* Footer */}
        <div
          style={{
            padding: "14px 24px 20px",
            display: "flex",
            alignItems: "center",
            gap: 10,
            borderTop: "1px solid var(--c-1f1f26)",
            marginTop: 8,
          }}
        >
          <span style={{ fontSize: 11.5, color: "var(--c-64748b)", flex: 1 }}>
            Leave anyone unselected if they are not related.
          </span>
          <button type="button" className="button ghost" onClick={onDone} disabled={saving} style={{ fontSize: 13 }}>
            {chosen.length ? "Skip" : "Not related"}
          </button>
          <button
            type="button"
            className="button"
            onClick={save}
            disabled={saving || chosen.length === 0}
            style={{ fontSize: 13, fontWeight: 600 }}
          >
            {saving ? "Saving…" : chosen.length > 1 ? `Link ${chosen.length}` : "Link"}
          </button>
        </div>
      </div>
    </div>
  );
}

function PeopleIcon() {
  return (
    <svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
      <path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" />
      <circle cx="9" cy="7" r="4" />
      <path d="M22 21v-2a4 4 0 0 0-3-3.87" />
      <path d="M16 3.13a4 4 0 0 1 0 7.75" />
    </svg>
  );
}

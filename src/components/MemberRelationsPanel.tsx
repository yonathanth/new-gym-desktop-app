import { useCallback, useEffect, useMemo, useState } from "react";
import {
  memberRelations,
  memberUnlinkRelation,
  membersOnPhone,
  type MemberRelationDto,
  type MemberOnPhoneDto,
} from "../api/tauri";
import LinkRelativesModal from "./LinkRelativesModal";

const LABEL: React.CSSProperties = { fontSize: 11, color: "var(--c-94a3b8)" };

/** How the related member stands to this one, as a person would say it. */
const RELATION_LABEL: Record<string, string> = {
  parent: "Parent",
  child: "Child",
  guardian: "Guardian",
  dependent: "Dependent",
  spouse: "Spouse",
  sibling: "Sibling",
  other: "Relative",
};

function initials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  return ((parts[0]?.[0] ?? "") + (parts[1]?.[0] ?? "")).toUpperCase() || "?";
}

/**
 * Who this member belongs with.
 *
 * Phone numbers are no longer unique, so a shared one is the usual sign that two
 * members are family — but only a sign. The connection is recorded deliberately
 * rather than inferred, because people change numbers and an office line can be
 * shared by strangers. Anyone on the same number who is not linked yet is offered
 * through the same modal the member form uses.
 */
export default function MemberRelationsPanel({
  memberId,
  memberName,
  phoneNumber,
}: {
  memberId: number;
  memberName: string;
  phoneNumber: string;
}) {
  const [relations, setRelations] = useState<MemberRelationDto[]>([]);
  const [sharing, setSharing] = useState<MemberOnPhoneDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [busyId, setBusyId] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [linking, setLinking] = useState(false);

  const load = useCallback(async () => {
    try {
      const [rels, onPhone] = await Promise.all([
        memberRelations(memberId),
        phoneNumber.trim() ? membersOnPhone(phoneNumber.trim(), memberId) : Promise.resolve([]),
      ]);
      setRelations(rels);
      setSharing(onPhone);
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [memberId, phoneNumber]);

  useEffect(() => {
    load();
  }, [load]);

  // Someone already linked is not a candidate to link again.
  const unlinkedCount = useMemo(() => {
    const linked = new Set(relations.map((r) => r.member_id));
    return sharing.filter((s) => !linked.has(s.id)).length;
  }, [sharing, relations]);

  const unlink = async (relatedId: number) => {
    setBusyId(relatedId);
    setError(null);
    try {
      await memberUnlinkRelation(memberId, relatedId);
      await load();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusyId(null);
    }
  };

  if (loading) return null;
  if (relations.length === 0 && unlinkedCount === 0) return null;

  return (
    <div style={{ display: "grid", gap: 10 }}>
      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <span
          style={{
            fontSize: 11,
            color: "var(--c-94a3b8)",
            textTransform: "uppercase",
            letterSpacing: "0.05em",
          }}
        >
          Family &amp; relations
        </span>
        {unlinkedCount > 0 && (
          <button
            type="button"
            className="button ghost"
            onClick={() => setLinking(true)}
            style={{ marginLeft: "auto", fontSize: 11.5, padding: "4px 10px" }}
          >
            + Link
          </button>
        )}
      </div>

      {error && <div style={{ fontSize: 12, color: "var(--c-fca5a5)" }}>{error}</div>}

      {relations.length > 0 && (
        <div style={{ display: "flex", flexWrap: "wrap", gap: 8 }}>
          {relations.map((r) => (
            <div
              key={r.member_id}
              style={{
                display: "flex",
                alignItems: "center",
                gap: 8,
                padding: "5px 6px 5px 5px",
                borderRadius: 999,
                background: "var(--c-0c0c0e)",
                border: "1px solid var(--c-27272e)",
              }}
            >
              <span
                style={{
                  width: 24,
                  height: 24,
                  borderRadius: "50%",
                  display: "grid",
                  placeItems: "center",
                  fontSize: 10,
                  fontWeight: 700,
                  color: "var(--c-09090b)",
                  background: "var(--c-e2e8f0)",
                }}
              >
                {initials(r.full_name)}
              </span>
              <button
                type="button"
                onClick={() =>
                  window.dispatchEvent(
                    new CustomEvent("app:navigate", { detail: { route: "member_detail", id: r.member_id } })
                  )
                }
                title="Open profile"
                style={{
                  background: "none",
                  border: "none",
                  padding: 0,
                  cursor: "pointer",
                  display: "grid",
                  textAlign: "left",
                }}
              >
                <span style={{ fontSize: 12.5, fontWeight: 600, color: "var(--c-ffffff)", lineHeight: 1.2 }}>
                  {r.full_name}
                </span>
                <span style={{ ...LABEL, lineHeight: 1.2 }}>{RELATION_LABEL[r.relation] ?? r.relation}</span>
              </button>
              <button
                type="button"
                onClick={() => unlink(r.member_id)}
                disabled={busyId === r.member_id}
                title="Remove link"
                style={{
                  width: 22,
                  height: 22,
                  borderRadius: "50%",
                  border: "none",
                  background: "transparent",
                  color: "var(--c-64748b)",
                  cursor: "pointer",
                  fontSize: 14,
                  lineHeight: 1,
                }}
              >
                ×
              </button>
            </div>
          ))}
        </div>
      )}

      {unlinkedCount > 0 && (
        <div style={{ ...LABEL, lineHeight: 1.5 }}>
          {unlinkedCount === 1 ? "1 other member shares" : `${unlinkedCount} other members share`} this
          phone number.
        </div>
      )}

      {linking && (
        <LinkRelativesModal
          memberId={memberId}
          memberName={memberName}
          phoneNumber={phoneNumber}
          onDone={() => {
            setLinking(false);
            load();
          }}
        />
      )}
    </div>
  );
}

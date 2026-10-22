import { useState } from "react";
import { memberGetById, type MemberDto } from "../api/tauri";
import MemberModal from "./MemberModal";

/**
 * Opens the ordinary member form for one person, so everything the desk takes at a
 * normal registration (bio data, fingerprint, door enrollment, add-ons) can be taken
 * for someone who came in with a group.
 */
export default function ManageMemberButton({
  memberId,
  onSaved,
  style,
}: {
  memberId: number;
  onSaved?: (m: MemberDto) => void;
  style?: React.CSSProperties;
}) {
  const [member, setMember] = useState<MemberDto | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function open() {
    setLoading(true);
    setError(null);
    try {
      setMember(await memberGetById(memberId));
    } catch (e: any) {
      setError(e?.message || "Could not open member");
    } finally {
      setLoading(false);
    }
  }

  return (
    <>
      <button
        type="button"
        className="button ghost"
        onClick={open}
        disabled={loading}
        title={error ?? "Open this member's details: bio data, fingerprint, door access, add-ons"}
        style={{ fontSize: 11.5, padding: "3px 8px", ...style }}
      >
        {loading ? "Opening..." : "Manage"}
      </button>
      {member && (
        <MemberModal
          open={true}
          initial={member}
          onClose={() => setMember(null)}
          onSaved={(m) => {
            onSaved?.(m);
          }}
        />
      )}
    </>
  );
}

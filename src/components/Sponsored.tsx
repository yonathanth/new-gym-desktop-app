import type { CSSProperties } from "react";

/** The marker on a sponsored plan, add-on or drop-in wherever it is listed. */
export function SponsoredBadge({ style }: { style?: CSSProperties }) {
  return (
    <span
      title="Sponsored: only an admin, or an account allowed to, can put someone on it"
      style={{
        display: "inline-flex",
        alignItems: "center",
        gap: 4,
        fontSize: 10.5,
        fontWeight: 700,
        letterSpacing: "0.04em",
        textTransform: "uppercase",
        color: "var(--c-fbbf24)",
        background: "rgba(251, 191, 36, 0.12)",
        border: "1px solid rgba(251, 191, 36, 0.35)",
        borderRadius: 999,
        padding: "2px 8px",
        whiteSpace: "nowrap",
        ...style,
      }}
    >
      ★ Sponsored
    </span>
  );
}

/** The "Sponsored" switch in the plan, add-on and drop-in forms. */
export function SponsoredToggle({
  checked,
  onChange,
  noun,
}: {
  checked: boolean;
  onChange: (on: boolean) => void;
  noun: string;
}) {
  return (
    <div
      style={{
        marginTop: 14,
        padding: 12,
        border: `1px solid ${checked ? "rgba(251, 191, 36, 0.45)" : "var(--c-27272e)"}`,
        background: checked ? "rgba(251, 191, 36, 0.05)" : undefined,
        borderRadius: 8,
      }}
    >
      <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 13, color: "var(--c-e2e8f0)", cursor: "pointer" }}>
        <input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} />
        Sponsored
        {checked && <SponsoredBadge style={{ marginLeft: 4 }} />}
      </label>
      <div style={{ fontSize: 12, color: "var(--c-94a3b8)", marginTop: 4 }}>
        Highlighted in the lists. Only an admin, or an account given the permission, can put someone on this {noun}.
      </div>
    </div>
  );
}

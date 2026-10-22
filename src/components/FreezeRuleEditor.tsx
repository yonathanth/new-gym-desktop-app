import type { FreezeRule } from "../api/tauri";

/**
 * Freeze limits for a membership plan or add-on: the shortest a freeze should be,
 * total days, number of freezes, and how the two totals combine. Empty fields mean
 * no limit. Used by the plan and add-on forms, which save it after the item itself.
 */
export default function FreezeRuleEditor({
  value,
  onChange,
}: {
  value: FreezeRule;
  onChange: (rule: FreezeRule) => void;
}) {
  const both = value.max_days != null && value.max_count != null;
  // Allowed, since the rule is advisory, but almost certainly a typo.
  const minOverMax = value.min_days != null && value.max_days != null && value.min_days > value.max_days;
  const num = (s: string) => {
    const n = parseInt(s, 10);
    return Number.isFinite(n) && n > 0 ? n : null;
  };

  return (
    <div style={{ background: "var(--c-1b1b22)", padding: "12px 14px", borderRadius: 8, border: "1px solid var(--c-27272e)", display: "grid", gap: 10 }}>
      <div>
        <div style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>Freeze rule</div>
        <div style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
          Per subscription period. Leave empty for no limit. Staff are warned when a freeze falls outside it, not stopped.
        </div>
      </div>
      <div style={{ display: "grid", gridTemplateColumns: "repeat(3, 1fr)", gap: 10 }}>
        <label style={{ display: "grid", gap: 4, fontSize: 11.5, color: "var(--c-cbd5e1)" }}>
          Min days per freeze
          <input
            className="input"
            type="number"
            min="1"
            value={value.min_days ?? ""}
            onChange={(e) => onChange({ ...value, min_days: num(e.target.value) })}
            placeholder="No minimum"
            style={{ fontSize: 13 }}
          />
        </label>
        <label style={{ display: "grid", gap: 4, fontSize: 11.5, color: "var(--c-cbd5e1)" }}>
          Max total days
          <input
            className="input"
            type="number"
            min="1"
            value={value.max_days ?? ""}
            onChange={(e) => onChange({ ...value, max_days: num(e.target.value) })}
            placeholder="No limit"
            style={{ fontSize: 13 }}
          />
        </label>
        <label style={{ display: "grid", gap: 4, fontSize: 11.5, color: "var(--c-cbd5e1)" }}>
          Max number of freezes
          <input
            className="input"
            type="number"
            min="1"
            value={value.max_count ?? ""}
            onChange={(e) => onChange({ ...value, max_count: num(e.target.value) })}
            placeholder="No limit"
            style={{ fontSize: 13 }}
          />
        </label>
      </div>
      {minOverMax && (
        <div style={{ fontSize: 11.5, color: "var(--c-fbbf24)" }}>
          The minimum for one freeze is more than the total allowed per period, so every freeze would be flagged.
        </div>
      )}
      {both && (
        <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center" }}>
          <span style={{ fontSize: 11.5, color: "var(--c-94a3b8)" }}>For the totals, warn when</span>
          {[
            { key: "any", label: "either limit is passed" },
            { key: "all", label: "both are passed" },
          ].map((o) => {
            const on = (value.mode === "all" ? "all" : "any") === o.key;
            return (
              <button
                key={o.key}
                type="button"
                onClick={() => onChange({ ...value, mode: o.key })}
                style={{
                  fontSize: 11.5,
                  fontWeight: 600,
                  padding: "4px 10px",
                  borderRadius: 999,
                  cursor: "pointer",
                  border: `1px solid ${on ? "var(--c-e2e8f0)" : "var(--c-2e2e36)"}`,
                  background: on ? "var(--c-e2e8f0)" : "transparent",
                  color: on ? "var(--c-09090b)" : "var(--c-cbd5e1)",
                }}
              >
                {o.label}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}

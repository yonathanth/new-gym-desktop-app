/** Colors offered for plans, add-ons and drop-ins. */
const PLAN_COLORS = [
  "#38bdf8", // sky
  "#818cf8", // indigo
  "#c084fc", // purple
  "#f472b6", // pink
  "#4ade80", // green
  "#fbbf24", // amber
  "#fb923c", // orange
  "#f87171", // red
];

/**
 * An optional color: "None" or one of the swatches. Shown on attendance and check-in
 * when "Show plan colors" is on in Settings.
 */
export default function ColorPicker({
  label = "Color (optional)",
  value,
  onChange,
}: {
  label?: string;
  value: string | null | undefined;
  onChange: (color: string) => void;
}) {
  const current = value ?? "";
  const swatch = (selected: boolean): React.CSSProperties => ({
    width: 24,
    height: 24,
    borderRadius: "50%",
    padding: 0,
    cursor: "pointer",
    border: selected ? "2px solid var(--c-ffffff)" : "2px solid transparent",
    transform: selected ? "scale(1.15)" : "scale(1)",
    transition: "transform 100ms ease",
  });
  return (
    <div>
      <span style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
        {label}
      </span>
      <div role="radiogroup" aria-label={label} style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
        <button
          type="button"
          role="radio"
          aria-checked={current === ""}
          onClick={() => onChange("")}
          title="No color"
          style={{
            ...swatch(current === ""),
            width: "auto",
            borderRadius: 12,
            padding: "0 10px",
            fontSize: 11.5,
            color: "var(--c-cbd5e1)",
            background: "var(--c-0c0c0e)",
            borderColor: current === "" ? "var(--c-ffffff)" : "var(--c-27272e)",
          }}
        >
          None
        </button>
        {PLAN_COLORS.map((c) => (
          <button
            key={c}
            type="button"
            role="radio"
            aria-checked={current.toLowerCase() === c}
            aria-label={c}
            title={c}
            onClick={() => onChange(c)}
            style={{ ...swatch(current.toLowerCase() === c), background: c }}
          />
        ))}
      </div>
    </div>
  );
}

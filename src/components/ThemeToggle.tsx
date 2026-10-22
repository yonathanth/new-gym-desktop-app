import { useState } from "react";
import { useTheme } from "../utils/theme";

export function SunIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="12" cy="12" r="4" />
      <path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M4.93 19.07l1.41-1.41M17.66 6.34l1.41-1.41" />
    </svg>
  );
}

export function MoonIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z" />
    </svg>
  );
}

/** Stand-alone light/dark switch, for screens outside the main layout (sign-in). */
export default function ThemeToggle({ style }: { style?: React.CSSProperties }) {
  const [theme, setTheme] = useTheme();
  const [hovered, setHovered] = useState(false);
  const label = theme === "dark" ? "Switch to light mode" : "Switch to dark mode";
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      style={{
        width: 36,
        height: 36,
        borderRadius: 8,
        display: "grid",
        placeItems: "center",
        cursor: "pointer",
        background: hovered ? "rgba(var(--rgb-ov), 0.08)" : "var(--c-141417)",
        border: `1px solid ${hovered ? "rgba(var(--rgb-ov), 0.2)" : "var(--c-27272e)"}`,
        color: hovered ? "var(--c-ffffff)" : "var(--c-94a3b8)",
        transition: "all 140ms ease",
        ...style,
      }}
    >
      {theme === "dark" ? <SunIcon /> : <MoonIcon />}
    </button>
  );
}

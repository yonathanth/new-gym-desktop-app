import { useMemo } from "react";
import { useCalendar } from "../CalendarContext";
import { useFinanceStartDate } from "../hooks/useFinanceStartDate";
import { formatDate } from "../utils/date";

/**
 * "Showing finances from 1 Oct 2026" on screens that leave out records before the
 * start date set in Settings; nothing when no date is set.
 */
export default function FinanceFromTag({ style }: { style?: React.CSSProperties }) {
  const date = useFinanceStartDate();
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);
  if (!date) return null;
  return (
    <span
      title="Records before this date are left out. Change it in Settings → Finance."
      style={{
        display: "inline-flex",
        alignItems: "center",
        gap: 6,
        fontSize: 12,
        fontWeight: 600,
        color: "var(--c-fbbf24)",
        background: "rgba(251, 191, 36, 0.1)",
        border: "1px solid rgba(251, 191, 36, 0.3)",
        borderRadius: 999,
        padding: "3px 10px",
        whiteSpace: "nowrap",
        ...style,
      }}
    >
      Showing finances from {formatDate(`${date}T12:00:00`, calendar)}
    </span>
  );
}

import {
  ethiopianMonthDays,
  ethiopianToGregorianParts,
  gregorianToEthiopianParts,
  parseInputToISO,
} from "./date";

export type RangePreset =
  | "all"
  | "today"
  | "yesterday"
  | "last7"
  | "last30"
  | "thisMonth"
  | "lastMonth"
  | "thisYear"
  | "custom";

export const RANGE_PRESETS: { id: RangePreset; label: string }[] = [
  { id: "all", label: "All time" },
  { id: "today", label: "Today" },
  { id: "yesterday", label: "Yesterday" },
  { id: "last7", label: "Last 7 days" },
  { id: "last30", label: "Last 30 days" },
  { id: "thisMonth", label: "This month" },
  { id: "lastMonth", label: "Last month" },
  { id: "thisYear", label: "This year" },
  { id: "custom", label: "Custom" },
];

export interface ResolvedRange {
  /** Inclusive bounds as ISO timestamps, or undefined for an open end. */
  from?: string;
  to?: string;
}

const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate(), 0, 0, 0, 0);
const endOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate(), 23, 59, 59, 999);
const addDays = (d: Date, n: number) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n);
const fromParts = (p: { year: number; month: number; day: number }) => new Date(p.year, p.month - 1, p.day);

/** The first and last day of a month, `offset` months from this one, in the gym's calendar. */
function monthBounds(offset: number, calendar: "gc" | "et", today: Date): [Date, Date] {
  if (calendar === "gc") {
    return [
      new Date(today.getFullYear(), today.getMonth() + offset, 1),
      new Date(today.getFullYear(), today.getMonth() + offset + 1, 0),
    ];
  }
  // The Ethiopian year has 13 months: twelve of 30 days and Pagume.
  const et = gregorianToEthiopianParts(today);
  const index = et.year * 13 + (et.month - 1) + offset;
  const year = Math.floor(index / 13);
  const month = (index % 13) + 1;
  const first = fromParts(ethiopianToGregorianParts(year, month, 1));
  const last = fromParts(ethiopianToGregorianParts(year, month, ethiopianMonthDays(year, month)));
  return [first, last];
}

function yearStart(calendar: "gc" | "et", today: Date): Date {
  if (calendar === "gc") return new Date(today.getFullYear(), 0, 1);
  const et = gregorianToEthiopianParts(today);
  return fromParts(ethiopianToGregorianParts(et.year, 1, 1));
}

/**
 * A preset or custom range as timestamps, using whole local days and the gym's
 * calendar for months and years. Custom dates are typed in that calendar; either end
 * may be left empty.
 */
export function resolveRange(
  preset: RangePreset,
  calendar: "gc" | "et",
  custom: { from: string; to: string } = { from: "", to: "" },
  today: Date = new Date()
): ResolvedRange {
  const span = (a: Date, b: Date): ResolvedRange => ({
    from: startOfDay(a).toISOString(),
    to: endOfDay(b).toISOString(),
  });
  switch (preset) {
    case "today":
      return span(today, today);
    case "yesterday":
      return span(addDays(today, -1), addDays(today, -1));
    case "last7":
      return span(addDays(today, -6), today);
    case "last30":
      return span(addDays(today, -29), today);
    case "thisMonth": {
      const [a, b] = monthBounds(0, calendar, today);
      return span(a, b);
    }
    case "lastMonth": {
      const [a, b] = monthBounds(-1, calendar, today);
      return span(a, b);
    }
    case "thisYear":
      return span(yearStart(calendar, today), today);
    case "custom": {
      const day = (input: string) => {
        const iso = input.trim() ? parseInputToISO(input, { calendar }) : null;
        return iso ? new Date(`${iso.slice(0, 10)}T00:00:00`) : null;
      };
      const a = day(custom.from);
      const b = day(custom.to);
      return {
        from: a ? startOfDay(a).toISOString() : undefined,
        to: b ? endOfDay(b).toISOString() : undefined,
      };
    }
    default:
      return {};
  }
}

/** Whether a typed custom date is unusable (empty is fine: an open end). */
export function invalidCustomDate(input: string, calendar: "gc" | "et"): boolean {
  return input.trim() !== "" && parseInputToISO(input, { calendar }) == null;
}

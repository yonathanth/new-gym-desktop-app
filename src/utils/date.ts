export type CalendarSystem = "gc" | "et";

export interface DateFormatOptions {
  calendar: CalendarSystem;
}

export const DEFAULT_DATE_FORMAT = "yyyy-MM-dd"; // display pattern purpose only

function pad(num: number, len = 2) {
  return String(num).padStart(len, "0");
}

// Ethiopian calendar constants
const ETHIOPIAN_EPOCH_JULIAN_DAY = 1724221; // Julian day number for Ethiopian epoch

// Ethiopian month names
const ETHIOPIAN_MONTHS = [
  "መስከረም",
  "ጥቅምት",
  "ሀዳር",
  "ታህሳስ",
  "ጥር",
  "የካቲት",
  "መጋቢት",
  "ሚያዚያ",
  "ግንቦት",
  "ሰኔ",
  "ሃምሌ",
  "ነሃሴ",
  "ጷግሜ",
];

// Convert Gregorian date to Julian Day Number
function gregorianToJulianDay(
  year: number,
  month: number,
  day: number
): number {
  if (month <= 2) {
    year -= 1;
    month += 12;
  }
  const a = Math.floor(year / 100);
  const b = 2 - a + Math.floor(a / 4);
  return (
    Math.floor(365.25 * (year + 4716)) +
    Math.floor(30.6001 * (month + 1)) +
    day +
    b -
    1524
  );
}

// Convert Julian Day Number to Ethiopian date
function julianDayToEthiopian(jd: number): {
  year: number;
  month: number;
  day: number;
} {
  const epochOffset = jd - ETHIOPIAN_EPOCH_JULIAN_DAY;

  // Ethiopian calendar: 12 months of 30 days + Pagume (5 or 6 days)
  const year = Math.floor(epochOffset / 365.25) + 1; // Approximate year
  const yearStart = (year - 1) * 365 + Math.floor((year - 1) / 4);
  const dayOfYear = epochOffset - yearStart + 1;

  let month: number;
  let day: number;

  if (dayOfYear <= 360) {
    // First 12 months (30 days each)
    month = Math.floor((dayOfYear - 1) / 30) + 1;
    day = ((dayOfYear - 1) % 30) + 1;
  } else {
    // 13th month (Pagume)
    month = 13;
    day = dayOfYear - 360;
  }

  return { year, month, day };
}

// Convert Ethiopian date to Julian Day Number
function ethiopianToJulianDay(
  year: number,
  month: number,
  day: number
): number {
  const yearOffset = (year - 1) * 365 + Math.floor((year - 1) / 4);
  let dayOffset: number;

  if (month <= 12) {
    dayOffset = (month - 1) * 30 + day;
  } else {
    // Pagume month
    dayOffset = 360 + day;
  }

  return ETHIOPIAN_EPOCH_JULIAN_DAY + yearOffset + dayOffset - 1;
}

// Convert Julian Day Number to Gregorian date
function julianDayToGregorian(jd: number): {
  year: number;
  month: number;
  day: number;
} {
  // Use integer arithmetic per algorithm to avoid rounding errors
  const a = jd + 32044;
  const b = Math.floor((4 * a + 3) / 146097);
  const c = a - Math.floor((146097 * b) / 4);
  const d = Math.floor((4 * c + 3) / 1461);
  const e = c - Math.floor((1461 * d) / 4);
  const m = Math.floor((5 * e + 2) / 153);

  const day = e - Math.floor((153 * m + 2) / 5) + 1;
  const month = m + 3 - 12 * Math.floor(m / 10);
  const year = 100 * b + d - 4800 + Math.floor(m / 10);

  return {
    year: Math.floor(year),
    month: Math.floor(month),
    day: Math.floor(day),
  };
}

// Exported helpers for calendar-aware period calculations (used by Reports/Analytics)
export function gregorianToEthiopianParts(date: Date): { year: number; month: number; day: number } {
  return gregorianToEthiopian(date);
}

export function ethiopianToGregorianParts(year: number, month: number, day: number): { year: number; month: number; day: number } {
  const jd = ethiopianToJulianDay(year, month, day);
  return julianDayToGregorian(jd);
}

export function ethiopianMonthDays(year: number, month: number): number {
  if (month >= 1 && month <= 12) return 30;
  if (month === 13) return isEthiopianLeapYear(year) ? 6 : 5;
  return 30;
}

export function getEthiopianMonthName(month: number): string {
  return ETHIOPIAN_MONTHS[month - 1] || `Month${month}`;
}

// Convert Gregorian Date to Ethiopian
function gregorianToEthiopian(date: Date): {
  year: number;
  month: number;
  day: number;
} {
  const jd = gregorianToJulianDay(
    date.getFullYear(),
    date.getMonth() + 1,
    date.getDate()
  );
  return julianDayToEthiopian(jd);
}

// Check if Ethiopian year is leap year
function isEthiopianLeapYear(year: number): boolean {
  return year % 4 === 3;
}

// Validate date range for reliable conversion
function validateDateRange(date: Date): boolean {
  const year = date.getFullYear();
  return year >= 1900 && year <= 2200;
}

// All core computations use JS Date (Gregorian). We only vary formatting/parsing for UI.
export function formatDate(
  date: Date | string | number,
  opts: DateFormatOptions
): string {
  const d =
    typeof date === "string" || typeof date === "number"
      ? new Date(date)
      : date;
  if (Number.isNaN(d.getTime())) return "";

  if (!validateDateRange(d)) {
    console.warn(
      `Date ${d.toISOString()} is outside reliable conversion range (1900-2200)`
    );
  }

  if (opts.calendar === "gc") {
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  }

  // Ethiopian calendar formatting
  try {
    const et = gregorianToEthiopian(d);
    const monthName = ETHIOPIAN_MONTHS[et.month - 1] || `Month${et.month}`;
    return `${pad(et.day)} ${monthName} ${et.year}`;
  } catch (error) {
    console.error("Ethiopian date conversion failed:", error);
    // Fallback to Gregorian
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  }
}

// Format date specifically for input fields.
// - GC: yyyy-MM-dd (Gregorian)
// - ET: yyyy-MM-dd (Ethiopian numeric month/day)
export function formatDateForInput(
  date: Date | string | number,
  opts: DateFormatOptions
): string {
  let d: Date;
  if (typeof date === "string") {
    const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date);
    if (m) {
      const y = Number(m[1]);
      const mo = Number(m[2]);
      const da = Number(m[3]);
      d = new Date(Date.UTC(y, mo - 1, da));
    } else {
      d = new Date(date);
    }
  } else if (typeof date === "number") {
    d = new Date(date);
  } else {
    d = date;
  }
  if (Number.isNaN(d.getTime())) return "";

  if (opts.calendar === "gc") {
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  }

  try {
    const et = gregorianToEthiopian(d);
    return `${et.year}-${pad(et.month)}-${pad(et.day)}`;
  } catch (error) {
    console.error("Ethiopian input-format conversion failed:", error);
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  }
}

// Parse a user-entered date string into an ISO string (yyyy-MM-dd) in Gregorian terms
/**
 * Normalises the date shapes a person actually types into a text field.
 *
 * These inputs are free text, not a date picker, so `10/01/2018` and `2018-1-10`
 * are both reasonable things to enter and both used to be rejected outright with a
 * bare "invalid date format". Returns `yyyy-MM-dd` (in whatever calendar the digits
 * were meant to be), or null if it genuinely cannot be read.
 */
function normaliseDateInput(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;

  // yyyy-M-d or yyyy/M/d — the year-first shapes.
  const yearFirst = /^(\d{4})[-/](\d{1,2})[-/](\d{1,2})$/.exec(trimmed);
  if (yearFirst) {
    return `${yearFirst[1]}-${pad(Number(yearFirst[2]))}-${pad(Number(yearFirst[3]))}`;
  }

  // d/M/yyyy or d-M-yyyy — day-first, which older placeholders advertised.
  const dayFirst = /^(\d{1,2})[-/](\d{1,2})[-/](\d{4})$/.exec(trimmed);
  if (dayFirst) {
    return `${dayFirst[3]}-${pad(Number(dayFirst[2]))}-${pad(Number(dayFirst[1]))}`;
  }

  return null;
}

export function parseInputToISO(
  input: string,
  opts: DateFormatOptions
): string | null {
  const trimmed = normaliseDateInput(input);
  if (!trimmed) return null;

  if (opts.calendar === "gc") {
    // Expect yyyy-MM-dd (basic validation)
    const m = /^([0-9]{4})-([0-9]{2})-([0-9]{2})$/.exec(trimmed);
    if (!m) return null;
    const y = Number(m[1]);
    const mo = Number(m[2]);
    const da = Number(m[3]);
    const dt = new Date(Date.UTC(y, mo - 1, da));
    if (Number.isNaN(dt.getTime())) return null;
    return `${y}-${pad(mo)}-${pad(da)}`;
  }

  // Ethiopian parsing: convert ET date to Gregorian for storage
  // For now, accept yyyy-MM-dd format but treat as Ethiopian
  const m = /^([0-9]{4})-([0-9]{2})-([0-9]{2})$/.exec(trimmed);
  if (!m) return null;
  const etYear = Number(m[1]);
  const etMonth = Number(m[2]);
  const etDay = Number(m[3]);

  // Validate Ethiopian date
  if (etMonth < 1 || etMonth > 13) return null;
  if (etMonth <= 12 && (etDay < 1 || etDay > 30)) return null;
  if (
    etMonth === 13 &&
    (etDay < 1 || etDay > (isEthiopianLeapYear(etYear) ? 6 : 5))
  )
    return null;

  try {
    // Convert Ethiopian to Gregorian
    const jd = ethiopianToJulianDay(etYear, etMonth, etDay);
    const gc = julianDayToGregorian(jd);
    return `${gc.year}-${pad(gc.month)}-${pad(gc.day)}`;
  } catch {
    return null;
  }
}

export function todayLocalISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

// Format date for export (PDF/CSV) - uses numeric format for Ethiopian to avoid non-ASCII characters
export function formatDateForExport(
  date: Date | string | number,
  opts: DateFormatOptions
): string {
  let d: Date;
  if (typeof date === "string") {
    const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date);
    if (m) {
      const y = Number(m[1]);
      const mo = Number(m[2]);
      const da = Number(m[3]);
      d = new Date(Date.UTC(y, mo - 1, da));
    } else {
      d = new Date(date);
    }
  } else if (typeof date === "number") {
    d = new Date(date);
  } else {
    d = date;
  }
  if (Number.isNaN(d.getTime())) return "";

  if (opts.calendar === "gc") {
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  }

  // Ethiopian calendar - use numeric-only format (yyyy-MM-dd) to avoid non-ASCII characters
  try {
    const et = gregorianToEthiopian(d);
    return `${et.year}-${pad(et.month)}-${pad(et.day)}`;
  } catch (error) {
    console.error("Ethiopian export-format conversion failed:", error);
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  }
}

// Format datetime for export (includes time)
export function formatDateTimeForExport(
  date: Date | string | number,
  opts: DateFormatOptions
): string {
  let d: Date;
  if (typeof date === "string") {
    d = new Date(date);
  } else if (typeof date === "number") {
    d = new Date(date);
  } else {
    d = date;
  }
  if (Number.isNaN(d.getTime())) return "";

  const time = `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;

  if (opts.calendar === "gc") {
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${time}`;
  }

  // Ethiopian calendar - use numeric-only format
  try {
    const et = gregorianToEthiopian(d);
    return `${et.year}-${pad(et.month)}-${pad(et.day)} ${time}`;
  } catch (error) {
    console.error("Ethiopian datetime export-format conversion failed:", error);
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${time}`;
  }
}

// Test function for Ethiopian conversion (development only)
export function testEthiopianConversion() {
  console.log("Testing Ethiopian Calendar Conversion:");

  // Test known conversions
  const testDates = [
    new Date(2024, 0, 1), // January 1, 2024 (GC)
    new Date(2023, 8, 11), // September 11, 2023 (Ethiopian New Year)
    new Date(2023, 11, 25), // December 25, 2023 (Christmas)
    new Date(2024, 11, 31), // December 31, 2024
  ];

  testDates.forEach((date) => {
    const gc = formatDate(date, { calendar: "gc" });
    const et = formatDate(date, { calendar: "et" });
    console.log(`GC: ${gc} → ET: ${et}`);
  });

  // Test parsing
  const testParse = parseInputToISO("2017-05-15", { calendar: "et" });
  console.log(`Parsed ET "2017-05-15" to GC ISO: ${testParse}`);
}

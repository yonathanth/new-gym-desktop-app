import type { CommissionRule, CommissionScope, CommissionTarget, Payout } from "../api/tauri";
import type { Tone } from "../components/ui/PageKit";

export function money(n: number): string {
  return `${n.toLocaleString(undefined, { maximumFractionDigits: 2 })} ETB`;
}

function addDays(iso: string, days: number): string {
  const d = new Date(`${iso}T00:00:00`);
  d.setDate(d.getDate() + days);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

/** A payout's period as first and last day (period_end is the day after the last). */
export function periodDays(p: Payout): { first: string; last: string } {
  return { first: p.period_start, last: addDays(p.period_end, -1) };
}

export const PAYOUT_STATUS: Record<Payout["status"], { label: string; tone: Tone }> = {
  building: { label: "In progress", tone: "neutral" },
  due: { label: "Due · approve on website", tone: "warn" },
  recorded: { label: "Paid", tone: "good" },
};

export const SCOPES: { value: CommissionScope; label: string; hint: string; target: CommissionTarget | null }[] = [
  {
    value: "assigned_members",
    label: "Members assigned to them",
    hint: "Plan payments from members whose trainer they are",
    target: "plan",
  },
  {
    value: "addon_trainer",
    label: "Add-ons they train",
    hint: "Add-on payments where they are the add-on's trainer",
    target: "addon",
  },
  {
    value: "drop_in_instructor",
    label: "Drop-ins they run",
    hint: "Drop-in payments where they are the instructor",
    target: "drop_in",
  },
  {
    value: "service",
    label: "One plan, add-on or drop-in",
    hint: "Every payment for it, whoever the member is",
    target: null,
  },
];

export const TARGET_LABEL: Record<CommissionTarget, string> = {
  plan: "Plan",
  addon: "Add-on",
  drop_in: "Drop-in",
};

export function rateText(r: Pick<CommissionRule, "rate" | "rate_type">): string {
  return r.rate_type === "percent" ? `${r.rate}%` : `${money(r.rate)} per payment`;
}

export const WEEKDAYS = [
  { n: 1, label: "Mon" },
  { n: 2, label: "Tue" },
  { n: 3, label: "Wed" },
  { n: 4, label: "Thu" },
  { n: 5, label: "Fri" },
  { n: 6, label: "Sat" },
  { n: 7, label: "Sun" },
];

export function errorText(e: unknown, fallback: string): string {
  return (e as { message?: string })?.message || fallback;
}

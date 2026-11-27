import type { SmsBatchResult } from "../api/tauri";

/** What a hand-sent prospect SMS starts as. */
export const DEFAULT_PROSPECT_MESSAGE = "Hi {name}, this is {gym}. ";

/** Fills a prospect message's placeholders with one prospect's details (or samples). */
export function prospectSmsPreview(
  template: string,
  p?: { name: string; days: number; service?: string | null }
): string {
  const s = p ?? { name: "Abebe", days: 3, service: "Monthly" };
  return template
    .replace(/\{name\}/g, s.name.trim())
    .replace(/\{days\}/g, String(s.days))
    .replace(/\{service\}/g, s.service || "a membership")
    .replace(/\{gym\}/g, "the gym");
}

/** "Sent 3 SMS." or "Sent 2, failed 1: <reason>." */
export function prospectBatchSummary(r: SmsBatchResult): string {
  return r.failed === 0
    ? `Sent ${r.sent} SMS.`
    : `Sent ${r.sent}, failed ${r.failed}${r.first_error ? `: ${r.first_error}` : ""}.`;
}

import { useEffect, useRef, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import {
  financeExportAll,
  financeReset,
  financeResetSummary,
  financeResetVerifyPin,
  type FinanceResetSummary,
  type TransactionDto,
} from "../api/tauri";
import { useCalendar } from "../CalendarContext";
import { formatDate } from "../utils/date";
import { ErrorBanner, ModalShell, UI } from "./ui/PageKit";

const TYPE_LABEL: Record<string, string> = {
  income: "Income",
  expense: "Expense",
  negative_return: "Income reversal",
  positive_return: "Expense reversal",
};

function csvCell(v: unknown): string {
  if (v === null || v === undefined) return "";
  const s = String(v);
  return /[",\n\r]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
}

/** The export file: one row per record, every field, readable in Excel (UTF-8 BOM). */
function toCsv(rows: TransactionDto[]): string {
  const head = [
    "ID", "Date", "Type", "Amount (ETB)", "Original amount", "Discount", "Discount code", "Description",
    "Member", "Member ID", "Service", "Payment method", "Category", "Payment status", "Paid to",
    "Period start", "Period end", "Reverses record", "Notes", "Receipt", "Created at",
  ];
  const day = (d?: string | null) => (d ? d.slice(0, 10) : "");
  const lines = rows.map((t) =>
    [
      t.id, day(t.transaction_date), TYPE_LABEL[t.transaction_type] ?? t.transaction_type, t.amount.toFixed(2),
      t.original_amount?.toFixed(2), t.discount_amount?.toFixed(2), t.discount_code, t.description,
      t.member_name, t.member_id, t.service_name, t.payment_method_name,
      t.transaction_type === "income" ? t.income_category_name : t.expense_category_name,
      t.payment_status, t.vendor, day(t.subscription_period_start), day(t.subscription_period_end),
      t.reference_transaction_id, t.notes, t.receipt_url, t.created_at,
    ]
      .map(csvCell)
      .join(","),
  );
  return "﻿" + [head.join(","), ...lines].join("\r\n");
}

type Step = "confirm" | "working" | "done";

/**
 * Settings → Finance, admins only: export every finance record to a file, then
 * clear them so the books start fresh. Nothing is deleted unless the file saved.
 */
export default function FinanceResetSection() {
  const { mode } = useCalendar();
  const calendar = { calendar: mode as "gc" | "et" };
  const [summary, setSummary] = useState<FinanceResetSummary | null>(null);
  const [open, setOpen] = useState(false);
  const [step, setStep] = useState<Step>("confirm");
  const [pin, setPin] = useState("");
  const [understood, setUnderstood] = useState(false);
  const [progress, setProgress] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<{ deleted: number; path: string } | null>(null);
  const pinRef = useRef<HTMLInputElement>(null);

  const load = () => financeResetSummary().then(setSummary).catch(() => setSummary(null));
  useEffect(() => {
    load();
  }, []);

  const openDialog = () => {
    setStep("confirm");
    setPin("");
    setUnderstood(false);
    setError(null);
    setResult(null);
    setOpen(true);
    load();
    window.setTimeout(() => pinRef.current?.focus(), 50);
  };

  const close = () => {
    if (step === "working") return;
    setOpen(false);
    setPin("");
  };

  const run = async () => {
    setError(null);
    if (!/^\d{4}$/.test(pin)) return setError("Enter your 4-digit PIN.");
    if (!understood) return setError("Tick the box to confirm you understand the records will be deleted.");
    setStep("working");
    try {
      setProgress("Checking your PIN…");
      await financeResetVerifyPin(pin);

      setProgress("Collecting finance records…");
      const rows = await financeExportAll();
      if (rows.length === 0) {
        setStep("confirm");
        setError("There are no finance records to clear.");
        return;
      }
      const upToId = rows[rows.length - 1].id;

      setProgress("Choose where to save the export…");
      const path = await save({
        title: "Save finance export before clearing",
        defaultPath: `finance-records-before-reset-${new Date().toISOString().slice(0, 10)}.csv`,
        filters: [{ name: "CSV", extensions: ["csv"] }],
      });
      if (!path) {
        setStep("confirm");
        setError("Export cancelled — nothing was deleted.");
        return;
      }
      setProgress(`Saving ${rows.length.toLocaleString()} records…`);
      await writeFile(path, new TextEncoder().encode(toCsv(rows)));

      setProgress("Clearing finance records…");
      const deleted = await financeReset(pin, upToId);
      setResult({ deleted, path });
      setStep("done");
      setPin("");
      load();
      window.dispatchEvent(new Event("financial:refresh"));
    } catch (e: any) {
      setStep("confirm");
      setError(
        (e?.message || (typeof e === "string" ? e : "Something went wrong")) +
          " — nothing was deleted unless the export had already saved.",
      );
    }
  };

  const empty = !summary || summary.count === 0;
  const etb = (n: number) => `${Math.round(n).toLocaleString()} ETB`;

  return (
    <>
      <div
        style={{
          background: "var(--c-141417)",
          border: "1px solid rgba(239, 68, 68, 0.35)",
          borderRadius: 12,
          padding: "18px 20px",
          display: "flex",
          alignItems: "center",
          gap: 16,
          flexWrap: "wrap",
        }}
      >
        <div style={{ flex: 1, minWidth: 260, display: "grid", gap: 4 }}>
          <div style={{ fontSize: 15, fontWeight: 700, color: UI.text }}>Start fresh: clear finance records</div>
          <div style={{ fontSize: 12.5, color: UI.muted, lineHeight: 1.5 }}>
            Exports every income, expense and reversal to a file, then deletes them from the app. Payment methods,
            categories, finance cuts and discounts are kept.
          </div>
          {summary && (
            <div style={{ fontSize: 12, color: UI.faint, marginTop: 2 }}>
              {summary.count === 0
                ? "No finance records right now."
                : `${summary.count.toLocaleString()} records${
                    summary.first_date ? ` from ${formatDate(summary.first_date, calendar)} to ${formatDate(summary.last_date!, calendar)}` : ""
                  }`}
            </div>
          )}
        </div>
        <button type="button" className="button danger" onClick={openDialog} disabled={empty} style={{ fontSize: 13, padding: "9px 16px" }}>
          Export & clear…
        </button>
      </div>

      {open && (
        <ModalShell
          title={step === "done" ? "Finance records cleared" : "Clear all finance records"}
          sub={step === "done" ? undefined : "The export is saved first; nothing is deleted if it does not save."}
          onClose={close}
          width={520}
          footer={
            step === "done" ? (
              <button type="button" className="button" onClick={close} style={{ padding: "8px 20px" }}>
                Done
              </button>
            ) : (
              <>
                <button type="button" className="button ghost" onClick={close} disabled={step === "working"} style={{ padding: "8px 16px" }}>
                  Cancel
                </button>
                <button
                  type="button"
                  className="button danger"
                  onClick={run}
                  disabled={step === "working" || !understood || pin.length !== 4}
                  style={{ padding: "8px 18px", fontWeight: 700 }}
                >
                  {step === "working" ? "Working…" : "Export & delete"}
                </button>
              </>
            )
          }
        >
          {step === "done" && result ? (
            <div style={{ display: "grid", gap: 12 }}>
              <div style={{ fontSize: 13.5, color: UI.text2, lineHeight: 1.6 }}>
                <strong style={{ color: UI.text }}>{result.deleted.toLocaleString()}</strong> finance records were exported and deleted.
                The finance page, reports and analytics now start from zero.
              </div>
              <div style={{ background: UI.surfaceDeep, border: `1px solid ${UI.border}`, borderRadius: 8, padding: "10px 12px", display: "grid", gap: 2 }}>
                <span style={{ fontSize: 11, color: UI.faint, textTransform: "uppercase", letterSpacing: "0.04em", fontWeight: 700 }}>Export saved to</span>
                <span style={{ fontSize: 12.5, color: UI.text2, fontFamily: "monospace", overflowWrap: "anywhere" }}>{result.path}</span>
              </div>
            </div>
          ) : (
            <>
              {summary && summary.count > 0 && (
                <div style={{ display: "grid", gridTemplateColumns: "repeat(3, minmax(0, 1fr))", gap: 8 }}>
                  {[
                    { k: "Income", v: `${summary.income_count.toLocaleString()} · ${etb(summary.income_total)}` },
                    { k: "Expenses", v: `${summary.expense_count.toLocaleString()} · ${etb(summary.expense_total)}` },
                    { k: "Reversals", v: summary.reversal_count.toLocaleString() },
                  ].map((x) => (
                    <div key={x.k} style={{ background: UI.surfaceDeep, border: `1px solid ${UI.border}`, borderRadius: 8, padding: "8px 10px", minWidth: 0 }}>
                      <div style={{ fontSize: 11, color: UI.faint }}>{x.k}</div>
                      <div style={{ fontSize: 12.5, fontWeight: 700, color: UI.text, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{x.v}</div>
                    </div>
                  ))}
                </div>
              )}

              <div style={{ fontSize: 12.5, color: UI.text3, lineHeight: 1.6, display: "grid", gap: 4 }}>
                <div>
                  <strong style={{ color: UI.text }}>Deleted:</strong> every income, expense and reversal record, so the finance
                  page, reports and analytics revenue start from zero.
                </div>
                <div>
                  <strong style={{ color: UI.text }}>Kept:</strong> members and their plans, drop-in history, payment methods,
                  categories, finance cuts and discounts.
                </div>
                <div style={{ color: UI.muted }}>
                  Records already sent to cloud sync stay in the cloud; this clears this computer only.
                </div>
              </div>

              {error && <ErrorBanner>{error}</ErrorBanner>}

              {step === "working" ? (
                <div style={{ fontSize: 13, color: UI.text2, padding: "8px 0" }}>{progress}</div>
              ) : (
                <>
                  <div>
                    <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: UI.text3, marginBottom: 6 }}>Your 4-digit PIN</label>
                    <input
                      ref={pinRef}
                      className="input"
                      type="password"
                      inputMode="numeric"
                      value={pin}
                      maxLength={4}
                      placeholder="••••"
                      onChange={(e) => setPin(e.target.value.replace(/\D/g, "").slice(0, 4))}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") run();
                      }}
                      style={{ textAlign: "center", fontSize: 20, letterSpacing: "0.4em", fontWeight: 700, maxWidth: 200 }}
                    />
                  </div>
                  <label style={{ display: "flex", alignItems: "flex-start", gap: 8, fontSize: 12.5, color: UI.text2, cursor: "pointer" }}>
                    <input type="checkbox" checked={understood} onChange={(e) => setUnderstood(e.target.checked)} style={{ marginTop: 2 }} />
                    I understand these records will be deleted from the app after the export is saved.
                  </label>
                </>
              )}
            </>
          )}
        </ModalShell>
      )}
    </>
  );
}

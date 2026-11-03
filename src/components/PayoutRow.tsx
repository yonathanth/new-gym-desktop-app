import { useState } from "react";
import type { PaidPayout } from "../api/tauri";
import { UI } from "./ui/PageKit";
import { money } from "../utils/payroll";

/**
 * One payout paid on the website: who, which period and what was paid, opening to the
 * lines it was calculated from and how it was paid.
 */
export default function PayoutRow({ payout, showName }: { payout: PaidPayout; showName?: boolean }) {
  const [open, setOpen] = useState(false);
  const paidDiffers = Math.abs(payout.paid_amount - payout.calculated_amount) > 0.005;

  return (
    <div style={{ borderTop: `1px solid ${UI.rowBorder}` }}>
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        style={{
          width: "100%",
          display: "flex",
          alignItems: "center",
          gap: 10,
          padding: "10px 4px",
          background: "none",
          border: "none",
          cursor: "pointer",
          textAlign: "left",
        }}
      >
        <span style={{ color: UI.faint, fontSize: 11, width: 10 }}>{open ? "▾" : "▸"}</span>
        <div style={{ flex: 1, minWidth: 0 }}>
          {showName && <div style={{ fontWeight: 600, color: UI.text, fontSize: 13 }}>{payout.staff_name}</div>}
          <div style={{ fontSize: showName ? 11.5 : 13, color: showName ? UI.muted : UI.text2 }}>
            {payout.period_start} → {payout.period_last}
          </div>
        </div>
        <span style={{ fontSize: 11.5, color: UI.muted }}>Paid {payout.paid_date}</span>
        <div style={{ textAlign: "right", minWidth: 110 }}>
          <div style={{ fontFamily: "monospace", fontWeight: 700, color: UI.text, fontSize: 13 }}>
            {money(payout.paid_amount)}
          </div>
          {paidDiffers && (
            <div style={{ fontSize: 10.5, color: UI.faint }}>calculated {money(payout.calculated_amount)}</div>
          )}
        </div>
      </button>

      {open && (
        <div style={{ padding: "0 4px 12px 24px", display: "grid", gap: 6 }}>
          {payout.lines.length === 0 ? (
            <div style={{ fontSize: 12, color: UI.faint }}>Nothing earned in this period.</div>
          ) : (
            payout.lines.map((l, i) => (
              <div key={i} style={{ display: "flex", gap: 10, fontSize: 12.5 }}>
                <span style={{ flex: 1, color: UI.text3 }}>{l.label}</span>
                <span
                  style={{
                    fontFamily: "monospace",
                    color: l.amount < 0 ? UI.red : l.kind === "commission" ? UI.green : UI.text2,
                  }}
                >
                  {l.amount < 0 ? "−" : ""}
                  {money(Math.abs(l.amount))}
                </span>
              </div>
            ))
          )}
          <div style={{ fontSize: 11.5, color: UI.muted, lineHeight: 1.5 }}>
            Paid {payout.paid_date}
            {payout.payment_method ? ` by ${payout.payment_method}` : ""}
            {payout.paid_by_name ? ` · recorded by ${payout.paid_by_name}` : ""}
            {payout.note ? (
              <>
                <br />
                Note: {payout.note}
              </>
            ) : null}
          </div>
        </div>
      )}
    </div>
  );
}

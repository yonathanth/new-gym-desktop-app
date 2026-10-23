import { useState } from "react";
import type { Payout } from "../api/tauri";
import { Badge, UI } from "./ui/PageKit";
import { money, PAYOUT_STATUS, periodDays } from "../utils/payroll";

/**
 * One pay period: its status and total, opening to the lines it is made of and, once
 * approved on the website, what was actually paid.
 */
export default function PayoutRow({ payout, showName }: { payout: Payout; showName?: boolean }) {
  const [open, setOpen] = useState(false);
  const { first, last } = periodDays(payout);
  const status = PAYOUT_STATUS[payout.status];
  const paidDiffers = payout.paid_amount != null && Math.abs(payout.paid_amount - payout.calculated_amount) > 0.005;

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
            {first} → {last}
          </div>
        </div>
        <Badge tone={status.tone}>{status.label}</Badge>
        <div style={{ textAlign: "right", minWidth: 110 }}>
          <div style={{ fontFamily: "monospace", fontWeight: 700, color: UI.text, fontSize: 13 }}>
            {money(payout.paid_amount ?? payout.calculated_amount)}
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
          {payout.status === "building" && (
            <div style={{ fontSize: 11.5, color: UI.faint }}>A live estimate until the period ends.</div>
          )}
          {payout.status === "due" && (
            <div style={{ fontSize: 11.5, color: UI.amber }}>
              Figures are final. An admin approves it on the website's Payouts page, entering what was actually paid.
            </div>
          )}
          {payout.status === "recorded" && (
            <div style={{ fontSize: 11.5, color: UI.muted, lineHeight: 1.5 }}>
              Paid {payout.paid_date ?? ""}
              {payout.payment_method ? ` by ${payout.payment_method}` : ""}
              {payout.approved_by ? ` · approved by ${payout.approved_by}` : ""}
              {payout.note ? (
                <>
                  <br />
                  Note: {payout.note}
                </>
              ) : null}
              <br />
              Booked as a “Salaries &amp; commissions” expense.
            </div>
          )}
        </div>
      )}
    </div>
  );
}

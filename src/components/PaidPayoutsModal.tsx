import { useEffect, useState } from "react";
import { payrollCollectPaid, payrollPaid, type PaidPayout, type StaffDto } from "../api/tauri";
import { ModalShell, UI } from "./ui/PageKit";
import PayoutRow from "./PayoutRow";
import { errorText, money } from "../utils/payroll";

/**
 * What staff were paid, as recorded on the website: everyone's, or one person's. Each
 * payment is booked here as a "Salaries & commissions" expense.
 */
export default function PaidPayoutsModal({ staff, onClose }: { staff?: StaffDto; onClose: () => void }) {
  const [payouts, setPayouts] = useState<PaidPayout[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);
  const [version, setVersion] = useState(0);

  useEffect(() => {
    let cancelled = false;
    payrollPaid(staff?.id)
      .then((p) => !cancelled && setPayouts(p))
      .catch((e) => !cancelled && setError(errorText(e, "Could not load payouts")));
    return () => {
      cancelled = true;
    };
  }, [staff?.id, version]);

  const check = async () => {
    setError(null);
    setNote(null);
    setChecking(true);
    try {
      const n = await payrollCollectPaid();
      setNote(n === 0 ? "Nothing new on the website." : `${n} payout${n === 1 ? "" : "s"} updated from the website.`);
      setVersion((v) => v + 1);
    } catch (e) {
      setError(errorText(e, "Could not reach the website"));
    } finally {
      setChecking(false);
    }
  };

  const total = (payouts ?? []).reduce((sum, p) => sum + p.paid_amount, 0);

  return (
    <ModalShell
      title={staff ? `Pay history · ${staff.full_name}` : "Paid payouts"}
      sub="Pay is set up and paid on the website. Each payment is booked as a Salaries & commissions expense."
      onClose={onClose}
      width={720}
      footer={
        <div style={{ display: "flex", alignItems: "center", gap: 10, width: "100%" }}>
          <span style={{ flex: 1, fontSize: 12, color: note ? UI.green : UI.faint }}>
            {note ?? "Collected from the website automatically every few minutes."}
          </span>
          <button className="button" disabled={checking} onClick={check}>
            {checking ? "Checking…" : "Check website now"}
          </button>
        </div>
      }
    >
      {error && <div style={{ fontSize: 12.5, color: "var(--c-fca5a5)", marginBottom: 8 }}>{error}</div>}
      {!payouts ? (
        <div style={{ color: UI.muted, fontSize: 13, padding: 12 }}>{error ? "" : "Loading…"}</div>
      ) : payouts.length === 0 ? (
        <div style={{ color: UI.faint, fontSize: 13, padding: "20px 4px", textAlign: "center" }}>
          No payouts paid yet.
        </div>
      ) : (
        <>
          <div style={{ fontSize: 12.5, color: UI.muted, marginBottom: 6 }}>
            {payouts.length} payout{payouts.length === 1 ? "" : "s"}, {money(total)} paid
          </div>
          {payouts.map((p) => (
            <PayoutRow key={p.id} payout={p} showName={!staff} />
          ))}
        </>
      )}
    </ModalShell>
  );
}

import { useEffect, useState } from "react";
import { payrollPayouts, payrollPullApprovals, type Payout } from "../api/tauri";
import { Badge, ModalShell, SegTabs, UI } from "./ui/PageKit";
import PayoutRow from "./PayoutRow";
import { errorText, money } from "../utils/payroll";

type Tab = "due" | "building" | "recorded";

/**
 * Everyone's payouts in one place: what is due for approval on the website, the
 * running estimates for current periods, and what has been paid.
 */
export default function PayrollOverviewModal({ onClose }: { onClose: () => void }) {
  const [payouts, setPayouts] = useState<Payout[] | null>(null);
  const [tab, setTab] = useState<Tab>("due");
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);
  const [version, setVersion] = useState(0);

  useEffect(() => {
    let cancelled = false;
    payrollPayouts()
      .then((p) => !cancelled && setPayouts(p))
      .catch((e) => !cancelled && setError(errorText(e, "Could not load payouts")));
    return () => {
      cancelled = true;
    };
  }, [version]);

  const check = async () => {
    setError(null);
    setNote(null);
    setChecking(true);
    try {
      const n = await payrollPullApprovals();
      setNote(n === 0 ? "No new approvals on the website." : `Recorded ${n} approved payout${n === 1 ? "" : "s"}.`);
      setVersion((v) => v + 1);
    } catch (e) {
      setError(errorText(e, "Could not reach the website"));
    } finally {
      setChecking(false);
    }
  };

  const of = (s: Tab) => (payouts ?? []).filter((p) => p.status === s);
  const shown = of(tab);
  const dueTotal = of("due").reduce((sum, p) => sum + p.calculated_amount, 0);

  return (
    <ModalShell
      title="Payroll"
      sub="Payouts become due when a pay period ends. An admin approves them on the website; they are then recorded here as an expense."
      onClose={onClose}
      width={720}
      footer={
        <div style={{ display: "flex", alignItems: "center", gap: 10, width: "100%" }}>
          <span style={{ flex: 1, fontSize: 12, color: note ? UI.green : UI.faint }}>
            {note ?? "Approvals are also collected automatically every few minutes."}
          </span>
          <button className="button" disabled={checking} onClick={check}>
            {checking ? "Checking…" : "Check website for approvals"}
          </button>
        </div>
      }
    >
      {error && <div style={{ fontSize: 12.5, color: "var(--c-fca5a5)", marginBottom: 8 }}>{error}</div>}
      <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
        <SegTabs<Tab>
          value={tab}
          onChange={setTab}
          size="sm"
          tabs={[
            { id: "due", label: "Due", count: of("due").length },
            { id: "building", label: "Current periods", count: of("building").length },
            { id: "recorded", label: "Paid", count: of("recorded").length },
          ]}
        />
        {tab === "due" && dueTotal > 0 && <Badge tone="warn">{money(dueTotal)} awaiting approval</Badge>}
      </div>
      {!payouts ? (
        <div style={{ color: UI.muted, fontSize: 13, padding: 12 }}>{error ? "" : "Loading…"}</div>
      ) : shown.length === 0 ? (
        <div style={{ color: UI.faint, fontSize: 13, padding: "20px 4px", textAlign: "center" }}>
          {tab === "due"
            ? "Nothing waiting for approval."
            : tab === "building"
              ? "Nobody is on payroll yet. Open a staff member and choose Pay."
              : "No payouts recorded yet."}
        </div>
      ) : (
        <div>
          {shown.map((p) => (
            <PayoutRow key={p.id} payout={p} showName />
          ))}
        </div>
      )}
    </ModalShell>
  );
}

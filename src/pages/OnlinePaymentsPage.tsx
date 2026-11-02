import { useCallback, useEffect, useMemo, useState } from "react";
import {
  onlinePaymentApply,
  onlinePaymentRefunded,
  onlinePaymentReject,
  onlinePayments,
  onlinePaymentsCollect,
  type OnlinePayment,
} from "../api/tauri";
import { useAuth } from "../AuthContext";
import { useCalendar } from "../CalendarContext";
import { formatDate } from "../utils/date";

const money = (n: number) => `${n.toLocaleString("en-US", { maximumFractionDigits: 2 })} ETB`;

const STATUS_LABEL: Record<string, { text: string; color: string }> = {
  waiting: { text: "Waiting", color: "var(--c-fbbf24, #fbbf24)" },
  applied: { text: "Applied", color: "var(--c-4ade80, #4ade80)" },
  rejected: { text: "Rejected, to refund", color: "var(--c-f87171, #f87171)" },
  refunded: { text: "Refunded", color: "var(--c-94a3b8, #94a3b8)" },
};

/**
 * Renewals members paid for on the website, and new people who joined there. Nothing
 * changes (and no one is registered) until someone here applies the payment; a
 * rejected one is refunded by hand.
 */
export default function OnlinePaymentsPage() {
  const { canManageStaff } = useAuth();
  const { mode } = useCalendar();
  const cal = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);
  const [rows, setRows] = useState<OnlinePayment[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState<number | null>(null);
  const [rejecting, setRejecting] = useState<{ id: number; reason: string } | null>(null);
  const [checking, setChecking] = useState(false);

  const load = useCallback(() => {
    onlinePayments()
      .then((r) => {
        setRows(r);
        window.dispatchEvent(new Event("online-payments:changed"));
      })
      .catch((e) => setError(String(e?.message ?? e)));
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  const act = async (id: number, run: () => Promise<OnlinePayment>, done: string) => {
    setBusy(id);
    setError(null);
    setNotice(null);
    try {
      await run();
      setNotice(done);
      setRejecting(null);
      load();
    } catch (e: unknown) {
      setError(String((e as { message?: string })?.message ?? e));
    } finally {
      setBusy(null);
    }
  };

  const checkNow = async () => {
    setChecking(true);
    setError(null);
    try {
      const n = await onlinePaymentsCollect();
      setNotice(n > 0 ? `${n} new online payment${n === 1 ? "" : "s"}` : "No new online payments");
      load();
    } catch (e: unknown) {
      setError(String((e as { message?: string })?.message ?? e));
    } finally {
      setChecking(false);
    }
  };

  const date = (v: string | null) => (v ? formatDate(v, cal) : "—");

  return (
    <div style={{ padding: 20, display: "flex", flexDirection: "column", gap: 14 }}>
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12 }}>
        <div>
          <h1 style={{ margin: 0, fontSize: 20 }}>Online Payments</h1>
          <p style={{ margin: "4px 0 0", color: "var(--c-94a3b8)", fontSize: 13 }}>
            Renewals and new joins paid on the website. Apply one to start the period it paid for (a join registers the
            new member); nothing changes until you do.
          </p>
        </div>
        <button type="button" className="button ghost" onClick={checkNow} disabled={checking}>
          {checking ? "Checking…" : "Check now"}
        </button>
      </div>

      {error && <div className="card" style={{ color: "var(--c-f87171, #f87171)" }}>{error}</div>}
      {notice && <div className="card" style={{ color: "var(--c-4ade80, #4ade80)" }}>{notice}</div>}

      {!rows ? (
        <div className="card">Loading…</div>
      ) : rows.length === 0 ? (
        <div className="card" style={{ color: "var(--c-94a3b8)" }}>No online payments yet.</div>
      ) : (
        rows.map((p) => {
          const s = STATUS_LABEL[p.status] ?? { text: p.status, color: "inherit" };
          const join = p.kind === "join";
          const lapsed = p.member_status !== "active" && p.member_status !== "frozen";
          const priceChanged = p.current_price != null && Math.abs(p.current_price - p.amount) > 0.01;
          return (
            <div key={p.id} className="card" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <div style={{ display: "flex", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
                <div>
                  <div style={{ fontWeight: 600 }}>
                    {p.member_name}{" "}
                    {p.member_id != null && <span style={{ color: "var(--c-94a3b8)", fontWeight: 400 }}>#{p.member_id}</span>}
                    {join && (
                      <span style={{ marginLeft: 8, fontSize: 11, padding: "2px 8px", borderRadius: 10, background: "var(--c-1e3a8a, #1e3a8a)", color: "#bfdbfe" }}>
                        New member
                      </span>
                    )}
                  </div>
                  <div style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>
                    {p.service_name} ({p.service_period} days) · paid {date(p.paid_at)} via {p.paid_via ?? "SantimPay"}
                    {p.phone_number ? ` · ${p.phone_number}` : ""}
                  </div>
                  {join && (
                    <div style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>
                      Contact: {p.contact_phone ?? "—"}
                      {p.email ? ` · ${p.email}` : ""}
                    </div>
                  )}
                </div>
                <div style={{ textAlign: "right" }}>
                  <div style={{ fontWeight: 600 }}>{money(p.amount)}</div>
                  <div style={{ fontSize: 12, color: s.color }}>{s.text}</div>
                </div>
              </div>

              {p.status === "waiting" && (
                <>
                  <div style={{ fontSize: 13 }}>
                    {join ? (
                      <>
                        Joined on the website: applying registers them as an <b>active member from today</b> with this
                        payment recorded. Add their fingerprint and photo when they come in.
                        {p.phone_member && (
                          <div style={{ color: "var(--c-fbbf24, #fbbf24)", marginTop: 4 }}>
                            {p.phone_member} already has this phone number. If it is the same person, reject and refund
                            instead (or renew them at the desk).
                          </div>
                        )}
                      </>
                    ) : p.has_queued_renewal ? (
                      <span style={{ color: "var(--c-f87171, #f87171)" }}>
                        This member already has a renewal paid ahead; applying is refused. Reject and refund instead.
                      </span>
                    ) : lapsed ? (
                      <>Membership has ended: the new period starts <b>today</b> when you apply.</>
                    ) : (
                      <>Still active until {date(p.member_end_date)}: the new period is queued to start then.</>
                    )}
                    {priceChanged && (
                      <div style={{ color: "var(--c-fbbf24, #fbbf24)", marginTop: 4 }}>
                        The plan now costs {money(p.current_price!)}; they paid {money(p.amount)} when it was priced.
                        Applying records what they paid.
                      </div>
                    )}
                  </div>

                  {rejecting?.id === p.id ? (
                    <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
                      <input
                        className="input"
                        autoFocus
                        placeholder="Reason (the member sees it)"
                        value={rejecting.reason}
                        onChange={(e) => setRejecting({ id: p.id, reason: e.target.value })}
                        style={{ flex: 1, minWidth: 220 }}
                      />
                      <button
                        type="button"
                        className="button"
                        disabled={busy === p.id || !rejecting.reason.trim()}
                        onClick={() => act(p.id, () => onlinePaymentReject(p.id, rejecting.reason), "Rejected. Refund the member by hand, then mark it refunded.")}
                      >
                        Reject
                      </button>
                      <button type="button" className="button ghost" onClick={() => setRejecting(null)}>
                        Cancel
                      </button>
                    </div>
                  ) : (
                    <div style={{ display: "flex", gap: 8 }}>
                      <button
                        type="button"
                        className="button primary"
                        disabled={busy === p.id || (!join && p.has_queued_renewal)}
                        onClick={() =>
                          act(
                            p.id,
                            () => onlinePaymentApply(p.id),
                            join ? `${p.member_name} is now a member.` : `Applied for ${p.member_name}.`,
                          )
                        }
                      >
                        {busy === p.id ? "Applying…" : join ? "Register member" : "Apply renewal"}
                      </button>
                      {canManageStaff && (
                        <button type="button" className="button ghost" onClick={() => setRejecting({ id: p.id, reason: "" })}>
                          Reject
                        </button>
                      )}
                    </div>
                  )}
                </>
              )}

              {p.status === "rejected" && (
                <div style={{ display: "flex", gap: 8, alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", fontSize: 13 }}>
                  <span>Reason: {p.note ?? "—"}{p.decided_by ? ` · by ${p.decided_by}` : ""}</span>
                  {canManageStaff && (
                    <button
                      type="button"
                      className="button"
                      disabled={busy === p.id}
                      onClick={() => act(p.id, () => onlinePaymentRefunded(p.id), "Marked refunded.")}
                    >
                      Mark refunded
                    </button>
                  )}
                </div>
              )}

              {(p.status === "applied" || p.status === "refunded") && (
                <div style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
                  {p.status === "applied" ? "Applied" : "Refunded"} {date(p.decided_at)}
                  {p.decided_by ? ` by ${p.decided_by}` : ""} · ref {p.reference}
                </div>
              )}
            </div>
          );
        })
      )}
    </div>
  );
}

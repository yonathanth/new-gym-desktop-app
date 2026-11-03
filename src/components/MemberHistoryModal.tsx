import { useEffect, useState, useMemo } from "react";
import {
  transactionList,
  transactionReturns,
  type TransactionDto,
} from "../api/tauri";
import { formatDate } from "../utils/date";
import { useCalendar } from "../CalendarContext";
import { useAuth } from "../AuthContext";
import MemberPackageHistory from "./MemberPackageHistory";
import FinanceFromTag from "./FinanceFromTag";

interface Props {
  open: boolean;
  onClose: () => void;
  memberId: number;
  memberName: string;
}

/**
 * A member's history: every payment, and every plan, add-on and freeze with its dates.
 */
export default function MemberHistoryModal({
  open,
  onClose,
  memberId,
  memberName,
}: Props) {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);

  const [allTransactions, setAllTransactions] = useState<TransactionDto[]>([]);
  const [returnsByRefId, setReturnsByRefId] = useState<Record<number, TransactionDto[]>>({});
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [selectedTx, setSelectedTx] = useState<TransactionDto | null>(null);
  // Payment history is its own permission; without it only the packages show.
  const { can } = useAuth();
  const canPayments = can("members.payments.view");
  const [tab, setTab] = useState<"payments" | "packages">(canPayments ? "payments" : "packages");
  const [packagesReload, setPackagesReload] = useState(0);

  const fetchPayments = async () => {
    setLoading(true);
    setError(null);
    try {
      // The member's own transactions, then the reversals recorded against each one.
      // Reversals are looked up per transaction rather than by listing every reversal
      // in the ledger, which only someone allowed the whole ledger may do.
      const memberTxList = await transactionList({
        member_id: memberId,
        sort_by: "transaction_date",
        sort_order: "desc",
      });
      const originals = memberTxList.filter(
        (t) => t.transaction_type === "income" || t.transaction_type === "expense",
      );
      const returnLists = await Promise.all(
        originals.map((t) => transactionReturns(t.id).catch(() => [] as TransactionDto[])),
      );
      const seen = new Set<number>();
      const relevantReturns = [
        ...returnLists.flat(),
        ...memberTxList.filter((t) => t.transaction_type === "negative_return"),
      ].filter((r) => (seen.has(r.id) ? false : (seen.add(r.id), true)));

      // Build mapping of reference_transaction_id -> return transactions
      const returnsMap: Record<number, TransactionDto[]> = {};
      for (const ret of relevantReturns) {
        if (ret.reference_transaction_id) {
          if (!returnsMap[ret.reference_transaction_id]) {
            returnsMap[ret.reference_transaction_id] = [];
          }
          returnsMap[ret.reference_transaction_id].push(ret);
        }
      }
      setReturnsByRefId(returnsMap);

      // Combine member transactions with any relevant returns not already in memberTxList
      const existingIds = new Set(memberTxList.map((t) => t.id));
      const combined = [...memberTxList];
      for (const ret of relevantReturns) {
        if (!existingIds.has(ret.id)) {
          combined.push(ret);
        }
      }

      // Sort newest first
      combined.sort(
        (a, b) => new Date(b.transaction_date).getTime() - new Date(a.transaction_date).getTime()
      );

      setAllTransactions(combined);
    } catch (err: any) {
      console.error("Failed to load member payment history:", err);
      setError(err?.message || "Failed to load payment history");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open && memberId) {
      setSelectedTx(null);
      if (canPayments) fetchPayments();
    }
  }, [open, memberId]);

  if (!open) return null;

  // Calculate totals
  const totalPaid = allTransactions
    .filter((tx) => tx.transaction_type === "income" || tx.transaction_type === "positive_return")
    .reduce((sum, tx) => sum + (tx.amount || 0), 0);

  const totalRefunded = allTransactions
    .filter((tx) => tx.transaction_type === "negative_return" || tx.transaction_type === "expense")
    .reduce((sum, tx) => sum + (tx.amount || 0), 0);

  const netPaid = totalPaid - totalRefunded;

  // If selectedTx is a return, find the referenced parent transaction
  const referencedOriginalTx =
    selectedTx && selectedTx.reference_transaction_id
      ? allTransactions.find((t) => t.id === selectedTx.reference_transaction_id)
      : null;

  // If selectedTx is an income payment, find any returns referencing it
  const returnsForSelectedTx =
    selectedTx && returnsByRefId[selectedTx.id] ? returnsByRefId[selectedTx.id] : [];

  return (
    <div
      className="modal-backdrop"
      onClick={onClose}
      style={{
        zIndex: 9999,
        background: "rgba(var(--rgb-shade), calc(0.75 * var(--shade-k)))",
      }}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        style={{
          width: "94%",
          maxWidth: 820,
          maxHeight: "88vh",
          display: "flex",
          flexDirection: "column",
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 12,
          boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.85 * var(--shade-k)))",
          overflow: "hidden",
          color: "var(--c-ffffff)",
        }}
      >
        {/* Modal Header */}
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            padding: "18px 24px",
            borderBottom: "1px solid var(--c-27272e)",
            background: "var(--c-18181c)",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
            {selectedTx ? (
              <button
                type="button"
                className="button ghost"
                onClick={() => setSelectedTx(null)}
                style={{
                  padding: "6px 14px",
                  fontSize: 12.5,
                  display: "flex",
                  alignItems: "center",
                  gap: 6,
                  color: "var(--c-ffffff)",
                  borderColor: "var(--c-3f3f46)",
                }}
              >
                ← Back to List
              </button>
            ) : (
              <div
                style={{
                  width: 36,
                  height: 36,
                  borderRadius: 8,
                  background: "var(--c-1c1c22)",
                  border: "1px solid var(--c-2e2e38)",
                  display: "grid",
                  placeItems: "center",
                  color: "var(--c-ffffff)",
                }}
              >
                <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
                  <rect x="2" y="5" width="20" height="14" rx="2" />
                  <line x1="2" y1="10" x2="22" y2="10" />
                </svg>
              </div>
            )}

            <div>
              <h3 style={{ margin: 0, fontSize: 17, fontWeight: 700, color: "var(--c-ffffff)" }}>
                {selectedTx ? `Payment Detail · #TX-${selectedTx.id}` : "History"}
              </h3>
              <p style={{ margin: "2px 0 0", fontSize: 12.5, color: "var(--c-94a3b8)" }}>
                Member: <strong style={{ color: "var(--c-ffffff)" }}>{memberName}</strong> (ID: #{memberId})
              </p>
              <FinanceFromTag style={{ marginTop: 6 }} />
            </div>
          </div>

          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            {!selectedTx && (
              <button
                type="button"
                className="button ghost"
                onClick={tab === "payments" ? fetchPayments : () => setPackagesReload((k) => k + 1)}
                disabled={loading}
                title="Refresh"
                style={{ padding: "6px 12px", fontSize: 12, color: "var(--c-ffffff)", borderColor: "var(--c-3f3f46)" }}
              >
                {loading ? "..." : "↻ Refresh"}
              </button>
            )}
            <button
              type="button"
              className="button ghost"
              onClick={onClose}
              style={{
                fontSize: 14,
                padding: "6px 12px",
                color: "var(--c-ffffff)",
                borderColor: "var(--c-3f3f46)",
              }}
            >
              ✕
            </button>
          </div>
        </div>

        {!selectedTx && (
          <div
            role="tablist"
            style={{
              display: "flex",
              gap: 4,
              padding: "0 24px",
              borderBottom: "1px solid var(--c-27272e)",
              background: "var(--c-18181c)",
            }}
          >
            {(canPayments
              ? ([
                  ["payments", "Payments"],
                  ["packages", "Packages"],
                ] as const)
              : ([["packages", "Packages"]] as const)
            ).map(([key, label]) => (
              <button
                key={key}
                type="button"
                role="tab"
                aria-selected={tab === key}
                onClick={() => setTab(key)}
                style={{
                  background: "none",
                  border: "none",
                  borderBottom: `2px solid ${tab === key ? "var(--c-ffffff)" : "transparent"}`,
                  color: tab === key ? "var(--c-ffffff)" : "var(--c-94a3b8)",
                  fontSize: 13,
                  fontWeight: 600,
                  padding: "10px 12px",
                  cursor: "pointer",
                  marginBottom: -1,
                }}
              >
                {label}
              </button>
            ))}
          </div>
        )}

        {/* Modal Body */}
        <div style={{ padding: "20px 24px", overflowY: "auto", flex: 1 }}>
          {tab === "packages" && !selectedTx ? (
            <MemberPackageHistory memberId={memberId} reloadKey={packagesReload} />
          ) : loading && allTransactions.length === 0 ? (
            <div style={{ textAlign: "center", padding: "48px 0", color: "var(--c-94a3b8)", fontSize: 13.5 }}>
              Loading payment history...
            </div>
          ) : error ? (
            <div
              style={{
                background: "rgba(239, 68, 68, 0.12)",
                border: "1px solid rgba(239, 68, 68, 0.35)",
                color: "var(--c-fca5a5)",
                borderRadius: 8,
                padding: 16,
                fontSize: 13,
              }}
            >
              {error}
            </div>
          ) : selectedTx ? (
            /* DETAIL VIEW */
            <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
              {/* Highlight Hero Card */}
              <div
                style={{
                  background:
                    selectedTx.transaction_type === "negative_return"
                      ? "linear-gradient(135deg, rgba(239, 68, 68, 0.15) 0%, var(--c-0c0c0e) 100%)"
                      : "linear-gradient(135deg, var(--c-181820) 0%, var(--c-0c0c0e) 100%)",
                  border: `1px solid ${
                    selectedTx.transaction_type === "negative_return" ? "rgba(239, 68, 68, 0.35)" : "var(--c-2e2e38)"
                  }`,
                  borderRadius: 10,
                  padding: "20px 24px",
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                  flexWrap: "wrap",
                  gap: 16,
                }}
              >
                <div>
                  <div style={{ fontSize: 12, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em" }}>
                    {selectedTx.transaction_type === "negative_return" ? "Return Amount" : "Payment Amount"}
                  </div>
                  <div
                    style={{
                      fontSize: 26,
                      fontWeight: 800,
                      color: selectedTx.transaction_type === "negative_return" ? "var(--c-f87171)" : "var(--c-4ade80)",
                      marginTop: 4,
                    }}
                  >
                    <div>
                      {selectedTx.transaction_type === "negative_return" ? "-" : "+"}
                      {selectedTx.amount.toLocaleString(undefined, { minimumFractionDigits: 2 })} ETB
                    </div>
                    {selectedTx.original_amount != null && selectedTx.original_amount > selectedTx.amount && (
                      <div style={{ fontSize: 13, color: "var(--c-a1a1aa)", textDecoration: "line-through", fontWeight: 400, marginTop: 2 }}>
                        Original: {selectedTx.original_amount.toLocaleString(undefined, { minimumFractionDigits: 2 })} ETB
                      </div>
                    )}
                    {selectedTx.discount_code && (
                      <div style={{ marginTop: 4 }}>
                        <span
                          style={{
                            fontSize: 11.5,
                            background: "rgba(var(--rgb-green), 0.12)",
                            color: "var(--c-4ade80)",
                            padding: "2px 8px",
                            borderRadius: 4,
                            border: "1px solid rgba(var(--rgb-green), 0.3)",
                            fontWeight: 600,
                          }}
                        >
                          Discount Applied: {selectedTx.discount_code} {selectedTx.discount_amount ? `(-${selectedTx.discount_amount.toLocaleString()} ETB)` : ""}
                        </span>
                      </div>
                    )}
                  </div>
                  <div style={{ fontSize: 13, color: "var(--c-cbd5e1)", marginTop: 4 }}>
                    {selectedTx.description || "Payment"}
                  </div>
                </div>

                <div style={{ display: "flex", flexDirection: "column", alignItems: "flex-end", gap: 6 }}>
                  <span
                    style={{
                      fontSize: 12,
                      fontWeight: 700,
                      textTransform: "uppercase",
                      padding: "4px 12px",
                      borderRadius: 20,
                      background:
                        selectedTx.transaction_type === "negative_return"
                          ? "rgba(var(--rgb-red), 0.18)"
                          : selectedTx.payment_status === "paid" || selectedTx.payment_status === "completed"
                          ? "rgba(var(--rgb-green), 0.15)"
                          : "rgba(var(--rgb-amber), 0.15)",
                      color:
                        selectedTx.transaction_type === "negative_return"
                          ? "var(--c-f87171)"
                          : selectedTx.payment_status === "paid" || selectedTx.payment_status === "completed"
                          ? "var(--c-4ade80)"
                          : "var(--c-fbbf24)",
                      border: `1px solid ${
                        selectedTx.transaction_type === "negative_return"
                          ? "rgba(var(--rgb-red), 0.4)"
                          : selectedTx.payment_status === "paid" || selectedTx.payment_status === "completed"
                          ? "rgba(var(--rgb-green), 0.35)"
                          : "rgba(var(--rgb-amber), 0.35)"
                      }`,
                    }}
                  >
                    {selectedTx.transaction_type === "negative_return" ? "Negative Return" : selectedTx.payment_status || "Paid"}
                  </span>
                  <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
                    Date: {formatDate(selectedTx.transaction_date, calendar)}
                  </span>
                </div>
              </div>

              {/* If this is a Return: Link to Original Payment */}
              {selectedTx.transaction_type === "negative_return" && selectedTx.reference_transaction_id && (
                <div
                  style={{
                    background: "rgba(var(--rgb-sky), 0.05)",
                    border: "1px solid rgba(var(--rgb-sky), 0.25)",
                    borderRadius: 10,
                    padding: "14px 18px",
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    flexWrap: "wrap",
                    gap: 12,
                  }}
                >
                  <div>
                    <div style={{ fontSize: 11, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em" }}>
                      Referenced Original Payment
                    </div>
                    <div style={{ fontSize: 13.5, fontWeight: 600, color: "var(--c-ffffff)", marginTop: 2 }}>
                      Payment Transaction #TX-{selectedTx.reference_transaction_id}
                      {referencedOriginalTx && ` · ${referencedOriginalTx.description || "Subscription Payment"}`}
                    </div>
                    {referencedOriginalTx && (
                      <div style={{ fontSize: 12, color: "var(--c-cbd5e1)", marginTop: 2 }}>
                        Original Amount: {referencedOriginalTx.amount.toLocaleString(undefined, { minimumFractionDigits: 2 })} ETB · Date: {formatDate(referencedOriginalTx.transaction_date, calendar)}
                      </div>
                    )}
                  </div>

                  {referencedOriginalTx && (
                    <button
                      type="button"
                      className="button ghost"
                      onClick={() => setSelectedTx(referencedOriginalTx)}
                      style={{ fontSize: 12, padding: "5px 12px", color: "var(--c-ffffff)", borderColor: "var(--c-3f3f46)" }}
                    >
                      View Original Payment →
                    </button>
                  )}
                </div>
              )}

              {/* If this Payment has Associated Returns: Show Returns Breakdown */}
              {returnsForSelectedTx.length > 0 && (
                <div
                  style={{
                    background: "rgba(239, 68, 68, 0.05)",
                    border: "1px solid rgba(239, 68, 68, 0.25)",
                    borderRadius: 10,
                    padding: "16px 20px",
                  }}
                >
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 12 }}>
                    <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                      <span style={{ fontSize: 14 }}>↩</span>
                      <span style={{ fontSize: 14, fontWeight: 700, color: "var(--c-f87171)" }}>
                        Negative Returns / Refunds on this Payment ({returnsForSelectedTx.length})
                      </span>
                    </div>
                    <span style={{ fontSize: 12, fontWeight: 700, color: "var(--c-fca5a5)" }}>
                      Total Refunded: -{returnsForSelectedTx.reduce((s, r) => s + r.amount, 0).toLocaleString(undefined, { minimumFractionDigits: 2 })} ETB
                    </span>
                  </div>

                  <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                    {returnsForSelectedTx.map((ret) => (
                      <div
                        key={ret.id}
                        onClick={() => setSelectedTx(ret)}
                        style={{
                          background: "var(--c-141417)",
                          border: "1px solid var(--c-27272e)",
                          borderRadius: 8,
                          padding: "10px 14px",
                          display: "flex",
                          justifyContent: "space-between",
                          alignItems: "center",
                          cursor: "pointer",
                          transition: "border-color 0.15s ease",
                        }}
                        onMouseEnter={(e) => (e.currentTarget.style.borderColor = "var(--c-f87171)")}
                        onMouseLeave={(e) => (e.currentTarget.style.borderColor = "var(--c-27272e)")}
                      >
                        <div>
                          <div style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>
                            {ret.description || "Refund / Negative Return"} · <span style={{ fontFamily: "monospace", color: "var(--c-94a3b8)", fontSize: 12 }}>#TX-{ret.id}</span>
                          </div>
                          <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 2 }}>
                            Date: {formatDate(ret.transaction_date, calendar)} {ret.notes ? `· Notes: ${ret.notes}` : ""}
                          </div>
                        </div>

                        <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
                          <span style={{ fontSize: 14, fontWeight: 700, color: "var(--c-f87171)" }}>
                            -{ret.amount.toLocaleString(undefined, { minimumFractionDigits: 2 })} ETB
                          </span>
                          <span style={{ fontSize: 12, color: "var(--c-38bdf8)" }}>Inspect →</span>
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              )}

              {/* Detailed Breakdown Grid */}
              <div
                style={{
                  background: "var(--c-0c0c0e)",
                  border: "1px solid var(--c-27272e)",
                  borderRadius: 10,
                  padding: "20px 22px",
                }}
              >
                <h4 style={{ margin: "0 0 16px 0", fontSize: 14, fontWeight: 600, color: "var(--c-ffffff)" }}>
                  Transaction Information
                </h4>

                <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "16px 24px" }}>
                  <DetailItem label="Transaction ID" value={`#TX-${selectedTx.id}`} isMono />
                  <DetailItem
                    label="Transaction Type"
                    value={
                      selectedTx.transaction_type === "income"
                        ? "Income (Payment)"
                        : selectedTx.transaction_type === "negative_return"
                        ? "Negative Return (Refund)"
                        : selectedTx.transaction_type
                    }
                    accent={selectedTx.transaction_type === "negative_return" ? "var(--c-f87171)" : undefined}
                  />
                  <DetailItem
                    label="Payment Method"
                    value={selectedTx.payment_method_name || "—"}
                    accent={selectedTx.payment_method_name ? "var(--c-38bdf8)" : undefined}
                  />
                  <DetailItem
                    label="Category"
                    value={
                      selectedTx.income_category_name ||
                      (selectedTx.transaction_type === "negative_return" ? "Refund / Return" : "Membership Dues")
                    }
                  />
                  <DetailItem
                    label="Service Package"
                    value={selectedTx.service_name || "—"}
                    accent={selectedTx.service_name ? "var(--c-a78bfa)" : undefined}
                  />
                  <DetailItem
                    label="Subscription Coverage"
                    value={
                      selectedTx.subscription_period_start && selectedTx.subscription_period_end
                        ? `${formatDate(selectedTx.subscription_period_start, calendar)} → ${formatDate(
                            selectedTx.subscription_period_end,
                            calendar
                          )}`
                        : "—"
                    }
                  />
                  <DetailItem
                    label="Recorded Timestamp"
                    value={formatDate(selectedTx.created_at, calendar)}
                  />
                  <DetailItem
                    label="Vendor / Counterparty"
                    value={selectedTx.vendor || "—"}
                  />

                  {selectedTx.notes && (
                    <div style={{ gridColumn: "1 / -1", paddingTop: 6 }}>
                      <div style={{ fontSize: 11, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em", marginBottom: 3 }}>
                        Notes / Remarks
                      </div>
                      <div
                        style={{
                          fontSize: 13,
                          color: "var(--c-e2e8f0)",
                          background: "var(--c-141417)",
                          padding: "10px 14px",
                          borderRadius: 6,
                          border: "1px solid var(--c-27272e)",
                          lineHeight: 1.45,
                        }}
                      >
                        {selectedTx.notes}
                      </div>
                    </div>
                  )}

                  {selectedTx.receipt_url && (
                    <div style={{ gridColumn: "1 / -1", paddingTop: 4 }}>
                      <div style={{ fontSize: 11, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em", marginBottom: 3 }}>
                        Receipt Reference
                      </div>
                      <div style={{ fontSize: 13, color: "var(--c-38bdf8)", fontFamily: "monospace" }}>
                        {selectedTx.receipt_url}
                      </div>
                    </div>
                  )}
                </div>
              </div>
            </div>
          ) : (
            /* LIST VIEW */
            <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
              {/* Summary Highlights */}
              <div
                style={{
                  display: "grid",
                  gridTemplateColumns: "repeat(auto-fit, minmax(180px, 1fr))",
                  gap: 12,
                }}
              >
                <div
                  style={{
                    background: "var(--c-0c0c0e)",
                    border: "1px solid var(--c-27272e)",
                    borderRadius: 8,
                    padding: "12px 16px",
                  }}
                >
                  <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em" }}>
                    Net Paid
                  </div>
                  <div style={{ fontSize: 20, fontWeight: 700, color: "var(--c-4ade80)", marginTop: 4 }}>
                    {netPaid.toLocaleString(undefined, { minimumFractionDigits: 2 })} ETB
                  </div>
                </div>

                <div
                  style={{
                    background: "var(--c-0c0c0e)",
                    border: "1px solid var(--c-27272e)",
                    borderRadius: 8,
                    padding: "12px 16px",
                  }}
                >
                  <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em" }}>
                    Records Count
                  </div>
                  <div style={{ fontSize: 20, fontWeight: 700, color: "var(--c-ffffff)", marginTop: 4 }}>
                    {allTransactions.length} record{allTransactions.length === 1 ? "" : "s"}
                  </div>
                </div>

                <div
                  style={{
                    background: "var(--c-0c0c0e)",
                    border: "1px solid var(--c-27272e)",
                    borderRadius: 8,
                    padding: "12px 16px",
                  }}
                >
                  <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em" }}>
                    Latest Record
                  </div>
                  <div style={{ fontSize: 14, fontWeight: 600, color: "var(--c-ffffff)", marginTop: 8 }}>
                    {allTransactions.length > 0
                      ? formatDate(allTransactions[0].transaction_date, calendar)
                      : "—"}
                  </div>
                </div>
              </div>

              {/* Transactions List */}
              {allTransactions.length === 0 ? (
                <div
                  style={{
                    textAlign: "center",
                    padding: "50px 20px",
                    background: "var(--c-0c0c0e)",
                    border: "1px dashed var(--c-27272e)",
                    borderRadius: 10,
                  }}
                >
                  <div style={{ marginBottom: 12, color: "var(--c-64748b)" }}>
                    <svg width="32" height="32" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5">
                      <rect x="2" y="5" width="20" height="14" rx="2" />
                      <line x1="2" y1="10" x2="22" y2="10" />
                    </svg>
                  </div>
                  <div style={{ fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>
                    No payment history recorded
                  </div>
                  <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)" }}>
                    Payments generated for subscription activations, renewals, or registration fees will appear here.
                  </p>
                </div>
              ) : (
                <div
                  style={{
                    border: "1px solid var(--c-27272e)",
                    borderRadius: 8,
                    overflow: "hidden",
                    background: "var(--c-0c0c0e)",
                  }}
                >
                  <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left" }}>
                    <thead>
                      <tr
                        style={{
                          background: "var(--c-18181c)",
                          borderBottom: "1px solid var(--c-27272e)",
                          color: "var(--c-94a3b8)",
                          fontSize: 11.5,
                          textTransform: "uppercase",
                          letterSpacing: "0.05em",
                        }}
                      >
                        <th style={{ padding: "11px 16px", width: "18%", minWidth: 110 }}>Date</th>
                        <th style={{ padding: "11px 16px", width: "40%", minWidth: 200 }}>Description</th>
                        <th style={{ padding: "11px 16px", width: "16%", minWidth: 100 }}>Method</th>
                        <th style={{ padding: "11px 16px", width: "12%", minWidth: 80 }}>Status</th>
                        <th style={{ padding: "11px 16px", width: "14%", minWidth: 100, textAlign: "right" }}>Amount</th>
                      </tr>
                    </thead>
                    <tbody>
                      {allTransactions.map((tx) => {
                        const hasReturns = returnsByRefId[tx.id] && returnsByRefId[tx.id].length > 0;
                        const returnSum = hasReturns
                          ? returnsByRefId[tx.id].reduce((s, r) => s + r.amount, 0)
                          : 0;

                        return (
                          <tr
                            key={tx.id}
                            onClick={() => setSelectedTx(tx)}
                            style={{
                              borderBottom: "1px solid var(--c-1f1f26)",
                              cursor: "pointer",
                              transition: "background 0.15s ease",
                            }}
                            onMouseEnter={(e) => {
                              e.currentTarget.style.background = "rgba(var(--rgb-ov), 0.03)";
                            }}
                            onMouseLeave={(e) => {
                              e.currentTarget.style.background = "transparent";
                            }}
                          >
                            <td style={{ padding: "12px 16px", fontSize: 13, color: "var(--c-cbd5e1)" }}>
                              {formatDate(tx.transaction_date, calendar)}
                            </td>
                            <td style={{ padding: "12px 16px" }}>
                              <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                                <span
                                  style={{
                                    fontSize: 13.5,
                                    fontWeight: 600,
                                    color:
                                      tx.transaction_type === "negative_return" ? "var(--c-fca5a5)" : "var(--c-ffffff)",
                                  }}
                                >
                                  {tx.description || "Subscription Payment"}
                                </span>

                                {tx.member_id == null && tx.member_group_id != null && (
                                  <span
                                    title="Paid once for the whole group"
                                    style={{
                                      fontSize: 11,
                                      fontWeight: 600,
                                      color: "var(--c-a78bfa)",
                                      border: "1px solid color-mix(in srgb, var(--c-a78bfa) 30%, transparent)",
                                      padding: "1px 6px",
                                      borderRadius: 4,
                                    }}
                                  >
                                    Group payment{tx.group_name ? ` · ${tx.group_name}` : ""}
                                  </span>
                                )}

                                {tx.transaction_type === "negative_return" && (
                                  <span
                                    style={{
                                      fontSize: 11,
                                      fontWeight: 600,
                                      color: "var(--c-f87171)",
                                      background: "rgba(var(--rgb-red), 0.12)",
                                      border: "1px solid rgba(var(--rgb-red), 0.3)",
                                      padding: "1px 6px",
                                      borderRadius: 4,
                                    }}
                                  >
                                    ↩ Return {tx.reference_transaction_id ? `for #TX-${tx.reference_transaction_id}` : ""}
                                  </span>
                                )}

                                {hasReturns && (
                                  <span
                                    style={{
                                      fontSize: 11,
                                      fontWeight: 600,
                                      color: "var(--c-f87171)",
                                      background: "rgba(var(--rgb-red), 0.12)",
                                      border: "1px solid rgba(var(--rgb-red), 0.3)",
                                      padding: "1px 6px",
                                      borderRadius: 4,
                                    }}
                                  >
                                    ↩ Has Return (-{returnSum.toLocaleString()} ETB)
                                  </span>
                                )}
                              </div>
                              {tx.service_name && (
                                <div style={{ fontSize: 11.5, color: "var(--c-a78bfa)", marginTop: 2 }}>
                                  {tx.service_name}
                                </div>
                              )}
                            </td>
                            <td style={{ padding: "12px 16px" }}>
                              <span
                                style={{
                                  fontSize: 11.5,
                                  padding: "2px 8px",
                                  borderRadius: 4,
                                  background: "var(--c-1c1c24)",
                                  border: "1px solid var(--c-27272e)",
                                  color: "var(--c-cbd5e1)",
                                }}
                              >
                                {tx.payment_method_name || "Cash"}
                              </span>
                            </td>
                            <td style={{ padding: "12px 16px" }}>
                              <span
                                style={{
                                  fontSize: 11,
                                  fontWeight: 700,
                                  textTransform: "uppercase",
                                  padding: "2px 7px",
                                  borderRadius: 4,
                                  background:
                                    tx.transaction_type === "negative_return"
                                      ? "rgba(var(--rgb-red), 0.12)"
                                      : tx.payment_status === "paid" || tx.payment_status === "completed"
                                      ? "rgba(var(--rgb-green), 0.12)"
                                      : "rgba(var(--rgb-amber), 0.12)",
                                  color:
                                    tx.transaction_type === "negative_return"
                                      ? "var(--c-f87171)"
                                      : tx.payment_status === "paid" || tx.payment_status === "completed"
                                      ? "var(--c-4ade80)"
                                      : "var(--c-fbbf24)",
                                }}
                              >
                                {tx.transaction_type === "negative_return" ? "Return" : tx.payment_status || "Paid"}
                              </span>
                            </td>
                            <td
                              style={{
                                padding: "12px 16px",
                                textAlign: "right",
                                fontSize: 13.5,
                                fontWeight: 700,
                                color:
                                  tx.transaction_type === "negative_return" ? "var(--c-f87171)" : "var(--c-4ade80)",
                              }}
                            >
                              <div>
                                {tx.transaction_type === "negative_return" ? "-" : "+"}
                                {tx.amount.toLocaleString(undefined, { minimumFractionDigits: 2 })} ETB
                              </div>
                              {tx.original_amount != null && tx.original_amount > tx.amount && (
                                <div style={{ fontSize: 11, color: "var(--c-a1a1aa)", textDecoration: "line-through", fontWeight: 400 }}>
                                  {tx.original_amount.toLocaleString(undefined, { minimumFractionDigits: 2 })} ETB
                                </div>
                              )}
                              {tx.discount_code && (
                                <div style={{ marginTop: 2 }}>
                                  <span
                                    style={{
                                      fontSize: 10.5,
                                      background: "rgba(var(--rgb-green), 0.12)",
                                      color: "var(--c-4ade80)",
                                      padding: "1px 5px",
                                      borderRadius: 4,
                                      border: "1px solid rgba(var(--rgb-green), 0.3)",
                                      fontWeight: 600,
                                    }}
                                  >
                                    {tx.discount_code}
                                  </span>
                                </div>
                              )}
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              )}
            </div>
          )}
        </div>

        {/* Modal Footer */}
        <div
          style={{
            display: "flex",
            justifyContent: selectedTx ? "space-between" : "flex-end",
            alignItems: "center",
            padding: "14px 24px",
            borderTop: "1px solid var(--c-27272e)",
            background: "var(--c-18181c)",
          }}
        >
          {selectedTx ? (
            <button
              type="button"
              className="button ghost"
              onClick={() => setSelectedTx(null)}
              style={{ fontSize: 13, padding: "7px 14px", color: "var(--c-ffffff)", borderColor: "var(--c-3f3f46)" }}
            >
              ← Back to List
            </button>
          ) : null}

          <button
            type="button"
            className="button ghost"
            onClick={onClose}
            style={{ fontSize: 13, padding: "7px 18px", color: "var(--c-ffffff)", borderColor: "var(--c-3f3f46)" }}
          >
            Close
          </button>
        </div>
      </div>
    </div>
  );
}

function DetailItem({
  label,
  value,
  isMono,
  accent,
}: {
  label: string;
  value: string;
  isMono?: boolean;
  accent?: string;
}) {
  return (
    <div>
      <div style={{ fontSize: 11, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em", marginBottom: 3 }}>
        {label}
      </div>
      <div
        style={{
          fontSize: 13.5,
          color: accent || "var(--c-ffffff)",
          fontFamily: isMono ? "monospace" : "inherit",
          fontWeight: 600,
        }}
      >
        {value}
      </div>
    </div>
  );
}

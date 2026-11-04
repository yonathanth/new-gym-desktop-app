import { useEffect, useState } from "react";
import { discountUsage, type DiscountDto, type DiscountUsageDto } from "../api/tauri";
import { useAuth } from "../AuthContext";
import { useCalendar } from "../CalendarContext";
import { formatDate } from "../utils/date";
import FinanceFromTag from "./FinanceFromTag";

const PAGE_SIZE = 10;

function money(n: number): string {
  return `${n.toLocaleString(undefined, { maximumFractionDigits: 2 })} ETB`;
}

function Stat({ label, value, sub }: { label: string; value: string; sub?: string }) {
  return (
    <div
      style={{
        background: "var(--c-0c0c0e)",
        border: "1px solid var(--c-27272e)",
        borderRadius: 10,
        padding: "12px 14px",
        display: "grid",
        gap: 3,
      }}
    >
      <span style={{ fontSize: 20, fontWeight: 700, color: "var(--c-ffffff)" }}>{value}</span>
      <span style={{ fontSize: 11.5, color: "var(--c-94a3b8)" }}>{label}</span>
      {sub && <span style={{ fontSize: 10.5, color: "var(--c-64748b)" }}>{sub}</span>}
    </div>
  );
}

/**
 * Who used a discount: totals across every use, and a paged list of people with how
 * often each used it and how much it took off for them. Opens over the discount's
 * details.
 */
export default function DiscountUsageModal({ discount, onClose }: { discount: DiscountDto; onClose: () => void }) {
  const [page, setPage] = useState(0);
  const [data, setData] = useState<DiscountUsageDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const { mode } = useCalendar();
  const calendar = { calendar: mode as "gc" | "et" };
  // Usage totals are admin figures by default; without the permission the cards are left out.
  const canTotals = useAuth().can("discounts.usage.view");

  useEffect(() => {
    let cancelled = false;
    discountUsage(discount.id, PAGE_SIZE, page * PAGE_SIZE)
      .then((d) => !cancelled && setData(d))
      .catch((e) => !cancelled && setError(String((e as { message?: string })?.message ?? e)));
    return () => {
      cancelled = true;
    };
  }, [discount.id, page]);

  const pages = data ? Math.max(1, Math.ceil(data.people_count / PAGE_SIZE)) : 1;

  return (
    <div
      className="modal-backdrop"
      // It opens inside the discount's details; without this, closing it would also
      // close those.
      onClick={(e) => {
        e.stopPropagation();
        onClose();
      }}
      style={{ zIndex: 10001 }}
    >
      <div
        className="modal"
        onClick={(e) => e.stopPropagation()}
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 14,
          padding: 0,
          maxWidth: 640,
          width: "100%",
          maxHeight: "88vh",
          display: "flex",
          flexDirection: "column",
          overflow: "hidden",
          boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.75 * var(--shade-k)))",
        }}
      >
        <div style={{ padding: "20px 24px 14px", display: "flex", alignItems: "flex-start", gap: 12 }}>
          <div style={{ flex: 1 }}>
            <h3 style={{ margin: 0, fontSize: 16.5, fontWeight: 700, color: "var(--c-ffffff)" }}>Usage · {discount.name}</h3>
            <p style={{ margin: "3px 0 0", fontSize: 12.5, color: "var(--c-94a3b8)" }}>
              Code <span style={{ fontFamily: "monospace", color: "var(--c-e2e8f0)" }}>{discount.code}</span>. Counted from
              payments that used it; cancelled and refunded ones are left out.
            </p>
            <FinanceFromTag style={{ marginTop: 6 }} />
          </div>
          <button type="button" className="button ghost" onClick={onClose} style={{ padding: "4px 8px", fontSize: 13 }}>
            ✕
          </button>
        </div>

        {error && <div style={{ padding: "0 24px 10px", fontSize: 12.5, color: "var(--c-fca5a5)" }}>{error}</div>}

        {data && canTotals && (
          <div style={{ padding: "0 24px 14px", display: "grid", gridTemplateColumns: "repeat(3, 1fr)", gap: 10 }}>
            <Stat label="Total uses" value={String(data.total_uses)} />
            <Stat
              label="Unique members"
              value={String(data.unique_members)}
              sub={data.walk_in_uses > 0 ? `+ ${data.walk_in_uses} walk-in use${data.walk_in_uses === 1 ? "" : "s"}` : undefined}
            />
            <Stat label="Total discounted" value={money(data.total_discounted)} />
          </div>
        )}

        <div style={{ padding: "0 24px", overflowY: "auto", flex: 1 }}>
          {!data ? (
            <div style={{ padding: 20, color: "var(--c-94a3b8)", fontSize: 13 }}>{error ? "" : "Loading…"}</div>
          ) : data.people.length === 0 ? (
            <div style={{ padding: "28px 12px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
              Nobody has used this discount yet.
            </div>
          ) : (
            <table style={{ width: "100%", borderCollapse: "collapse", fontSize: 13 }}>
              <thead>
                <tr style={{ color: "var(--c-94a3b8)", fontSize: 11, textTransform: "uppercase", letterSpacing: "0.05em", textAlign: "left" }}>
                  <th style={{ padding: "8px 6px" }}>Person</th>
                  <th style={{ padding: "8px 6px", textAlign: "right" }}>Uses</th>
                  <th style={{ padding: "8px 6px", textAlign: "right" }}>Discounted</th>
                  <th style={{ padding: "8px 6px", textAlign: "right" }}>Last used</th>
                </tr>
              </thead>
              <tbody>
                {data.people.map((p) => (
                  <tr key={p.member_id ?? "walk-in"} style={{ borderTop: "1px solid var(--c-222228)" }}>
                    <td style={{ padding: "10px 6px" }}>
                      {p.member_id != null ? (
                        <button
                          type="button"
                          onClick={() => {
                            onClose();
                            window.dispatchEvent(
                              new CustomEvent("app:navigate", { detail: { route: "member_detail", id: p.member_id } })
                            );
                          }}
                          style={{ background: "none", border: "none", padding: 0, cursor: "pointer", textAlign: "left" }}
                        >
                          <div style={{ fontWeight: 600, color: "var(--c-ffffff)" }}>{p.full_name}</div>
                          <div style={{ fontSize: 11.5, color: "var(--c-64748b)" }}>
                            #{p.member_id}
                            {p.phone_number ? ` · ${p.phone_number}` : ""}
                          </div>
                        </button>
                      ) : (
                        <div style={{ fontWeight: 600, color: "var(--c-cbd5e1)" }}>{p.full_name}</div>
                      )}
                    </td>
                    <td style={{ padding: "10px 6px", textAlign: "right", fontWeight: 700, color: "var(--c-ffffff)" }}>{p.uses}</td>
                    <td style={{ padding: "10px 6px", textAlign: "right", fontFamily: "monospace", color: "var(--c-4ade80)" }}>
                      {money(p.total_discounted)}
                    </td>
                    <td style={{ padding: "10px 6px", textAlign: "right", color: "var(--c-94a3b8)", fontSize: 12 }}>
                      {p.last_used_at ? formatDate(p.last_used_at, calendar) : "—"}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>

        <div style={{ padding: "12px 24px 16px", borderTop: "1px solid var(--c-1f1f26)", display: "flex", alignItems: "center", gap: 8 }}>
          <span style={{ fontSize: 12, color: "var(--c-64748b)", flex: 1 }}>
            {data ? `Page ${page + 1} of ${pages}` : ""}
          </span>
          <button
            type="button"
            className="button ghost"
            disabled={page === 0}
            onClick={() => setPage((p) => p - 1)}
            style={{ fontSize: 12, padding: "5px 12px" }}
          >
            Previous
          </button>
          <button
            type="button"
            className="button ghost"
            disabled={!data || page + 1 >= pages}
            onClick={() => setPage((p) => p + 1)}
            style={{ fontSize: 12, padding: "5px 12px" }}
          >
            Next
          </button>
        </div>
      </div>
    </div>
  );
}

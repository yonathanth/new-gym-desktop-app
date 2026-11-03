import { useEffect, useMemo, useState } from "react";
import { priceHistory, type PriceHistoryRow } from "../api/tauri";
import { formatDate } from "../utils/date";
import { useCalendar } from "../CalendarContext";

/** SQLite's CURRENT_TIMESTAMP is UTC without a zone marker. */
function sqliteUtc(s: string): Date {
  return new Date(s.includes("T") ? s : `${s.replace(" ", "T")}Z`);
}

/**
 * What one plan, add-on or drop-in type has cost, and from when to when. An add-on's
 * variants are listed with their own prices.
 */
export default function PriceHistoryModal({
  itemType,
  itemId,
  name,
  onClose,
}: {
  itemType: "service" | "additional_service" | "usage_service";
  itemId: number;
  name: string;
  onClose: () => void;
}) {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);
  const [rows, setRows] = useState<PriceHistoryRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setLoading(true);
    priceHistory(itemType, itemId)
      .then(setRows)
      .catch((e) => setError(String(e?.message ?? e)))
      .finally(() => setLoading(false));
  }, [itemType, itemId]);

  const day = (s: string) => formatDate(sqliteUtc(s), calendar);
  const showVariant = rows.some((r) => r.variant_name);

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal"
        onClick={(e) => e.stopPropagation()}
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 12,
          padding: 24,
          maxWidth: 620,
          width: "100%",
          maxHeight: "80vh",
          display: "flex",
          flexDirection: "column",
          boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.8 * var(--shade-k)))",
        }}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 14 }}>
          <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>Price history: {name}</h3>
          <button className="button ghost" onClick={onClose} style={{ fontSize: 12, padding: "4px 10px" }}>
            Close
          </button>
        </div>

        {error && <div style={{ marginBottom: 12, fontSize: 13, color: "var(--c-f87171)" }}>{error}</div>}

        <div style={{ overflowY: "auto", flex: 1, border: "1px solid var(--c-1f1f26)", borderRadius: 8 }}>
          {loading ? (
            <div style={{ padding: 20, fontSize: 13, color: "var(--c-94a3b8)" }}>Loading…</div>
          ) : rows.length === 0 ? (
            <div style={{ padding: 20, fontSize: 13, color: "var(--c-94a3b8)" }}>No price recorded yet.</div>
          ) : (
            <table style={{ width: "100%", borderCollapse: "collapse", fontSize: 13 }}>
              <thead>
                <tr style={{ textAlign: "left", color: "var(--c-94a3b8)", fontSize: 11, textTransform: "uppercase" }}>
                  {showVariant && <th style={{ padding: "8px 12px" }}>Option</th>}
                  <th style={{ padding: "8px 12px" }}>Price</th>
                  <th style={{ padding: "8px 12px" }}>From</th>
                  <th style={{ padding: "8px 12px" }}>To</th>
                  <th style={{ padding: "8px 12px" }}>Set by</th>
                </tr>
              </thead>
              <tbody>
                {rows.map((r) => (
                  <tr key={r.id} style={{ borderTop: "1px solid var(--c-1f1f26)" }}>
                    {showVariant && (
                      <td style={{ padding: "8px 12px", color: "var(--c-cbd5e1)" }}>{r.variant_name ?? "Base price"}</td>
                    )}
                    <td style={{ padding: "8px 12px", color: "var(--c-ffffff)", fontWeight: 600, fontFamily: "monospace" }}>
                      {r.price.toLocaleString()} ETB
                    </td>
                    <td style={{ padding: "8px 12px", color: "var(--c-cbd5e1)" }}>
                      {r.valid_from ? day(r.valid_from) : `Before ${day(r.recorded_at)}`}
                    </td>
                    <td style={{ padding: "8px 12px", color: r.valid_to ? "var(--c-cbd5e1)" : "var(--c-4ade80)" }}>
                      {r.valid_to ? day(r.valid_to) : "Current"}
                    </td>
                    <td style={{ padding: "8px 12px", color: "var(--c-94a3b8)" }}>{r.changed_by ?? "—"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
        <p style={{ margin: "12px 0 0", fontSize: 11.5, color: "var(--c-94a3b8)" }}>
          "Before" means the price was already set when price history began being recorded on this computer.
        </p>
      </div>
    </div>
  );
}

import { useEffect, useMemo, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { useCalendar } from "../CalendarContext";
import {
  inventorySales,
  reportsFinancialTables,
  type ItemSalesDto,
  type ReportSegmentInput,
  type ReportTableDto,
} from "../api/tauri";
import { describeQty, INVENTORY_ENABLED } from "../utils/inventory";
import {
  ethiopianMonthDays,
  ethiopianToGregorianParts,
  formatDateForExport,
  formatDateTimeForExport,
  gregorianToEthiopianParts,
} from "../utils/date";
import FinanceFromTag from "../components/FinanceFromTag";

type ReportPeriod = "today" | "week" | "month" | "year";

function utcDate(y: number, m0: number, d: number, hh = 0, mm = 0, ss = 0, ms = 0) {
  return new Date(Date.UTC(y, m0, d, hh, mm, ss, ms));
}

function startOfUtcDay(d: Date) {
  return utcDate(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), 0, 0, 0, 0);
}
function endOfUtcDay(d: Date) {
  return utcDate(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), 23, 59, 59, 999);
}

function labelForDay(d: Date, calendar: { calendar: "gc" | "et" }) {
  // Numeric-only labels (avoids Amharic month names)
  return formatDateForExport(d, calendar);
}

function buildSegments(
  period: ReportPeriod,
  calendarMode: "gc" | "et"
): ReportSegmentInput[] {
  const now = new Date();
  const calendar = { calendar: calendarMode };
  const today = startOfUtcDay(now);

  if (period === "today") {
    return [
      {
        label: "Today",
        start_date: today.toISOString(),
        end_date: endOfUtcDay(today).toISOString(),
      },
    ];
  }

  if (period === "week") {
    // Monday-start week based on UTC day-of-week.
    const day = today.getUTCDay(); // 0=Sun..6=Sat
    const diffToMonday = day === 0 ? -6 : 1 - day;
    const monday = utcDate(
      today.getUTCFullYear(),
      today.getUTCMonth(),
      today.getUTCDate() + diffToMonday
    );

    const days: ReportSegmentInput[] = [];
    for (let i = 0; i < 7; i++) {
      const d = utcDate(monday.getUTCFullYear(), monday.getUTCMonth(), monday.getUTCDate() + i);
      days.push({
        label: labelForDay(d, calendar),
        start_date: startOfUtcDay(d).toISOString(),
        end_date: endOfUtcDay(d).toISOString(),
      });
    }
    days.push({
      label: "Total Week",
      start_date: days[0].start_date,
      end_date: days[6].end_date,
    });
    return days;
  }

  if (period === "month") {
    const segments: ReportSegmentInput[] = [];

    if (calendarMode === "gc") {
      const y = today.getUTCFullYear();
      const m0 = today.getUTCMonth();
      const first = utcDate(y, m0, 1);
      const nextMonth = utcDate(y, m0 + 1, 1);
      const daysInMonth = Math.round((nextMonth.getTime() - first.getTime()) / (24 * 3600 * 1000));

      for (let d = 1; d <= daysInMonth; d++) {
        const dayDate = utcDate(y, m0, d);
        segments.push({
          label: labelForDay(dayDate, calendar),
          start_date: startOfUtcDay(dayDate).toISOString(),
          end_date: endOfUtcDay(dayDate).toISOString(),
        });
      }
    } else {
      const et = gregorianToEthiopianParts(today);
      const daysInEtMonth = ethiopianMonthDays(et.year, et.month);
      for (let d = 1; d <= daysInEtMonth; d++) {
        const gc = ethiopianToGregorianParts(et.year, et.month, d);
        const dayDate = utcDate(gc.year, gc.month - 1, gc.day);
        segments.push({
          label: labelForDay(dayDate, calendar),
          start_date: startOfUtcDay(dayDate).toISOString(),
          end_date: endOfUtcDay(dayDate).toISOString(),
        });
      }
    }

    segments.push({
      label: "Total Month",
      start_date: segments[0]?.start_date ?? today.toISOString(),
      end_date: segments[segments.length - 1]?.end_date ?? endOfUtcDay(today).toISOString(),
    });
    return segments;
  }

  // year
  const segments: ReportSegmentInput[] = [];
  if (calendarMode === "gc") {
    const y = today.getUTCFullYear();
    for (let m0 = 0; m0 < 12; m0++) {
      const first = utcDate(y, m0, 1);
      const next = utcDate(y, m0 + 1, 1);
      const end = new Date(next.getTime() - 1);
      segments.push({
        label: `${y}-${String(m0 + 1).padStart(2, "0")}`,
        start_date: first.toISOString(),
        end_date: end.toISOString(),
      });
    }
  } else {
    const etNow = gregorianToEthiopianParts(today);
    const etYear = etNow.year;
    for (let m = 1; m <= 13; m++) {
      const gcStart = ethiopianToGregorianParts(etYear, m, 1);
      const daysIn = ethiopianMonthDays(etYear, m);
      const gcEnd = ethiopianToGregorianParts(etYear, m, daysIn);
      const start = utcDate(gcStart.year, gcStart.month - 1, gcStart.day);
      const end = endOfUtcDay(utcDate(gcEnd.year, gcEnd.month - 1, gcEnd.day));
      segments.push({
        label: `ET ${etYear}-${String(m).padStart(2, "0")}`,
        start_date: start.toISOString(),
        end_date: end.toISOString(),
      });
    }
  }
  segments.push({
    label: "Total Year",
    start_date: segments[0].start_date,
    end_date: segments[segments.length - 1].end_date,
  });
  return segments;
}

function money(v: number) {
  if (!Number.isFinite(v)) return "0.00";
  return v.toFixed(2);
}

export default function ReportsPage() {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);
  const [period, setPeriod] = useState<ReportPeriod>("today");
  const [tables, setTables] = useState<ReportTableDto[]>([]);
  const [stockSales, setStockSales] = useState<ItemSalesDto[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const segments = useMemo(() => buildSegments(period, mode as "gc" | "et"), [period, mode]);

  useEffect(() => {
    let mounted = true;
    (async () => {
      setLoading(true);
      setError(null);
      try {
        const res = await reportsFinancialTables(segments);
        if (!mounted) return;
        setTables(res);
        // The same income, by product: what the inventory column above is made of.
        const from = segments.map((s) => s.start_date).sort()[0];
        const to = segments.map((s) => s.end_date).sort().slice(-1)[0];
        const sold = !INVENTORY_ENABLED
          ? []
          : await inventorySales(from, to).catch(() => [] as ItemSalesDto[]);
        if (mounted) setStockSales(sold);
      } catch (e: any) {
        if (!mounted) return;
        setError(e?.message || "Failed to load reports");
      } finally {
        if (mounted) setLoading(false);
      }
    })();
    return () => {
      mounted = false;
    };
  }, [segments]);

  const displayTables = useMemo(() => {
    const compact = (t: ReportTableDto): ReportTableDto => {
      // Compute totals from matrix (more reliable than trusting precomputed totals)
      const rowTotalsFromValues = (t.values || []).map((row) =>
        (row || []).reduce((a, b) => a + (Number.isFinite(b) ? b : 0), 0)
      );
      const colTotalsFromValues = (t.columns || []).map((_, cIdx) =>
        (t.values || []).reduce((a, row) => a + (Number.isFinite(row?.[cIdx]) ? (row?.[cIdx] as number) : 0), 0)
      );

      const eps = 0.0000001;
      const rowKeep = rowTotalsFromValues.map((v) => Math.abs(v) > eps);
      const colKeep = colTotalsFromValues.map((v) => Math.abs(v) > eps);

      const keptRowIdx: number[] = [];
      for (let i = 0; i < rowKeep.length; i++) if (rowKeep[i]) keptRowIdx.push(i);
      const keptColIdx: number[] = [];
      for (let i = 0; i < colKeep.length; i++) if (colKeep[i]) keptColIdx.push(i);

      // Fully empty segment: return an empty table (UI/CSV will render "No transactions")
      if (keptRowIdx.length === 0 || keptColIdx.length === 0) {
        return {
          ...t,
          columns: [],
          rows: [],
          values: [],
          row_totals: [],
          col_totals: [],
          grand_total: 0,
        };
      }

      const rows = keptRowIdx.map((i) => t.rows[i]);
      const columns = keptColIdx.map((i) => t.columns[i]);
      const values = keptRowIdx.map((r) => keptColIdx.map((c) => (t.values[r]?.[c] ?? 0)));
      const row_totals = values.map((row) => row.reduce((a, b) => a + (Number.isFinite(b) ? b : 0), 0));
      const col_totals = columns.map((_, cIdx) => values.reduce((a, row) => a + (Number.isFinite(row?.[cIdx]) ? (row?.[cIdx] as number) : 0), 0));
      const grand_total = row_totals.reduce((a, b) => a + b, 0);

      return {
        ...t,
        columns,
        rows,
        values,
        row_totals,
        col_totals,
        grand_total,
      };
    };

    return tables.map(compact);
  }, [tables]);

  const handleExportCsv = async () => {
    const now = new Date();
    const generatedAt = formatDateTimeForExport(now, calendar);
    const lines: string[] = [];
    lines.push(`"FINANCIAL REPORTS"`);
    lines.push(`"Generated: ${generatedAt}"`);
    lines.push(`"Period: ${period}"`);
    lines.push("");

    displayTables.forEach((t, idx) => {
      lines.push(`"${t.label}"`);
      const range = `${formatDateForExport(t.start_date, calendar)} -> ${formatDateForExport(
        t.end_date,
        calendar
      )}`;
      lines.push(`"Range: ${range}"`);

      if (t.columns.length === 0 || t.rows.length === 0) {
        lines.push(`"No transactions"`);
        if (idx < displayTables.length - 1) lines.push("");
        return;
      }

      const header = ["Payment Method", ...t.columns.map((c) => c.label), "Total"];
      lines.push(header.map((h) => `"${h.replace(/"/g, '""')}"`).join(","));

      t.rows.forEach((r, rIdx) => {
        const rowVals = t.values[rIdx] || [];
        const row = [
          r.label,
          ...rowVals.map((v) => money(v)),
          money(t.row_totals[rIdx] || 0),
        ];
        lines.push(row.map((c) => `"${String(c).replace(/"/g, '""')}"`).join(","));
      });

      const totalsRow = [
        "Total",
        ...(t.col_totals || []).map((v) => money(v)),
        money(t.grand_total || 0),
      ];
      lines.push(totalsRow.map((c) => `"${String(c).replace(/"/g, '""')}"`).join(","));

      if (idx < displayTables.length - 1) lines.push("");
    });

    const csv = lines.join("\n") + "\n";

    const savePath = await save({
      title: "Save Reports CSV",
      defaultPath: `reports-${period}-${now.toISOString().slice(0, 10)}.csv`,
      filters: [{ name: "CSV", extensions: ["csv"] }],
    });
    if (savePath) {
      await writeFile(savePath, new TextEncoder().encode(csv));
    }
  };

  return (
    <div className="panel" style={{ display: "grid", gap: 12 }}>
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
        {(["today", "week", "month", "year"] as ReportPeriod[]).map((p) => (
          <button
            key={p}
            className="button"
            style={{
              background: period === p ? "var(--color-primary)" : "var(--color-surface-2)",
              border: "1px solid var(--c-2b2b2b)",
              color: period === p ? "var(--c-ffffff)" : "var(--color-text)",
            }}
            onClick={() => setPeriod(p)}
          >
            {p === "today" ? "Today" : p === "week" ? "This Week" : p === "month" ? "This Month" : "This Year"}
          </button>
        ))}
        <FinanceFromTag />

        <button
          className="button"
          style={{ marginLeft: "auto", border: "1px solid var(--c-2b2b2b)" }}
          onClick={handleExportCsv}
          disabled={loading || tables.length === 0}
        >
          Export CSV
        </button>
      </div>

      {loading ? (
        <div style={{ display: "grid", placeItems: "center", height: 200, color: "var(--color-muted)" }}>
          Loading…
        </div>
      ) : error ? (
        <div style={{ color: "var(--c-d44949)" }}>{error}</div>
      ) : (
        <div style={{ display: "grid", gap: 14 }}>
          {displayTables.map((t) => (
            <div
              key={t.label}
              style={{
                background: "var(--color-surface-2)",
                borderRadius: 12,
                padding: 12,
                border: "1px solid var(--c-2b2b2b)",
                overflow: "auto",
              }}
            >
              <div style={{ display: "flex", justifyContent: "space-between", gap: 12, marginBottom: 10 }}>
                <div style={{ fontWeight: 700 }}>{t.label}</div>
                <div style={{ color: "var(--color-muted)", fontSize: 12 }}>
                  {formatDateForExport(t.start_date, calendar)} → {formatDateForExport(t.end_date, calendar)}
                </div>
              </div>

              {t.columns.length === 0 || t.rows.length === 0 ? (
                <div style={{ color: "var(--color-muted)", padding: 10 }}>No transactions</div>
              ) : (
              <table style={{ width: "100%", borderCollapse: "collapse", fontSize: 12 }}>
                <thead>
                  <tr>
                    <th style={{ textAlign: "left", padding: 8, borderBottom: "1px solid var(--c-2b2b2b)", position: "sticky", left: 0, background: "var(--color-surface-2)" }}>
                      Payment Method
                    </th>
                    {t.columns.map((c) => (
                      <th key={c.key} style={{ textAlign: "right", padding: 8, borderBottom: "1px solid var(--c-2b2b2b)" }}>
                        {c.label}
                      </th>
                    ))}
                    <th style={{ textAlign: "right", padding: 8, borderBottom: "1px solid var(--c-2b2b2b)" }}>Total</th>
                  </tr>
                </thead>
                <tbody>
                  {t.rows.map((r, rIdx) => (
                    <tr key={r.label}>
                      <td style={{ padding: 8, borderBottom: "1px solid var(--c-222222)", position: "sticky", left: 0, background: "var(--color-surface-2)" }}>
                        {r.label}
                      </td>
                      {(t.values[rIdx] || []).map((v, cIdx) => (
                        <td key={cIdx} style={{ textAlign: "right", padding: 8, borderBottom: "1px solid var(--c-222222)" }}>
                          {money(v)}
                        </td>
                      ))}
                      <td style={{ textAlign: "right", padding: 8, borderBottom: "1px solid var(--c-222222)", fontWeight: 700 }}>
                        {money(t.row_totals[rIdx] || 0)}
                      </td>
                    </tr>
                  ))}
                  <tr>
                    <td style={{ padding: 8, borderTop: "2px solid var(--c-2b2b2b)", fontWeight: 700, position: "sticky", left: 0, background: "var(--color-surface-2)" }}>
                      Total
                    </td>
                    {(t.col_totals || []).map((v, i) => (
                      <td key={i} style={{ textAlign: "right", padding: 8, borderTop: "2px solid var(--c-2b2b2b)", fontWeight: 700 }}>
                        {money(v)}
                      </td>
                    ))}
                    <td style={{ textAlign: "right", padding: 8, borderTop: "2px solid var(--c-2b2b2b)", fontWeight: 800 }}>
                      {money(t.grand_total || 0)}
                    </td>
                  </tr>
                </tbody>
              </table>
              )}
            </div>
          ))}
          {stockSales.length > 0 && (
            <div
              style={{
                background: "var(--color-surface-2)",
                borderRadius: 12,
                padding: 12,
                border: "1px solid var(--c-2b2b2b)",
                overflow: "auto",
              }}
            >
              <div style={{ fontWeight: 700, marginBottom: 4 }}>Inventory sales by product</div>
              <div style={{ color: "var(--color-muted)", fontSize: 12, marginBottom: 10 }}>
                Booked from staff stock reports; already included above under "Inventory sales".
              </div>
              <table style={{ width: "100%", borderCollapse: "collapse", fontSize: 12 }}>
                <thead>
                  <tr>
                    {["Product", "Sold", "Reports", "Amount"].map((h, i) => (
                      <th key={h} style={{ textAlign: i === 0 ? "left" : "right", padding: 8, borderBottom: "1px solid var(--c-2b2b2b)" }}>
                        {h}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {stockSales.map((s) => (
                    <tr key={s.item_id}>
                      <td style={{ padding: 8, borderBottom: "1px solid var(--c-222222)" }}>{s.item_name}</td>
                      <td style={{ textAlign: "right", padding: 8, borderBottom: "1px solid var(--c-222222)" }}>{describeQty(s.sold_qty, s)}</td>
                      <td style={{ textAlign: "right", padding: 8, borderBottom: "1px solid var(--c-222222)" }}>{s.reports}</td>
                      <td style={{ textAlign: "right", padding: 8, borderBottom: "1px solid var(--c-222222)", fontWeight: 700 }}>{money(s.amount)}</td>
                    </tr>
                  ))}
                  <tr>
                    <td style={{ padding: 8, borderTop: "2px solid var(--c-2b2b2b)", fontWeight: 700 }} colSpan={3}>
                      Total
                    </td>
                    <td style={{ textAlign: "right", padding: 8, borderTop: "2px solid var(--c-2b2b2b)", fontWeight: 800 }}>
                      {money(stockSales.reduce((a, s) => a + s.amount, 0))}
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          )}
        </div>
      )}
    </div>
  );
}



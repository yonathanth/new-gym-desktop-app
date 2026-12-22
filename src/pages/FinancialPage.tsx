import { useCallback, useEffect, useMemo, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { PDFDocument, StandardFonts, rgb } from "pdf-lib";
import {
  transactionList,
  paymentMethodList,
  incomeCategoryList,
  expenseCategoryList,
  serviceList,
  financeCutGetActive,
  transactionSummary,
  type TransactionSummaryGroup,
  type TransactionDto,
  type TransactionListParams,
  type PaymentMethodDto,
  type IncomeCategoryDto,
  type ExpenseCategoryDto,
  type ServiceDto,
  type FinanceCutDto,
} from "../api/tauri";
import { formatDate, parseInputToISO, formatDateForExport, formatDateTimeForExport } from "../utils/date";
import { useCalendar } from "../CalendarContext";
import { useMemberSearch } from "../hooks/useMemberSearch";
import { useAuth } from "../AuthContext";
import TransactionModal from "../components/TransactionModal";
import ReturnModal from "../components/ReturnModal";
import CorrectDetailsModal from "../components/CorrectDetailsModal";
import UndoReversalModal from "../components/UndoReversalModal";
import {
  financeDataSince,
  transactionGet,
  transactionNoteCounts,
  transactionReturns,
  transactionReversalUndoState,
  type FinanceDataSince,
  type ReversalUndoDto,
} from "../api/tauri";
import TransactionNotes from "../components/TransactionNotes";
import FinanceFromTag from "../components/FinanceFromTag";

const periods = [
  { value: "allTime", label: "All Time" },
  { value: "today", label: "Today" },
  { value: "week", label: "Last 7 Days" },
  { value: "month", label: "Last 30 Days" },
  { value: "year", label: "Last 365 Days" },
  { value: "thisWeek", label: "This Week" },
  { value: "thisMonth", label: "This Month" },
  { value: "thisYear", label: "This Year" },
  { value: "custom", label: "Custom Range" },
] as const;

type PeriodValue = (typeof periods)[number]["value"];
type FinancialTab = "all" | "income" | "expense";

// Helper functions for calendar-aware date calculations
function getStartOfWeek(date: Date, _calendar: "gc" | "et"): Date {
  const d = new Date(date);
  const day = d.getDay();
  const diff = d.getDate() - day + (day === 0 ? -6 : 1);
  d.setDate(diff);
  d.setHours(0, 0, 0, 0);
  return d;
}

function getStartOfMonth(date: Date, calendar: "gc" | "et"): Date {
  if (calendar === "gc") {
    const d = new Date(date);
    d.setDate(1);
    d.setHours(0, 0, 0, 0);
    return d;
  } else {
    const jd = gregorianToJulianDay(date.getFullYear(), date.getMonth() + 1, date.getDate());
    const et = julianDayToEthiopian(jd);
    const etFirstDayJd = ethiopianToJulianDay(et.year, et.month, 1);
    const gc = julianDayToGregorian(etFirstDayJd);
    const d = new Date(Date.UTC(gc.year, gc.month - 1, gc.day));
    d.setHours(0, 0, 0, 0);
    return d;
  }
}

function getStartOfYear(date: Date, calendar: "gc" | "et"): Date {
  if (calendar === "gc") {
    const d = new Date(date);
    d.setMonth(0, 1);
    d.setHours(0, 0, 0, 0);
    return d;
  } else {
    const jd = gregorianToJulianDay(date.getFullYear(), date.getMonth() + 1, date.getDate());
    const et = julianDayToEthiopian(jd);
    const etFirstDayJd = ethiopianToJulianDay(et.year, 1, 1);
    const gc = julianDayToGregorian(etFirstDayJd);
    const d = new Date(Date.UTC(gc.year, gc.month - 1, gc.day));
    d.setHours(0, 0, 0, 0);
    return d;
  }
}

const ETHIOPIAN_EPOCH_JULIAN_DAY = 1724221;

function gregorianToJulianDay(year: number, month: number, day: number): number {
  if (month <= 2) {
    year -= 1;
    month += 12;
  }
  const a = Math.floor(year / 100);
  const b = 2 - a + Math.floor(a / 4);
  return (
    Math.floor(365.25 * (year + 4716)) +
    Math.floor(30.6001 * (month + 1)) +
    day +
    b -
    1524
  );
}

function julianDayToEthiopian(jd: number): { year: number; month: number; day: number } {
  const epochOffset = jd - ETHIOPIAN_EPOCH_JULIAN_DAY;
  const year = Math.floor(epochOffset / 365.25) + 1;
  const yearStart = (year - 1) * 365 + Math.floor((year - 1) / 4);
  const dayOfYear = epochOffset - yearStart + 1;

  let month: number;
  let day: number;

  if (dayOfYear <= 360) {
    month = Math.floor((dayOfYear - 1) / 30) + 1;
    day = ((dayOfYear - 1) % 30) + 1;
  } else {
    month = 13;
    day = dayOfYear - 360;
  }

  return { year, month, day };
}

function ethiopianToJulianDay(year: number, month: number, day: number): number {
  const yearOffset = (year - 1) * 365 + Math.floor((year - 1) / 4);
  const dayOffset = month <= 12 ? (month - 1) * 30 + day : 360 + day;
  return ETHIOPIAN_EPOCH_JULIAN_DAY + yearOffset + dayOffset - 1;
}

function julianDayToGregorian(jd: number): { year: number; month: number; day: number } {
  const a = jd + 32044;
  const b = Math.floor((4 * a + 3) / 146097);
  const c = a - Math.floor((146097 * b) / 4);
  const d = Math.floor((4 * c + 3) / 1461);
  const e = c - Math.floor((1461 * d) / 4);
  const m = Math.floor((5 * e + 2) / 153);

  const day = e - Math.floor((153 * m + 2) / 5) + 1;
  const month = m + 3 - 12 * Math.floor(m / 10);
  const year = 100 * b + d - 4800 + Math.floor(m / 10);

  return {
    year: Math.floor(year),
    month: Math.floor(month),
    day: Math.floor(day),
  };
}

export interface TransactionCutDetail {
  cut_id: number;
  name: string;
  cut_type: "percentage" | "flat";
  value: number;
  amount: number;
}

export interface ComputedTransactionBreakdown {
  gross: number;
  appliedCuts: TransactionCutDetail[];
  totalCuts: number;
  net: number;
}

export function computeTransactionCuts(
  tx: Pick<TransactionDto, "transaction_type" | "amount" | "service_id" | "additional_service_id" | "usage_service_id"> & {
    reference_transaction_id?: number | null;
    undoes_reversal?: boolean;
  },
  activeCuts: FinanceCutDto[]
): ComputedTransactionBreakdown {
  const isIncome = tx.transaction_type === "income" || tx.transaction_type === "positive_return";
  // An undone reversal books the amount again; its cuts were taken on the original.
  const undoes = tx.undoes_reversal || (tx.transaction_type === "income" && tx.reference_transaction_id != null);
  if (!isIncome || undoes || activeCuts.length === 0 || tx.amount <= 0) {
    return {
      gross: tx.amount,
      appliedCuts: [],
      totalCuts: 0,
      net: tx.amount,
    };
  }

  const gross = tx.amount;
  let totalCuts = 0;
  const appliedCuts: TransactionCutDetail[] = [];

  for (const cut of activeCuts) {
    if (!cut.is_active) continue;

    const isMatch =
      cut.applies_to_all ||
      (cut.targets &&
        cut.targets.some((t) => {
          if (t.target_type === "membership" && tx.service_id === t.target_id) return true;
          if (t.target_type === "addon" && tx.additional_service_id === t.target_id) return true;
          if (t.target_type === "drop_in" && tx.usage_service_id === t.target_id) return true;
          return false;
        }));

    if (isMatch) {
      const deduction =
        cut.cut_type === "percentage"
          ? Math.round(((gross * cut.value) / 100) * 100) / 100
          : Math.min(cut.value, gross);

      totalCuts += deduction;
      appliedCuts.push({
        cut_id: cut.id,
        name: cut.name,
        cut_type: cut.cut_type,
        value: cut.value,
        amount: deduction,
      });
    }
  }

  const totalCutsRounded = Math.round(totalCuts * 100) / 100;
  const net = Math.max(0, Math.round((gross - totalCutsRounded) * 100) / 100);

  return {
    gross,
    appliedCuts,
    totalCuts: totalCutsRounded,
    net,
  };
}

export default function FinancialPage() {
  const [activeTab, setActiveTab] = useState<FinancialTab>("all");
  const [selectedPeriod, setSelectedPeriod] = useState<PeriodValue>("today");
  const [transactions, setTransactions] = useState<TransactionDto[]>([]);
  // Notes per listed transaction, for the marker beside the description.
  const [noteCounts, setNoteCounts] = useState<Record<number, number>>({});
  const loadNoteCounts = useCallback((txs: TransactionDto[]) => {
    if (txs.length === 0) return setNoteCounts({});
    transactionNoteCounts(txs.map((t) => t.id))
      .then(setNoteCounts)
      .catch(() => setNoteCounts({}));
  }, []);
  const [summaryGroups, setSummaryGroups] = useState<TransactionSummaryGroup[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [showTransactionModal, setShowTransactionModal] = useState(false);
  const [addKind, setAddKind] = useState<"income" | "expense">("income");
  const [detailsTransaction, setDetailsTransaction] = useState<TransactionDto | null>(null);
  // Returns recorded against the open record, or the record a return belongs to.
  const [detailReturns, setDetailReturns] = useState<TransactionDto[]>([]);
  const [detailOriginal, setDetailOriginal] = useState<TransactionDto | null>(null);
  const [returnFor, setReturnFor] = useState<TransactionDto | null>(null);
  // Payment method, category or description put right; never the amount or date.
  const [correctFor, setCorrectFor] = useState<TransactionDto | null>(null);
  const [undoFor, setUndoFor] = useState<TransactionDto | null>(null);
  // Undo state of the reversals in view, by the reversal's id.
  const [undoStates, setUndoStates] = useState<Record<number, ReversalUndoDto>>({});
  const [refreshKey, setRefreshKey] = useState(0);
  const [page, setPage] = useState(0);
  const [limit, setLimit] = useState(20);
  const [exporting, setExporting] = useState(false);
  const [showExportMenu, setShowExportMenu] = useState(false);
  const [activeCuts, setActiveCuts] = useState<FinanceCutDto[]>([]);

  // Filters
  const [filterType, setFilterType] = useState<"all" | "income" | "expense" | "positive_return" | "negative_return">("all");
  const [filterStartDate, setFilterStartDate] = useState<string>("");
  const [filterEndDate, setFilterEndDate] = useState<string>("");
  const [filterMemberId, setFilterMemberId] = useState<number | "all">("all");
  const [filterMemberSearch, setFilterMemberSearch] = useState<string>("");
  const [showMemberDropdown, setShowMemberDropdown] = useState(false);
  const { results: memberMatches } = useMemberSearch(filterMemberSearch, { enabled: showMemberDropdown, limit: 15 });
  const [filterPaymentMethodId, setFilterPaymentMethodId] = useState<number | "all">("all");
  const [filterServiceId, setFilterServiceId] = useState<number | "all">("all");

  // Sorting
  const [sortBy, setSortBy] = useState<"id" | "date" | "amount" | "type" | "description">("id");
  const [sortOrder, setSortOrder] = useState<"asc" | "desc">("desc");

  const handleSort = (key: "id" | "date" | "amount" | "type" | "description") => {
    if (sortBy === key) {
      setSortOrder(sortOrder === "asc" ? "desc" : "asc");
    } else {
      setSortBy(key);
      setSortOrder("desc");
    }
    setPage(0);
  };

  // Lookup data
  const [paymentMethods, setPaymentMethods] = useState<PaymentMethodDto[]>([]);
  const [incomeCategories, setIncomeCategories] = useState<IncomeCategoryDto[]>([]);
  const [expenseCategories, setExpenseCategories] = useState<ExpenseCategoryDto[]>([]);
  const [services, setServices] = useState<ServiceDto[]>([]);

  const { can } = useAuth();
  // Any date range with totals; today with totals; or only today's own entries. The
  // backend narrows every query to the same scope, so these only shape the screen.
  const isManager = can("finance.view.range");
  const canTotals = isManager || can("finance.view.today");
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);

  // Where the records on file begin, so a ledger cleared by an admin does not read as
  // the gym's whole history.
  const [dataSince, setDataSince] = useState<FinanceDataSince | null>(null);
  useEffect(() => {
    financeDataSince().then(setDataSince).catch(() => setDataSince(null));
  }, [refreshKey]);

  // Without the range permission, today only
  useEffect(() => {
    if (!isManager) {
      setSelectedPeriod("today");
      setFilterStartDate("");
      setFilterEndDate("");
    }
  }, [isManager]);

  // Tab change handler
  const handleTabChange = (tab: FinancialTab) => {
    setActiveTab(tab);
    if (tab === "income") {
      setFilterType("income");
    } else if (tab === "expense") {
      setFilterType("expense");
    } else {
      setFilterType("all");
    }
    setPage(0);
  };

  // Base date range for quick period selector
  const baseDateRange = useMemo(() => {
    const now = new Date();
    let start: Date;
    const end: Date = new Date(now);
    end.setHours(23, 59, 59, 999);

    const activePeriod = !isManager ? "today" : selectedPeriod;

    switch (activePeriod) {
      case "allTime":
        start = new Date(2000, 0, 1);
        start.setHours(0, 0, 0, 0);
        break;
      case "today":
        start = new Date(now);
        start.setHours(0, 0, 0, 0);
        break;
      case "week":
        start = new Date(now);
        start.setDate(now.getDate() - 7);
        start.setHours(0, 0, 0, 0);
        break;
      case "month":
        start = new Date(now);
        start.setDate(now.getDate() - 30);
        start.setHours(0, 0, 0, 0);
        break;
      case "year":
        start = new Date(now);
        start.setFullYear(now.getFullYear() - 1);
        start.setHours(0, 0, 0, 0);
        break;
      case "thisWeek":
        start = getStartOfWeek(now, mode as "gc" | "et");
        break;
      case "thisMonth":
        start = getStartOfMonth(now, mode as "gc" | "et");
        break;
      case "thisYear":
        start = getStartOfYear(now, mode as "gc" | "et");
        break;
      case "custom":
        start = new Date(2000, 0, 1);
        start.setHours(0, 0, 0, 0);
        break;
    }

    return { start, end };
  }, [selectedPeriod, mode, isManager]);

  // Resolve the actual date range the page should use
  const resolvedDateRange = useMemo(() => {
    if (!isManager) {
      const now = new Date();
      const start = new Date(now);
      start.setHours(0, 0, 0, 0);
      const end = new Date(now);
      end.setHours(23, 59, 59, 999);
      return {
        start,
        end,
        startIso: start.toISOString(),
        endIso: end.toISOString(),
      };
    }

    const parsedStart = filterStartDate
      ? parseInputToISO(filterStartDate, calendar)
      : null;
    const parsedEnd = filterEndDate ? parseInputToISO(filterEndDate, calendar) : null;

    const start = parsedStart ? new Date(`${parsedStart}T00:00:00Z`) : baseDateRange.start;
    const end = parsedEnd ? new Date(`${parsedEnd}T23:59:59Z`) : baseDateRange.end;

    start.setHours(0, 0, 0, 0);
    end.setHours(23, 59, 59, 999);

    return {
      start,
      end,
      startIso: start.toISOString(),
      endIso: end.toISOString(),
    };
  }, [filterStartDate, filterEndDate, baseDateRange, calendar, isManager]);

  // Shared filter params applied to both cards and table
  const sharedFilters = useMemo(
    () => ({
      transaction_type: filterType === "all" ? null : filterType,
      start_date: resolvedDateRange.startIso,
      end_date: resolvedDateRange.endIso,
      member_id: filterMemberId === "all" ? null : filterMemberId,
      payment_method_id: filterPaymentMethodId === "all" ? null : filterPaymentMethodId,
      service_id: filterServiceId === "all" ? null : filterServiceId,
      sort_by: sortBy,
      sort_order: sortOrder,
    }),
    [filterType, filterMemberId, filterPaymentMethodId, filterServiceId, resolvedDateRange, sortBy, sortOrder]
  );

  // Load lookup data
  useEffect(() => {
    let mounted = true;
    (async () => {
      try {
        const [pm, ic, ec, svc, cuts] = await Promise.all([
          paymentMethodList(),
          incomeCategoryList(),
          expenseCategoryList(),
          serviceList(),
          financeCutGetActive().catch(() => [] as FinanceCutDto[]),
        ]);
        if (!mounted) return;
        setPaymentMethods(pm);
        setIncomeCategories(ic);
        setExpenseCategories(ec);
        setServices(svc);
        setActiveCuts(Array.isArray(cuts) ? cuts : []);
      } catch (e: any) {
        console.error("Failed to load lookup data:", e);
      }
    })();
    return () => {
      mounted = false;
    };
  }, [refreshKey]);

  // Load transactions
  useEffect(() => {
    let mounted = true;
    async function loadTransactions() {
      setLoading(true);
      setError(null);
      try {
        const params: TransactionListParams = {
          ...sharedFilters,
          limit,
          offset: page * limit,
        };

        const txs = await transactionList(params);
        if (!mounted) return;
        setTransactions(txs);
        loadNoteCounts(txs);
      } catch (e: any) {
        if (!mounted) return;
        setError(e?.message || "Failed to load transactions");
      } finally {
        if (mounted) setLoading(false);
      }
    }
    loadTransactions();
    return () => {
      mounted = false;
    };
  }, [sharedFilters, limit, page, refreshKey]);

  // Load the card totals: every matching record, grouped by the database, no limit.
  useEffect(() => {
    let mounted = true;
    async function loadSummary() {
      if (!canTotals) {
        setSummaryGroups([]);
        return;
      }
      try {
        const groups = await transactionSummary(sharedFilters);
        if (!mounted) return;
        setSummaryGroups(groups);
      } catch (e: unknown) {
        console.error("Failed to load finance totals:", e);
      }
    }
    loadSummary();
    return () => {
      mounted = false;
    };
  }, [sharedFilters, refreshKey, canTotals]);

  // Totals calculation
  const totals = useMemo(() => {
    let grossIncome = 0;
    let totalCuts = 0;
    let expenses = 0;

    // Each group is `count` identical records, so its cuts are one record's times count.
    for (const g of summaryGroups) {
      if (g.transaction_type === "income" || g.transaction_type === "positive_return") {
        grossIncome += g.amount * g.count;
        totalCuts += computeTransactionCuts(g, activeCuts).totalCuts * g.count;
      } else if (g.transaction_type === "expense" || g.transaction_type === "negative_return") {
        expenses += g.amount * g.count;
      }
    }

    const netIncome = Math.max(0, grossIncome - totalCuts);
    const netProfit = netIncome - expenses;

    return {
      income: grossIncome,
      grossIncome,
      totalCuts,
      netIncome,
      expenses,
      net: netProfit,
      netProfit,
    };
  }, [summaryGroups, activeCuts]);

  const pagination = useMemo(() => {
    const start = transactions.length === 0 ? 0 : page * limit + 1;
    const end = page * limit + transactions.length;
    const hasNext = transactions.length === limit;
    const hasPrev = page > 0;
    return { start, end, hasNext, hasPrev };
  }, [transactions.length, page, limit]);

  const sanitizeText = (text: string) => {
    return text.replace(/[^\x00-\xFF]/g, "?");
  };

  const fetchAllTransactions = async () => {
    const pageSize = 500;
    let offset = 0;
    let all: TransactionDto[] = [];
    while (true) {
      const chunk = await transactionList({
        ...sharedFilters,
        limit: pageSize,
        offset,
      });
      all = all.concat(chunk);
      if (chunk.length < pageSize) break;
      offset += pageSize;
    }
    return all;
  };

  const buildFilterSummary = () => {
    const parts = [];
    const periodLabel = periods.find((p) => p.value === selectedPeriod)?.label || selectedPeriod;
    parts.push(`Period: ${periodLabel}`);
    parts.push(filterType === "all" ? "Type: all" : `Type: ${filterType}`);
    const startDateDisplay = filterStartDate
      ? filterStartDate
      : formatDateForExport(resolvedDateRange.start, calendar);
    const endDateDisplay = filterEndDate
      ? filterEndDate
      : formatDateForExport(resolvedDateRange.end, calendar);
    parts.push(`Date: ${startDateDisplay} -> ${endDateDisplay}`);
    const member =
      filterMemberId === "all"
        ? "All members"
        : filterMemberSearch || "Member";
    parts.push(`Member: ${member}`);
    const pm =
      filterPaymentMethodId === "all"
        ? "All methods"
        : paymentMethods.find((p) => p.id === filterPaymentMethodId)?.name || "Method";
    parts.push(`Payment: ${pm}`);
    const svc =
      filterServiceId === "all"
        ? "All services"
        : services.find((s) => s.id === filterServiceId)?.name || "Service";
    parts.push(`Service: ${svc}`);
    return parts.join(" | ");
  };

  const handleExport = async (format: "pdf" | "excel") => {
    setExporting(true);
    try {
      const allTx = await fetchAllTransactions();
      const exportTotals = allTx.reduce(
        (acc, tx) => {
          if (tx.transaction_type === "income" || tx.transaction_type === "positive_return") {
            acc.gross += tx.amount;
            const b = computeTransactionCuts(tx, activeCuts);
            acc.cuts += b.totalCuts;
          } else {
            acc.expense += tx.amount;
          }
          return acc;
        },
        { gross: 0, cuts: 0, netIncome: 0, expense: 0, netProfit: 0 }
      );
      exportTotals.netIncome = Math.max(0, exportTotals.gross - exportTotals.cuts);
      exportTotals.netProfit = exportTotals.netIncome - exportTotals.expense;

      const filterSummary = buildFilterSummary();
      const now = new Date();
      const generatedAt = formatDateTimeForExport(now, calendar);

      if (format === "excel") {
        const lines: string[] = [];
        lines.push("Financial Transactions Export");
        lines.push(`Generated at: ${generatedAt}`);
        lines.push(`Filters: ${filterSummary}`);
        lines.push("");
        lines.push(
          `Summary: Gross Income: ${exportTotals.gross.toFixed(2)} ETB | Finance Cuts: -${exportTotals.cuts.toFixed(2)} ETB | Net Income: ${exportTotals.netIncome.toFixed(2)} ETB | Outflows: ${exportTotals.expense.toFixed(2)} ETB | Net Profit: ${exportTotals.netProfit.toFixed(2)} ETB`
        );
        lines.push("");
        lines.push("ID,Date,Type,Description,Member,Payment Method,Category,Gross (ETB),Applied Cuts (ETB),Net (ETB),Status");

        allTx.forEach((tx) => {
          const dateStr = formatDate(tx.transaction_date, calendar);
          const typeStr = tx.transaction_type;
          const desc = `"${(tx.description || "").replace(/"/g, '""')}"`;
          const memberName = `"${(payerName(tx) || "").replace(/"/g, '""')}"`;
          const pmName = `"${(tx.payment_method_name || "").replace(/"/g, '""')}"`;
          const catName = `"${(tx.transaction_type === "income" ? tx.income_category_name || "" : tx.expense_category_name || "").replace(/"/g, '""')}"`;
          const b = computeTransactionCuts(tx, activeCuts);
          const grossStr = (tx.transaction_type === "income" || tx.transaction_type === "positive_return" ? "+" : "-") + tx.amount.toFixed(2);
          const cutsStr = b.totalCuts > 0 ? `"-${b.totalCuts.toFixed(2)} (${b.appliedCuts.map((c) => c.name).join("; ")})"` : "0.00";
          const netStr = (tx.transaction_type === "income" || tx.transaction_type === "positive_return" ? "+" : "-") + (tx.transaction_type === "income" ? b.net.toFixed(2) : tx.amount.toFixed(2));
          const statusStr = tx.transaction_type === "income" ? tx.payment_status || "" : "";
          lines.push(`${tx.id},${dateStr},${typeStr},${desc},${memberName},${pmName},${catName},${grossStr},${cutsStr},${netStr},${statusStr}`);
        });

        const csvContent = lines.join("\n");
        const savePath = await save({
          title: "Save CSV Export",
          defaultPath: `finance-export-${now.toISOString().slice(0, 10)}.csv`,
          filters: [{ name: "CSV", extensions: ["csv"] }],
        });
        if (savePath) {
          const encoder = new TextEncoder();
          await writeFile(savePath, encoder.encode(csvContent));
        }
      } else {
        const pdfDoc = await PDFDocument.create();
        const font = await pdfDoc.embedFont(StandardFonts.Helvetica);
        const boldFont = await pdfDoc.embedFont(StandardFonts.HelveticaBold);

        const margin = 30;
        const rowHeight = 16;
        const columnWidths = [30, 60, 60, 130, 80, 70, 70, 50, 40];

        const rowsPerPage = 28;
        const totalPages = Math.max(1, Math.ceil(allTx.length / rowsPerPage));

        for (let pageNum = 0; pageNum < totalPages; pageNum++) {
          const page = pdfDoc.addPage([595.28, 841.89]);
          let y = 841.89 - margin;

          if (pageNum === 0) {
            page.drawText("Shalops Gym Management System - Financial Report", {
              x: margin,
              y,
              size: 14,
              font: boldFont,
              color: rgb(0, 0, 0),
            });
            y -= 18;

            page.drawText(`Generated: ${generatedAt}  |  ${filterSummary}`, {
              x: margin,
              y,
              size: 8,
              font,
              color: rgb(0.3, 0.3, 0.3),
            });
            y -= 16;

            page.drawText(
              `Gross Income: ${exportTotals.gross.toFixed(2)} ETB  |  Cuts: -${exportTotals.cuts.toFixed(2)} ETB  |  Net Income: ${exportTotals.netIncome.toFixed(2)} ETB  |  Outflows: ${exportTotals.expense.toFixed(2)} ETB  |  Net Profit: ${exportTotals.netProfit.toFixed(2)} ETB`,
              {
                x: margin,
                y,
                size: 8.5,
                font: boldFont,
                color: rgb(0, 0, 0),
              }
            );
            y -= 22;
          }

          // Table Header
          let x = margin;
          const headers = ["ID", "Date", "Type", "Description", "Member", "Method", "Category", "Amount", "Status"];
          headers.forEach((h, i) => {
            page.drawText(h, {
              x,
              y,
              size: 8,
              font: boldFont,
              color: rgb(0, 0, 0),
            });
            x += columnWidths[i];
          });
          y -= 8;

          page.drawLine({
            start: { x: margin, y },
            end: { x: 595.28 - margin, y },
            thickness: 1,
            color: rgb(0.7, 0.7, 0.7),
          });
          y -= 12;

          const startIdx = pageNum * rowsPerPage;
          const pageTx = allTx.slice(startIdx, startIdx + rowsPerPage);

          pageTx.forEach((tx) => {
            let rowX = margin;
            const values = [
              String(tx.id),
              formatDate(tx.transaction_date, calendar),
              tx.transaction_type,
              tx.description || "-",
              payerName(tx) || "-",
              tx.payment_method_name || "-",
              tx.transaction_type === "income" ? tx.income_category_name || "-" : tx.expense_category_name || "-",
              `${(tx.transaction_type === "income" ? "+" : "-")}${tx.amount.toFixed(2)}`,
              tx.transaction_type === "income" ? tx.payment_status || "-" : "-",
            ];

            values.forEach((val, i) => {
              const sanitized = sanitizeText(val);
              page.drawText(sanitized.length > 22 ? `${sanitized.slice(0, 19)}...` : sanitized, {
                x: rowX,
                y,
                size: 7.5,
                font,
                color: rgb(0.1, 0.1, 0.1),
              });
              rowX += columnWidths[i];
            });
            y -= rowHeight;
          });
        }

        const pdfBytes = await pdfDoc.save();
        const savePath = await save({
          title: "Save PDF Export",
          defaultPath: `finance-export-${now.toISOString().slice(0, 10)}.pdf`,
          filters: [{ name: "PDF", extensions: ["pdf"] }],
        });
        if (savePath) {
          await writeFile(savePath, pdfBytes);
        }
      }
    } catch (err: any) {
      console.error("Export failed", err);
      window.alert(err?.message || "Export failed. Please check permissions.");
    } finally {
      setExporting(false);
    }
  };

  const loadDetailLinks = (tx: TransactionDto | null) => {
    setDetailReturns([]);
    setDetailOriginal(null);
    if (!tx) return;
    const loadUndo = (id: number) =>
      transactionReversalUndoState(id)
        .then((s) => setUndoStates((all) => ({ ...all, [id]: s })))
        .catch(() => {});
    if (tx.transaction_type === "income" || tx.transaction_type === "expense") {
      transactionReturns(tx.id)
        .then((list) => {
          setDetailReturns(list);
          list.forEach((r) => void loadUndo(r.id));
        })
        .catch(() => setDetailReturns([]));
    } else {
      void loadUndo(tx.id);
    }
    if (tx.reference_transaction_id) {
      transactionGet(tx.reference_transaction_id).then(setDetailOriginal).catch(() => setDetailOriginal(null));
    }
  };

  useEffect(() => {
    loadDetailLinks(detailsTransaction);
  }, [detailsTransaction]);

  const handleAddTransaction = (kind: "income" | "expense") => {
    setAddKind(kind);
    setShowTransactionModal(true);
  };

  useEffect(() => {
    function onRefresh() {
      setRefreshKey((k) => k + 1);
    }
    window.addEventListener("financial:refresh", onRefresh);
    return () => {
      window.removeEventListener("financial:refresh", onRefresh);
    };
  }, []);

  // Close dropdown when clicking outside
  useEffect(() => {
    function handleClickOutside(event: MouseEvent) {
      const target = event.target as HTMLElement;
      if (!target.closest("[data-member-combobox]")) {
        setShowMemberDropdown(false);
      }
    }
    if (showMemberDropdown) {
      document.addEventListener("mousedown", handleClickOutside);
      return () => {
        document.removeEventListener("mousedown", handleClickOutside);
      };
    }
  }, [showMemberDropdown]);

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 20,
        width: "100%",
        maxWidth: "100%",
        minWidth: 0,
        boxSizing: "border-box",
      }}
    >
      {/* Top Header */}
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          flexWrap: "wrap",
          gap: 16,
          width: "100%",
        }}
      >
        <div>
          <h2 style={{ margin: 0, fontSize: 20, fontWeight: 700, color: "var(--c-ffffff)", letterSpacing: "-0.01em" }}>
            Finance
          </h2>
          <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)" }}>
            Track income, operational expenses, payment methods, and net revenue.
          </p>
          <FinanceFromTag style={{ marginTop: 8 }} />
          {dataSince && (dataSince.first_date || dataSince.cleared_at) && (
            <p style={{ margin: "6px 0 0", fontSize: 12.5, color: "var(--c-cbd5e1)" }}>
              {dataSince.first_date ? (
                <>
                  Records from <strong>{formatDate(dataSince.first_date, calendar)}</strong>
                </>
              ) : (
                "No records yet"
              )}
              {dataSince.cleared_at && (
                <span style={{ color: "var(--c-94a3b8)" }}>
                  {" "}
                  · older records were exported and cleared on {formatDate(dataSince.cleared_at, calendar)}
                </span>
              )}
            </p>
          )}
        </div>

        {/* Top Actions */}
        <div style={{ display: "flex", gap: 10, alignItems: "center" }}>
          {/* Export Dropdown */}
          <div style={{ position: "relative" }}>
            <button
              className="button ghost"
              onClick={() => setShowExportMenu((s) => !s)}
              disabled={exporting}
              style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 13, padding: "8px 14px" }}
            >
              <ExportIcon />
              {exporting ? "Exporting..." : "Export"}
            </button>

            {showExportMenu && (
              <div
                style={{
                  position: "absolute",
                  right: 0,
                  top: "calc(100% + 4px)",
                  background: "var(--c-141417)",
                  border: "1px solid var(--c-27272e)",
                  borderRadius: 8,
                  boxShadow: "0 8px 24px rgba(var(--rgb-shade), calc(0.5 * var(--shade-k)))",
                  zIndex: 40,
                  minWidth: 140,
                  overflow: "hidden",
                }}
              >
                <button
                  className="button ghost"
                  style={{ width: "100%", justifyContent: "flex-start", borderRadius: 0, padding: "9px 14px", border: "none", fontSize: 13 }}
                  onClick={() => {
                    setShowExportMenu(false);
                    void handleExport("pdf");
                  }}
                  disabled={exporting}
                >
                  Export as PDF
                </button>
                <button
                  className="button ghost"
                  style={{ width: "100%", justifyContent: "flex-start", borderRadius: 0, padding: "9px 14px", border: "none", fontSize: 13 }}
                  onClick={() => {
                    setShowExportMenu(false);
                    void handleExport("excel");
                  }}
                  disabled={exporting}
                >
                  Export as Excel (CSV)
                </button>
              </div>
            )}
          </div>

          {can("finance.expense.create") && (
            <button
              className="button ghost"
              onClick={() => handleAddTransaction("expense")}
              style={{ fontSize: 13, padding: "8px 16px", fontWeight: 600 }}
            >
              + Expense
            </button>
          )}
          {can("finance.income.create") && (
            <button
              className="button"
              onClick={() => handleAddTransaction("income")}
              style={{ fontSize: 13, padding: "8px 16px", fontWeight: 600 }}
            >
              + Income
            </button>
          )}
        </div>
      </div>

      {/* Segmented Pill Tabs */}
      <div
        style={{
          display: "inline-flex",
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 8,
          padding: 3,
          gap: 4,
          width: "fit-content",
        }}
      >
        <button
          onClick={() => handleTabChange("all")}
          style={{
            background: activeTab === "all" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
            border: activeTab === "all" ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
            color: activeTab === "all" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
            borderRadius: 6,
            padding: "6px 14px",
            fontSize: 13,
            fontWeight: activeTab === "all" ? 600 : 500,
            cursor: "pointer",
            transition: "all 120ms ease",
          }}
        >
          All Transactions
        </button>

        <button
          onClick={() => handleTabChange("income")}
          style={{
            background: activeTab === "income" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
            border: activeTab === "income" ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
            color: activeTab === "income" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
            borderRadius: 6,
            padding: "6px 14px",
            fontSize: 13,
            fontWeight: activeTab === "income" ? 600 : 500,
            cursor: "pointer",
            transition: "all 120ms ease",
          }}
        >
          Income Records
        </button>

        <button
          onClick={() => handleTabChange("expense")}
          style={{
            background: activeTab === "expense" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
            border: activeTab === "expense" ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
            color: activeTab === "expense" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
            borderRadius: 6,
            padding: "6px 14px",
            fontSize: 13,
            fontWeight: activeTab === "expense" ? 600 : 500,
            cursor: "pointer",
            transition: "all 120ms ease",
          }}
        >
          Expense Records
        </button>
      </div>

      {/* Summary Cards: business totals, so only for those who may see all of today */}
      {canTotals && (
      <div
        style={{
          display: "grid",
          gridTemplateColumns: activeCuts.length > 0 ? "repeat(auto-fit, minmax(190px, 1fr))" : "repeat(3, 1fr)",
          gap: 16,
          width: "100%",
          boxSizing: "border-box",
        }}
      >
        <SummaryCard label="Gross Income" value={totals.grossIncome} color="var(--c-4ade80)" />
        {activeCuts.length > 0 && (
          <SummaryCard
            label={`Finance Cuts (${activeCuts.length} active)`}
            value={totals.totalCuts}
            color="var(--c-f59e0b)"
            prefix="-"
          />
        )}
        {activeCuts.length > 0 && (
          <SummaryCard label="Net Income" value={totals.netIncome} color="var(--c-38bdf8)" />
        )}
        <SummaryCard label="Outflows" value={totals.expenses} color="var(--c-f87171)" />
        <SummaryCard
          label="Net Profit"
          value={totals.netProfit}
          color={totals.netProfit >= 0 ? "var(--c-4ade80)" : "var(--c-f87171)"}
        />
      </div>
      )}
      {!canTotals && (
        <div style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>
          Showing the entries you recorded today.
        </div>
      )}

      {/* Filter Control Bar */}
      <div
        style={{
          background: "var(--c-141417)",
          borderRadius: 10,
          padding: "16px 20px",
          border: "1px solid var(--c-27272e)",
          boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
          display: "flex",
          flexDirection: "column",
          gap: 12,
          width: "100%",
          boxSizing: "border-box",
        }}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 8 }}>
          <span style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>
            Filter & Time Window
          </span>

          <button
            className="button ghost"
            onClick={() => {
              setSelectedPeriod("today");
              setFilterStartDate("");
              setFilterEndDate("");
              setFilterType(activeTab === "income" ? "income" : activeTab === "expense" ? "expense" : "all");
              setFilterMemberId("all");
              setFilterMemberSearch("");
              setFilterPaymentMethodId("all");
              setFilterServiceId("all");
              setPage(0);
            }}
            style={{ fontSize: 12, padding: "4px 10px" }}
          >
            Clear Filters
          </button>
        </div>

        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fit, minmax(180px, 1fr))",
            gap: 10,
          }}
        >
          {/* Period selector */}
          {!isManager ? (
            <div
              style={{
                display: "flex",
                alignItems: "center",
                gap: 8,
                background: "var(--c-0c0c0e)",
                border: "1px solid var(--c-27272e)",
                padding: "7px 12px",
                borderRadius: 6,
                fontSize: 13,
                color: "var(--c-cbd5e1)",
              }}
            >
              <span style={{ color: "var(--c-94a3b8)" }}>Period:</span>
              <span style={{ color: "var(--c-ffffff)", fontWeight: 600 }}>Today</span>
            </div>
          ) : (
            <select
              className="select"
              value={selectedPeriod}
              onChange={(e) => {
                setSelectedPeriod(e.target.value as PeriodValue);
                setPage(0);
              }}
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", fontSize: 13 }}
            >
              {periods.map((p) => (
                <option key={p.value} value={p.value}>
                  {p.label}
                </option>
              ))}
            </select>
          )}

          {/* Type filter (visible in All tab) */}
          {activeTab === "all" && (
            <select
              className="select"
              value={filterType}
              onChange={(e) => {
                setFilterType(e.target.value as any);
                setPage(0);
              }}
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", fontSize: 13 }}
            >
              <option value="all">All Types</option>
              <option value="income">Income Only</option>
              <option value="expense">Expense Only</option>
              <option value="positive_return">Expense reversal (positive return)</option>
              <option value="negative_return">Income reversal (negative return)</option>
            </select>
          )}

          {/* Member search combobox */}
          <div style={{ position: "relative" }} data-member-combobox>
            <input
              className="input"
              type="text"
              value={
                filterMemberSearch
              }
              onChange={(e) => {
                setFilterMemberSearch(e.target.value);
                setShowMemberDropdown(true);
                if (!e.target.value) {
                  setFilterMemberId("all");
                }
                setPage(0);
              }}
              onFocus={() => setShowMemberDropdown(true)}
              placeholder="Filter by member..."
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", fontSize: 13 }}
            />
            {showMemberDropdown && (
              <div
                style={{
                  position: "absolute",
                  top: "calc(100% + 4px)",
                  left: 0,
                  right: 0,
                  background: "var(--c-141417)",
                  border: "1px solid var(--c-27272e)",
                  borderRadius: 8,
                  maxHeight: 200,
                  overflowY: "auto",
                  zIndex: 50,
                  boxShadow: "0 8px 24px rgba(var(--rgb-shade), calc(0.5 * var(--shade-k)))",
                }}
              >
                <div
                  style={{
                    padding: "8px 12px",
                    cursor: "pointer",
                    background: filterMemberId === "all" ? "rgba(var(--rgb-ov), 0.08)" : "transparent",
                    color: "var(--c-ffffff)",
                    fontSize: 13,
                  }}
                  onClick={() => {
                    setFilterMemberId("all");
                    setFilterMemberSearch("");
                    setShowMemberDropdown(false);
                    setPage(0);
                  }}
                >
                  All Members
                </div>
                {memberMatches.map((m) => (
                    <div
                      key={m.id}
                      style={{
                        padding: "8px 12px",
                        cursor: "pointer",
                        background: filterMemberId === m.id ? "rgba(var(--rgb-ov), 0.08)" : "transparent",
                        color: "var(--c-ffffff)",
                        fontSize: 13,
                      }}
                      onClick={() => {
                        setFilterMemberId(m.id);
                        setFilterMemberSearch(m.full_name);
                        setShowMemberDropdown(false);
                        setPage(0);
                      }}
                    >
                      {m.full_name}
                    </div>
                  ))}
              </div>
            )}
          </div>

          {/* Payment Method filter */}
          <select
            className="select"
            value={filterPaymentMethodId}
            onChange={(e) => {
              setFilterPaymentMethodId(e.target.value === "all" ? "all" : Number(e.target.value));
              setPage(0);
            }}
            style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", fontSize: 13 }}
          >
            <option value="all">All Payment Methods</option>
            {paymentMethods.map((pm) => (
              <option key={pm.id} value={pm.id}>
                {pm.name}
              </option>
            ))}
          </select>

          {/* Service filter */}
          <select
            className="select"
            value={filterServiceId}
            onChange={(e) => {
              setFilterServiceId(e.target.value === "all" ? "all" : Number(e.target.value));
              setPage(0);
            }}
            style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", fontSize: 13 }}
          >
            <option value="all">All Services</option>
            {services.map((svc) => (
              <option key={svc.id} value={svc.id}>
                {svc.name}
              </option>
            ))}
          </select>
        </div>

        {/* Custom date range inputs when selectedPeriod === "custom" */}
        {isManager && selectedPeriod === "custom" && (
          <div style={{ display: "flex", gap: 12, marginTop: 4, alignItems: "center" }}>
            <input
              className="input"
              type={mode === "gc" ? "date" : "text"}
              value={filterStartDate}
              onChange={(e) => {
                setFilterStartDate(e.target.value);
                setPage(0);
              }}
              placeholder={mode === "gc" ? "Start date" : "Start date (EC)"}
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", fontSize: 13 }}
            />
            <span style={{ color: "var(--c-94a3b8)", fontSize: 13 }}>to</span>
            <input
              className="input"
              type={mode === "gc" ? "date" : "text"}
              value={filterEndDate}
              onChange={(e) => {
                setFilterEndDate(e.target.value);
                setPage(0);
              }}
              placeholder={mode === "gc" ? "End date" : "End date (EC)"}
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", fontSize: 13 }}
            />
          </div>
        )}
      </div>

      {/* Transactions Table Card */}
      {loading ? (
        <div style={{ textAlign: "center", padding: "48px 20px", color: "var(--c-94a3b8)", fontSize: 14 }}>
          Loading financial ledger...
        </div>
      ) : error ? (
        <div style={{ color: "var(--c-f87171)", background: "rgba(var(--rgb-red), 0.1)", padding: 16, borderRadius: 8, border: "1px solid rgba(var(--rgb-red), 0.3)" }}>
          {error}
        </div>
      ) : (
        <div
          style={{
            background: "var(--c-141417)",
            borderRadius: 10,
            padding: "20px 24px",
            border: "1px solid var(--c-27272e)",
            boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
            width: "100%",
            boxSizing: "border-box",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, marginBottom: 16 }}>
            <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>
              Ledger Entries ({transactions.length})
            </h4>
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>Per page:</span>
              <select
                className="select"
                value={limit}
                onChange={(e) => {
                  setLimit(Number(e.target.value));
                  setPage(0);
                }}
                style={{ width: 80, fontSize: 12, background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
              >
                {[10, 20, 50, 100].map((n) => (
                  <option key={n} value={n}>
                    {n}
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div style={{ overflowX: "auto", width: "100%" }}>
            <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left" }}>
              <thead>
                <tr
                  style={{
                    background: "var(--c-0e0e11)",
                    borderBottom: "1px solid var(--c-27272e)",
                    color: "var(--c-94a3b8)",
                    fontSize: 12,
                    textTransform: "uppercase",
                    letterSpacing: "0.05em",
                  }}
                >
                  <Th sortable onClick={() => handleSort("id")} active={sortBy === "id"} dir={sortOrder} style={{ width: "5%", minWidth: 50 }}>
                    ID
                  </Th>
                  <Th sortable onClick={() => handleSort("date")} active={sortBy === "date"} dir={sortOrder} style={{ width: "11%", minWidth: 100 }}>
                    Date
                  </Th>
                  <Th sortable onClick={() => handleSort("type")} active={sortBy === "type"} dir={sortOrder} style={{ width: "9%", minWidth: 80 }}>
                    Type
                  </Th>
                  <Th sortable onClick={() => handleSort("description")} active={sortBy === "description"} dir={sortOrder} style={{ width: "23%", minWidth: 160 }}>
                    Description
                  </Th>
                  <Th style={{ width: "13%", minWidth: 110 }}>Member</Th>
                  <Th style={{ width: "9%", minWidth: 80 }}>Method</Th>
                  <Th style={{ width: "9%", minWidth: 80 }}>Category</Th>
                  <Th sortable onClick={() => handleSort("amount")} active={sortBy === "amount"} dir={sortOrder} style={{ textAlign: "right", width: "10%", minWidth: 95 }}>
                    Gross
                  </Th>
                  <Th style={{ textAlign: "right", width: "9%", minWidth: 85 }}>
                    Cuts
                  </Th>
                  <Th style={{ textAlign: "right", width: "10%", minWidth: 95 }}>
                    Net
                  </Th>
                  <Th style={{ width: "6%", minWidth: 70 }}>Status</Th>
                </tr>
              </thead>
              <tbody>
                {transactions.length === 0 ? (
                  <tr>
                    <td colSpan={11} style={{ padding: "36px 16px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
                      No transaction records found matching active filters.
                    </td>
                  </tr>
                ) : (
                  transactions.map((tx) => {
                    const isIncome = tx.transaction_type === "income" || tx.transaction_type === "positive_return";
                    return (
                      <tr
                        key={tx.id}
                        style={{
                          borderBottom: "1px solid var(--c-222228)",
                          cursor: "pointer",
                          transition: "background 100ms ease",
                        }}
                        onClick={() => setDetailsTransaction(tx)}
                      >
                        <td style={{ padding: "12px 14px" }}>
                          <span
                            style={{
                              fontFamily: "monospace",
                              fontSize: 12,
                              fontWeight: 600,
                              color: "var(--c-cbd5e1)",
                            }}
                          >
                            #{tx.id}
                          </span>
                        </td>
                        <td style={{ padding: "12px 14px", color: "var(--c-cbd5e1)", fontSize: 13 }}>
                          {formatDate(tx.transaction_date, calendar)}
                        </td>
                        <td style={{ padding: "12px 14px" }}>
                          <span
                            style={{
                              fontSize: 12,
                              fontWeight: 600,
                              color: isIncome ? "var(--c-4ade80)" : "var(--c-f87171)",
                            }}
                          >
                            {tx.transaction_type === "positive_return"
                              ? "Expense reversal"
                              : tx.transaction_type === "negative_return"
                              ? "Income reversal"
                              : tx.transaction_type === "income"
                              ? "Income"
                              : "Expense"}
                          </span>
                        </td>
                        <td style={{ padding: "12px 14px", color: "var(--c-ffffff)", fontSize: 13 }}>
                          {tx.description || "—"}
                          {noteCounts[tx.id] > 0 && (
                            <span
                              title={`${noteCounts[tx.id]} note${noteCounts[tx.id] === 1 ? "" : "s"}`}
                              style={{
                                marginLeft: 8,
                                display: "inline-flex",
                                alignItems: "center",
                                gap: 3,
                                fontSize: 11,
                                fontWeight: 600,
                                color: "var(--c-94a3b8)",
                                border: "1px solid var(--c-27272e)",
                                borderRadius: 999,
                                padding: "1px 7px",
                                verticalAlign: "middle",
                              }}
                            >
                              <NoteIcon />
                              {noteCounts[tx.id]}
                            </span>
                          )}
                        </td>
                        <td style={{ padding: "12px 14px", color: "var(--c-cbd5e1)", fontSize: 13 }}>
                          {payerName(tx) || "—"}
                        </td>
                        <td style={{ padding: "12px 14px", color: "var(--c-94a3b8)", fontSize: 13 }}>
                          {tx.payment_method_name || "—"}
                        </td>
                        <td style={{ padding: "12px 14px", color: "var(--c-94a3b8)", fontSize: 13 }}>
                          {tx.transaction_type === "income"
                            ? tx.income_category_name || "—"
                            : tx.expense_category_name || "—"}
                        </td>
                        {/* 1. Gross Amount */}
                        <td
                          style={{
                            padding: "12px 14px",
                            textAlign: "right",
                            fontWeight: 700,
                            fontSize: 13,
                            color: isIncome ? "var(--c-4ade80)" : "var(--c-f87171)",
                            fontFamily: "monospace",
                            whiteSpace: "nowrap",
                          }}
                        >
                          <div>
                            {isIncome ? "+" : "-"}
                            {tx.amount.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}{" "}
                            ETB
                          </div>
                          {tx.original_amount != null && tx.original_amount > tx.amount && (
                            <div style={{ fontSize: 11, color: "var(--c-a1a1aa)", textDecoration: "line-through", fontWeight: 400 }}>
                              {tx.original_amount.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} ETB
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

                        {/* 2. Cuts / Deductions */}
                        <td
                          style={{
                            padding: "12px 14px",
                            textAlign: "right",
                            fontSize: 13,
                            fontFamily: "monospace",
                            whiteSpace: "nowrap",
                          }}
                        >
                          {(() => {
                            if (!isIncome) return <span style={{ color: "var(--c-64748b)" }}>—</span>;
                            const breakdown = computeTransactionCuts(tx, activeCuts);
                            if (breakdown.totalCuts <= 0) {
                              return <span style={{ color: "var(--c-64748b)" }}>—</span>;
                            }
                            const tooltip = breakdown.appliedCuts
                              .map(
                                (c) =>
                                  `${c.name} (${c.cut_type === "percentage" ? `${c.value}%` : `${c.value} ETB`}): -${c.amount.toFixed(2)} ETB`
                              )
                              .join("\n");
                            return (
                              <div title={tooltip}>
                                <span
                                  style={{
                                    fontWeight: 700,
                                    color: "var(--c-fbbf24)",
                                  }}
                                >
                                  -{breakdown.totalCuts.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} ETB
                                </span>
                                <div style={{ fontSize: 10.5, color: "var(--c-a1a1aa)", fontWeight: 500 }}>
                                  {breakdown.appliedCuts.length} {breakdown.appliedCuts.length === 1 ? "cut" : "cuts"}
                                </div>
                              </div>
                            );
                          })()}
                        </td>

                        {/* 3. Net Amount */}
                        <td
                          style={{
                            padding: "12px 14px",
                            textAlign: "right",
                            fontWeight: 700,
                            fontSize: 13,
                            color: isIncome ? "var(--c-38bdf8)" : "var(--c-f87171)",
                            fontFamily: "monospace",
                            whiteSpace: "nowrap",
                          }}
                        >
                          {(() => {
                            if (!isIncome) {
                              return (
                                <span>
                                  -{tx.amount.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} ETB
                                </span>
                              );
                            }
                            const breakdown = computeTransactionCuts(tx, activeCuts);
                            return (
                              <span>
                                +{breakdown.net.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} ETB
                              </span>
                            );
                          })()}
                        </td>
                        <td style={{ padding: "12px 14px" }}>
                          {tx.transaction_type === "income" ? (
                            <span
                              style={{
                                fontSize: 12,
                                fontWeight: 600,
                                color:
                                  tx.payment_status === "paid"
                                    ? "var(--c-4ade80)"
                                    : tx.payment_status === "pending"
                                    ? "var(--c-fbbf24)"
                                    : "var(--c-f87171)",
                                textTransform: "capitalize",
                              }}
                            >
                              {tx.payment_status || "—"}
                            </span>
                          ) : (
                            <span style={{ color: "var(--c-64748b)" }}>—</span>
                          )}
                        </td>
                      </tr>
                    );
                  })
                )}
              </tbody>
            </table>
          </div>

          {/* Pagination */}
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              marginTop: 16,
              paddingTop: 14,
              borderTop: "1px solid var(--c-222228)",
              gap: 8,
              flexWrap: "wrap",
            }}
          >
            <div style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>
              {pagination.start === 0
                ? "No entries"
                : `Showing ${pagination.start}–${pagination.end}`}
            </div>
            <div style={{ display: "flex", gap: 8 }}>
              <button
                className="button ghost"
                disabled={!pagination.hasPrev}
                onClick={() => setPage((p) => Math.max(0, p - 1))}
                style={{ fontSize: 12, padding: "5px 12px" }}
              >
                Previous
              </button>
              <button
                className="button ghost"
                disabled={!pagination.hasNext}
                onClick={() => setPage((p) => p + 1)}
                style={{ fontSize: 12, padding: "5px 12px" }}
              >
                Next
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Transaction Modal (Add / Edit) */}
      <TransactionModal
        open={showTransactionModal}
        initialKind={addKind}
        onClose={() => setShowTransactionModal(false)}
        onSaved={() => {
          // The modal closes itself, or stays open for "Save & add another".
          setRefreshKey((k) => k + 1);
        }}
        paymentMethods={paymentMethods}
        incomeCategories={incomeCategories}
        expenseCategories={expenseCategories}
        services={services}
      />

      {/* Transaction Details Modal */}
      {detailsTransaction && (
        <div
          className="modal-backdrop"
          onClick={() => setDetailsTransaction(null)}
        >
          <div
            className="modal"
            onClick={(e) => e.stopPropagation()}
            style={{ width: 440, padding: 24 }}
          >
            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                marginBottom: 16,
              }}
            >
              <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
                Transaction #{detailsTransaction.id}
              </h3>
              <button
                className="button ghost"
                onClick={() => setDetailsTransaction(null)}
                style={{ padding: "4px 8px", fontSize: 13 }}
              >
                ✕
              </button>
            </div>

            <div
              style={{
                background: "var(--c-0c0c0e)",
                borderRadius: 8,
                padding: 16,
                border: "1px solid var(--c-27272e)",
                display: "grid",
                gap: 10,
                fontSize: 13,
              }}
            >
              <div style={{ display: "flex", justifyContent: "space-between" }}>
                <span style={{ color: "var(--c-94a3b8)" }}>Date:</span>
                <span style={{ color: "var(--c-ffffff)" }}>{formatDate(detailsTransaction.transaction_date, calendar)}</span>
              </div>
              <div style={{ display: "flex", justifyContent: "space-between" }}>
                <span style={{ color: "var(--c-94a3b8)" }}>Type:</span>
                <span
                  style={{
                    fontWeight: 600,
                    textAlign: "right",
                    color:
                      detailsTransaction.transaction_type === "income" || detailsTransaction.transaction_type === "positive_return" ? "var(--c-4ade80)" : "var(--c-f87171)",
                  }}
                >
                  {detailsTransaction.transaction_type === "positive_return"
                    ? "Expense reversal (positive return)"
                    : detailsTransaction.transaction_type === "negative_return"
                    ? "Income reversal (negative return)"
                    : detailsTransaction.transaction_type === "income"
                    ? "Income"
                    : "Expense"}
                </span>
              </div>
              <div style={{ display: "flex", justifyContent: "space-between" }}>
                <span style={{ color: "var(--c-94a3b8)" }}>Gross Amount Paid:</span>
                <span style={{ fontWeight: 700, color: "var(--c-ffffff)", fontFamily: "monospace" }}>
                  {detailsTransaction.amount.toFixed(2)} ETB
                </span>
              </div>
              {(() => {
                const breakdown = computeTransactionCuts(detailsTransaction, activeCuts);
                if (breakdown.appliedCuts.length === 0) return null;
                return (
                  <div
                    style={{
                      background: "rgba(245, 158, 11, 0.06)",
                      border: "1px solid rgba(245, 158, 11, 0.25)",
                      borderRadius: 8,
                      padding: "10px 14px",
                      display: "grid",
                      gap: 6,
                      marginTop: 2,
                      marginBottom: 2,
                    }}
                  >
                    <div
                      style={{
                        fontSize: 11.5,
                        fontWeight: 700,
                        color: "var(--c-fbbf24)",
                        textTransform: "uppercase",
                        letterSpacing: "0.04em",
                      }}
                    >
                      Applied Finance Cuts & Deductions
                    </div>
                    {breakdown.appliedCuts.map((cut) => (
                      <div
                        key={cut.cut_id}
                        style={{
                          display: "flex",
                          justifyContent: "space-between",
                          fontSize: 12.5,
                        }}
                      >
                        <span style={{ color: "var(--c-e4e4e7)" }}>
                          {cut.name} ({cut.cut_type === "percentage" ? `${cut.value}%` : `${cut.value} ETB`}):
                        </span>
                        <span style={{ color: "var(--c-fbbf24)", fontFamily: "monospace", fontWeight: 600 }}>
                          -{cut.amount.toFixed(2)} ETB
                        </span>
                      </div>
                    ))}
                    <div
                      style={{
                        borderTop: "1px solid rgba(245, 158, 11, 0.2)",
                        paddingTop: 6,
                        display: "flex",
                        justifyContent: "space-between",
                        fontWeight: 600,
                        fontSize: 12.5,
                      }}
                    >
                      <span style={{ color: "var(--c-a1a1aa)" }}>Total Deductions:</span>
                      <span style={{ color: "var(--c-f87171)", fontFamily: "monospace" }}>
                        -{breakdown.totalCuts.toFixed(2)} ETB
                      </span>
                    </div>
                    <div
                      style={{
                        display: "flex",
                        justifyContent: "space-between",
                        fontWeight: 700,
                        fontSize: 13,
                      }}
                    >
                      <span style={{ color: "var(--c-38bdf8)" }}>Net Amount (After Cuts):</span>
                      <span style={{ color: "var(--c-38bdf8)", fontFamily: "monospace" }}>
                        {breakdown.net.toFixed(2)} ETB
                      </span>
                    </div>
                  </div>
                );
              })()}
              {detailsTransaction.original_amount != null && detailsTransaction.original_amount > detailsTransaction.amount && (
                <div style={{ display: "flex", justifyContent: "space-between" }}>
                  <span style={{ color: "var(--c-94a3b8)" }}>Original Price:</span>
                  <span style={{ color: "var(--c-a1a1aa)", textDecoration: "line-through", fontFamily: "monospace" }}>
                    {detailsTransaction.original_amount.toFixed(2)} ETB
                  </span>
                </div>
              )}
              {detailsTransaction.discount_code && (
                <div style={{ display: "flex", justifyContent: "space-between" }}>
                  <span style={{ color: "var(--c-94a3b8)" }}>Discount Applied:</span>
                  <span style={{ color: "var(--c-4ade80)", fontWeight: 600 }}>
                    {detailsTransaction.discount_code} {detailsTransaction.discount_amount ? `(-${detailsTransaction.discount_amount.toFixed(2)} ETB)` : ""}
                  </span>
                </div>
              )}
              <div style={{ display: "flex", justifyContent: "space-between", gap: 12 }}>
                <span style={{ color: "var(--c-94a3b8)", flexShrink: 0 }}>Description:</span>
                <span style={{ color: "var(--c-ffffff)", minWidth: 0, textAlign: "right", overflowWrap: "anywhere" }}>{detailsTransaction.description || "—"}</span>
              </div>
              <div style={{ display: "flex", justifyContent: "space-between", gap: 12 }}>
                <span style={{ color: "var(--c-94a3b8)", flexShrink: 0 }}>Member:</span>
                <span style={{ color: "var(--c-ffffff)", minWidth: 0, textAlign: "right", overflowWrap: "anywhere" }}>{payerName(detailsTransaction) || "—"}</span>
              </div>
              <div style={{ display: "flex", justifyContent: "space-between" }}>
                <span style={{ color: "var(--c-94a3b8)" }}>Method:</span>
                <span style={{ color: "var(--c-ffffff)" }}>{detailsTransaction.payment_method_name || "—"}</span>
              </div>
              <div style={{ display: "flex", justifyContent: "space-between" }}>
                <span style={{ color: "var(--c-94a3b8)" }}>Category:</span>
                <span style={{ color: "var(--c-ffffff)" }}>
                  {detailsTransaction.transaction_type === "income"
                    ? detailsTransaction.income_category_name || "—"
                    : detailsTransaction.expense_category_name || "—"}
                </span>
              </div>
              {detailsTransaction.transaction_type === "income" && (
                <div style={{ display: "flex", justifyContent: "space-between" }}>
                  <span style={{ color: "var(--c-94a3b8)" }}>Status:</span>
                  <span style={{ fontWeight: 600, color: detailsTransaction.payment_status === "paid" ? "var(--c-4ade80)" : "var(--c-fbbf24)" }}>
                    {detailsTransaction.payment_status || "—"}
                  </span>
                </div>
              )}
            </div>

            {/* Returns recorded against this income or expense. */}
            {(detailsTransaction.transaction_type === "income" || detailsTransaction.transaction_type === "expense") && (
              <ReturnsSection record={detailsTransaction} returns={detailReturns} undoStates={undoStates} calendar={calendar} onOpen={setDetailsTransaction} />
            )}

            <TransactionNotes
              key={`${detailsTransaction.id}-${noteCounts[detailsTransaction.id] ?? 0}`}
              transactionId={detailsTransaction.id}
              onAdded={() => setNoteCounts((c) => ({ ...c, [detailsTransaction.id]: (c[detailsTransaction.id] ?? 0) + 1 }))}
            />

            {/* A reversal that was undone links to the record that put the money back. */}
            {undoStates[detailsTransaction.id]?.undone_by && (
              <button
                type="button"
                className="button ghost"
                onClick={() => setDetailsTransaction(undoStates[detailsTransaction.id].undone_by)}
                style={{ marginTop: 14, width: "100%" }}
              >
                Undone by #{undoStates[detailsTransaction.id].undone_by?.id} ›
              </button>
            )}

            {/* A return links back to the record it returns, an undo to the reversal it undid. */}
            {detailOriginal && (
              <button
                type="button"
                onClick={() => setDetailsTransaction(detailOriginal)}
                style={{
                  marginTop: 14,
                  width: "100%",
                  textAlign: "left",
                  background: "var(--c-0c0c0e)",
                  border: "1px solid var(--c-27272e)",
                  borderRadius: 8,
                  padding: "10px 12px",
                  cursor: "pointer",
                  font: "inherit",
                  display: "grid",
                  gap: 2,
                }}
              >
                <span style={{ fontSize: 11, color: "var(--c-64748b)", textTransform: "uppercase", letterSpacing: "0.04em", fontWeight: 700 }}>
                  {detailsTransaction.transaction_type === "income" || detailsTransaction.transaction_type === "expense" ? "Undoes" : "Reverses"}
                </span>
                <span style={{ fontSize: 13, color: "var(--c-ffffff)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  #{detailOriginal.id} · {detailOriginal.description} · {detailOriginal.amount.toFixed(2)} ETB ›
                </span>
              </button>
            )}

            <div style={{ display: "flex", gap: 8, marginTop: 18 }}>
              {/* A wrong amount, a duplicate or money given back: reverse all or part of it. */}
              {can("finance.reverse") && (detailsTransaction.transaction_type === "income" || detailsTransaction.transaction_type === "expense") && (() => {
                const left = detailsTransaction.amount - detailReturns.reduce((sum, r) => sum + r.amount, 0);
                const isInc = detailsTransaction.transaction_type === "income";
                return (
                  <button
                    className="button ghost"
                    disabled={left <= 0.004}
                    title={left <= 0.004 ? "Already reversed in full" : "Fix a mistake, a duplicate or money given back"}
                    onClick={() => setReturnFor(detailsTransaction)}
                    style={{ flex: 1, color: isInc ? "var(--c-fca5a5)" : "var(--c-86efac)" }}
                  >
                    {isInc ? "Reverse income" : "Reverse expense"}
                  </button>
                );
              })()}
              {/* A reversal made by mistake: put the amount back, keeping every record. */}
              {can("finance.reverse") && undoStates[detailsTransaction.id] && !undoStates[detailsTransaction.id].undone_by && (
                <button
                  className="button ghost"
                  disabled={!undoStates[detailsTransaction.id].can_undo}
                  title={undoStates[detailsTransaction.id].why_not ?? "Reversed by mistake? This puts the amount back"}
                  onClick={() => setUndoFor(detailsTransaction)}
                  style={{ flex: 1 }}
                >
                  Undo reversal
                </button>
              )}
              {/* The wrong payment method, category or description: correct it in place. */}
              {can("finance.edit.details") && (
                <button
                  className="button ghost"
                  title="Payment method, category or description. The amount and date stay as they are."
                  onClick={() => setCorrectFor(detailsTransaction)}
                  style={{ flex: 1 }}
                >
                  Correct details
                </button>
              )}
              <button className="button" onClick={() => setDetailsTransaction(null)} style={{ flex: 1 }}>
                Close
              </button>
            </div>
          </div>
        </div>
      )}

      {correctFor && (
        <CorrectDetailsModal
          record={correctFor}
          paymentMethods={paymentMethods}
          incomeCategories={incomeCategories}
          expenseCategories={expenseCategories}
          onClose={() => setCorrectFor(null)}
          onSaved={(tx) => {
            setCorrectFor(null);
            setDetailsTransaction(tx);
            setNoteCounts((c) => ({ ...c, [tx.id]: (c[tx.id] ?? 0) + 1 }));
            setRefreshKey((k) => k + 1);
          }}
        />
      )}

      {undoFor && (
        <UndoReversalModal
          reversal={undoFor}
          onClose={() => setUndoFor(null)}
          onSaved={() => {
            setUndoFor(null);
            loadDetailLinks(detailsTransaction);
            setRefreshKey((k) => k + 1);
          }}
        />
      )}

      {returnFor && (
        <ReturnModal
          record={returnFor}
          alreadyReturned={detailReturns.reduce((sum, r) => sum + r.amount, 0)}
          paymentMethods={paymentMethods}
          onClose={() => setReturnFor(null)}
          onSaved={() => {
            setReturnFor(null);
            loadDetailLinks(detailsTransaction);
            setRefreshKey((k) => k + 1);
          }}
        />
      )}
    </div>
  );
}

/** Reversals recorded against an income or expense, with what is left to reverse. */
function NoteIcon() {
  return (
    <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z" />
    </svg>
  );
}

function ReturnsSection({
  record,
  returns,
  undoStates,
  calendar,
  onOpen,
}: {
  record: TransactionDto;
  returns: TransactionDto[];
  undoStates: Record<number, ReversalUndoDto>;
  calendar: { calendar: "gc" | "et" };
  onOpen: (tx: TransactionDto) => void;
}) {
  const isInc = record.transaction_type === "income";
  const returned = returns.reduce((sum, r) => sum + r.amount, 0);
  const left = Math.max(0, record.amount - returned);
  const putBack = returns.reduce((sum, r) => sum + (undoStates[r.id]?.undone_by?.amount ?? 0), 0);
  return (
    <div style={{ marginTop: 14, display: "grid", gap: 8 }}>
      <div style={{ display: "flex", alignItems: "baseline", justifyContent: "space-between", gap: 8 }}>
        <span style={{ fontSize: 12, fontWeight: 700, color: "var(--c-cbd5e1)", textTransform: "uppercase", letterSpacing: "0.04em" }}>
          Reversals
        </span>
        {returns.length > 0 && (
          <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
            {returned.toFixed(2)} reversed · <strong style={{ color: "var(--c-ffffff)" }}>{left.toFixed(2)} ETB</strong> left
            {putBack > 0 ? ` · ${putBack.toFixed(2)} put back` : ""}
          </span>
        )}
      </div>
      {returns.length === 0 ? (
        <div style={{ fontSize: 12.5, color: "var(--c-64748b)" }}>None recorded.</div>
      ) : (
        <div style={{ border: "1px solid var(--c-27272e)", borderRadius: 8, overflow: "hidden" }}>
          {returns.map((r, i) => (
            <button
              key={r.id}
              type="button"
              onClick={() => onOpen(r)}
              style={{
                display: "grid",
                gridTemplateColumns: "minmax(0, 1fr) auto",
                gap: 10,
                width: "100%",
                textAlign: "left",
                background: "transparent",
                border: "none",
                borderTop: i === 0 ? "none" : "1px solid var(--c-222228)",
                padding: "8px 12px",
                cursor: "pointer",
                font: "inherit",
              }}
            >
              <span style={{ display: "grid", minWidth: 0 }}>
                <span style={{ fontSize: 12.5, color: "var(--c-e2e8f0)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {r.notes || r.description}
                </span>
                <span style={{ fontSize: 11, color: "var(--c-64748b)" }}>
                  #{r.id} · {formatDate(r.transaction_date, calendar)}
                  {r.payment_method_name ? ` · ${r.payment_method_name}` : ""}
                  {undoStates[r.id]?.undone_by ? ` · Undone by #${undoStates[r.id].undone_by?.id}` : ""}
                </span>
              </span>
              <span style={{ fontFamily: "monospace", fontWeight: 700, fontSize: 12.5, color: isInc ? "var(--c-f87171)" : "var(--c-4ade80)", whiteSpace: "nowrap" }}>
                {isInc ? "−" : "+"}
                {r.amount.toFixed(2)}
              </span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function ExportIcon() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <path d="M21 15V19C21 20.1 20.1 21 19 21H5C3.9 21 3 20.1 3 19V15" />
      <path d="M7 10L12 15L17 10" />
      <path d="M12 15V3" />
    </svg>
  );
}

function Th({
  children,
  sortable,
  onClick,
  active,
  dir,
  style: customStyle,
}: {
  children: any;
  sortable?: boolean;
  onClick?: () => void;
  active?: boolean;
  dir?: "asc" | "desc";
  style?: React.CSSProperties;
}) {
  return (
    <th
      onClick={sortable ? onClick : undefined}
      style={{
        padding: "12px 14px",
        textAlign: "left",
        userSelect: "none",
        cursor: sortable ? "pointer" : "default",
        color: active ? "var(--c-ffffff)" : "var(--c-94a3b8)",
        ...customStyle,
      }}
    >
      <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
        {children}
        {sortable && (
          <span style={{ color: active ? "var(--c-ffffff)" : "var(--c-64748b)", fontSize: 11 }}>
            {active ? (dir === "asc" ? "▲" : "▼") : "↕"}
          </span>
        )}
      </span>
    </th>
  );
}

function SummaryCard({
  label,
  value,
  color,
  prefix,
}: {
  label: string;
  value: number;
  color?: string;
  prefix?: string;
}) {
  return (
    <div
      style={{
        background: "var(--c-141417)",
        borderRadius: 10,
        padding: "14px 18px",
        minHeight: 72,
        border: "1px solid var(--c-27272e)",
        boxSizing: "border-box",
      }}
    >
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 8,
        }}
      >
        <span style={{ fontSize: 13, fontWeight: 500, color: "var(--c-94a3b8)" }}>{label}</span>
        <div style={{ fontSize: 18, fontWeight: 700, color: color || "var(--c-ffffff)", fontFamily: "monospace", whiteSpace: "nowrap" }}>
          {prefix || ""}{value.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} ETB
        </div>
      </div>
    </div>
  );
}

/** Who paid: the member, or for a group paid in one sum, the group. */
function payerName(tx: { member_name?: string | null; group_name?: string | null }): string | null {
  if (tx.member_name) return tx.member_name;
  if (tx.group_name) return `Group: ${tx.group_name}`;
  return null;
}

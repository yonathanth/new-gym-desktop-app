import { useState, useEffect, useMemo, useCallback } from "react";
import {
  serviceUsageList,
  serviceUsageDoorPass,
  serviceUsageStats,
  serviceUsageTotals,
  type ServiceUsageTotals,
  usageServiceList,
  type ServiceUsageDto,
  type ServiceUsageStatsDto,
  type UsageServiceDto,
} from "../api/tauri";
import { useCalendar } from "../CalendarContext";
import { formatDateForInput, parseInputToISO } from "../utils/date";
import RecordServiceUsageModal from "../components/RecordServiceUsageModal";
import DayPassResult from "../components/DayPassResult";
import BiometricIcons from "../components/BiometricIcons";
import { useDeviceBiometrics } from "../utils/accessDevice";

/** Drop-ins loaded per page of the table. */
const PAGE_SIZE = 100;

type DatePeriod = "all" | "today" | "thisWeek" | "thisMonth" | "custom";

export default function ServiceUsagePage({
  onNavigateToMember,
}: {
  onNavigateToMember?: (memberId: number) => void;
}) {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);

  const [records, setRecords] = useState<ServiceUsageDto[]>([]);
  // Figures for everything matching the filters, from the database; the table below
  // loads a page at a time.
  const [totals, setTotals] = useState<ServiceUsageTotals | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  const [stats, setStats] = useState<ServiceUsageStatsDto | null>(null);
  const [services, setServices] = useState<UsageServiceDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [openRecordModal, setOpenRecordModal] = useState(false);

  // Detail Modal State
  const [selectedDetail, setSelectedDetail] = useState<ServiceUsageDto | null>(null);
  // Faces and fingers at the door: a walk-in's are on their pass, a member's on themself.
  // Refreshed by the hooks whenever a capture finishes.
  const passBiometrics = useDeviceBiometrics("day_pass");
  const memberBiometrics = useDeviceBiometrics("member");
  const biometricsOf = (r: ServiceUsageDto) => {
    const b = r.customer_type === "member" && r.member_id != null ? memberBiometrics.get(r.member_id) : passBiometrics.get(r.id);
    return { face: b?.face ?? false, fingers: b?.fingers ?? 0 };
  };

  // A sold day pass shown again, to read out its PIN or capture a face or finger.
  const [doorPass, setDoorPass] = useState<ServiceUsageDto | null>(null);
  const [doorPassBusy, setDoorPassBusy] = useState(false);
  const [doorPassMessage, setDoorPassMessage] = useState<string | null>(null);

  const openDoorPass = async (r: ServiceUsageDto) => {
    setDoorPassBusy(true);
    setDoorPassMessage(null);
    try {
      const access = await serviceUsageDoorPass(r.id);
      if (access) {
        setSelectedDetail(null);
        setDoorPass({ ...r, door_access: access, door_access_error: null });
      } else {
        setDoorPassMessage("This drop-in does not open the door.");
      }
    } catch (err: any) {
      setDoorPassMessage(err?.message || (typeof err === "string" ? err : null) || "Could not open the door pass");
    } finally {
      setDoorPassBusy(false);
    }
  };
  useEffect(() => setDoorPassMessage(null), [selectedDetail]);

  // Filters
  const [customerTypeFilter, setCustomerTypeFilter] = useState<"all" | "member" | "walk_in">("all");
  const [serviceFilter, setServiceFilter] = useState<number | "all">("all");
  const [search, setSearch] = useState("");

  // Date Filters
  const [selectedPeriod, setSelectedPeriod] = useState<DatePeriod>("all");
  const [customStartDate, setCustomStartDate] = useState("");
  const [customEndDate, setCustomEndDate] = useState("");

  // Calculate resolved start and end ISO timestamps for query
  const resolvedDateRange = useMemo(() => {
    if (selectedPeriod === "all") {
      return { startIso: undefined, endIso: undefined };
    }
    if (selectedPeriod === "today") {
      const now = new Date();
      const start = new Date(now);
      start.setHours(0, 0, 0, 0);
      const end = new Date(now);
      end.setHours(23, 59, 59, 999);
      return { startIso: start.toISOString(), endIso: end.toISOString() };
    }
    if (selectedPeriod === "thisWeek") {
      const now = new Date();
      const start = new Date(now);
      const day = start.getDay();
      const diff = start.getDate() - day + (day === 0 ? -6 : 1); // Monday
      start.setDate(diff);
      start.setHours(0, 0, 0, 0);
      const end = new Date(now);
      end.setHours(23, 59, 59, 999);
      return { startIso: start.toISOString(), endIso: end.toISOString() };
    }
    if (selectedPeriod === "thisMonth") {
      const now = new Date();
      const start = new Date(now.getFullYear(), now.getMonth(), 1, 0, 0, 0, 0);
      const end = new Date(now.getFullYear(), now.getMonth() + 1, 0, 23, 59, 59, 999);
      return { startIso: start.toISOString(), endIso: end.toISOString() };
    }
    if (selectedPeriod === "custom") {
      const pStart = customStartDate ? parseInputToISO(customStartDate, calendar) : null;
      const pEnd = customEndDate ? parseInputToISO(customEndDate, calendar) : null;
      const startIso = pStart ? (pStart.includes("T") ? pStart : `${pStart}T00:00:00Z`) : undefined;
      const endIso = pEnd ? (pEnd.includes("T") ? pEnd : `${pEnd}T23:59:59Z`) : undefined;
      return { startIso, endIso };
    }
    return { startIso: undefined, endIso: undefined };
  }, [selectedPeriod, customStartDate, customEndDate, calendar]);

  // Search runs in the database, so it finds records beyond the loaded page. A short
  // pause keeps typing to one lookup.
  const [searchTerm, setSearchTerm] = useState("");
  useEffect(() => {
    const t = window.setTimeout(() => setSearchTerm(search.trim()), 250);
    return () => window.clearTimeout(t);
  }, [search]);

  const filters = useMemo(
    () => ({
      start_date: resolvedDateRange.startIso,
      end_date: resolvedDateRange.endIso,
      customer_type: customerTypeFilter === "all" ? undefined : customerTypeFilter,
      usage_service_id: serviceFilter === "all" ? undefined : serviceFilter,
      search: searchTerm || undefined,
    }),
    [customerTypeFilter, serviceFilter, resolvedDateRange, searchTerm]
  );

  const loadData = useCallback(async () => {
    setLoading(true);
    try {
      const [list, t, sStats, svcList] = await Promise.all([
        serviceUsageList({ ...filters, limit: PAGE_SIZE, offset: 0 }),
        serviceUsageTotals(filters),
        serviceUsageStats(),
        usageServiceList(),
      ]);
      setRecords(list);
      setTotals(t);
      setStats(sStats);
      setServices(svcList);
    } catch (e) {
      console.error("Failed to load drop-in data", e);
    } finally {
      setLoading(false);
    }
  }, [filters]);

  useEffect(() => {
    loadData();
  }, [loadData]);

  const loadMore = async () => {
    setLoadingMore(true);
    try {
      const next = await serviceUsageList({ ...filters, limit: PAGE_SIZE, offset: records.length });
      setRecords((prev) => [...prev, ...next]);
    } catch (e) {
      console.error("Failed to load more drop-ins", e);
    } finally {
      setLoadingMore(false);
    }
  };

  const filteredRecords = records;
  const matchingCount = totals?.count ?? records.length;

  // Figures for everything matching the filters, not just the loaded page.
  const currentViewRevenue = totals?.revenue ?? 0;
  const currentViewWalkins = totals?.walk_ins ?? 0;
  const currentViewMembers = totals?.members ?? 0;

  const formatDisplayDate = (isoStr: string) => {
    try {
      const d = new Date(isoStr);
      return formatDateForInput(d, calendar);
    } catch (_) {
      return isoStr.slice(0, 10);
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 20, padding: "24px 28px" }}>
      {/* Header */}
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 14 }}>
        <div>
          <h2 style={{ margin: 0, fontSize: 22, fontWeight: 700, color: "var(--c-ffffff)", letterSpacing: "-0.01em" }}>
            Drop-Ins
          </h2>
          <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)" }}>
            Track daily gym passes, spa sessions, and facility visits with automatic financial ledger integration.
          </p>
        </div>

        <button
          type="button"
          className="button primary"
          onClick={() => setOpenRecordModal(true)}
          style={{
            fontSize: 13,
            padding: "9px 18px",
            fontWeight: 700,
            display: "flex",
            alignItems: "center",
            gap: 8,
            background: "var(--c-f1f5f9)",
            color: "var(--c-0f172a)",
          }}
        >
          <span style={{ fontSize: 15, fontWeight: 800 }}>+</span>
          <span>Record Drop-In</span>
        </button>
      </div>

      {/* KPI Metrics Row */}
      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))", gap: 14 }}>
        <div
          style={{
            background: "var(--c-141417)",
            border: "1px solid var(--c-27272e)",
            borderRadius: 10,
            padding: "16px 18px",
            display: "flex",
            flexDirection: "column",
            gap: 4,
          }}
        >
          <span style={{ fontSize: 12, fontWeight: 600, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.04em" }}>
            {selectedPeriod === "all" ? "Total Drop-Ins" : selectedPeriod === "today" ? "Today's Drop-Ins" : "Filtered Drop-Ins"}
          </span>
          <span style={{ fontSize: 24, fontWeight: 800, color: "var(--c-ffffff)", fontFamily: "monospace" }}>
            {selectedPeriod === "all" ? (stats?.total_count ?? matchingCount) : matchingCount}
          </span>
          <span style={{ fontSize: 11, color: "var(--c-64748b)" }}>
            {selectedPeriod === "all" ? "All-time visits" : `${matchingCount} visits in period`}
          </span>
        </div>

        <div
          style={{
            background: "var(--c-141417)",
            border: "1px solid var(--c-27272e)",
            borderRadius: 10,
            padding: "16px 18px",
            display: "flex",
            flexDirection: "column",
            gap: 4,
          }}
        >
          <span style={{ fontSize: 12, fontWeight: 600, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.04em" }}>
            {selectedPeriod === "today" ? "Today's Revenue" : "Period Revenue"}
          </span>
          <span style={{ fontSize: 24, fontWeight: 800, color: "var(--c-4ade80)", fontFamily: "monospace" }}>
            {Number(selectedPeriod === "today" ? (stats?.today_revenue ?? currentViewRevenue) : currentViewRevenue).toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} ETB
          </span>
          <span style={{ fontSize: 11, color: "var(--c-64748b)" }}>Income posted to ledger</span>
        </div>

        <div
          style={{
            background: "var(--c-141417)",
            border: "1px solid var(--c-27272e)",
            borderRadius: 10,
            padding: "16px 18px",
            display: "flex",
            flexDirection: "column",
            gap: 4,
          }}
        >
          <span style={{ fontSize: 12, fontWeight: 600, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.04em" }}>
            Customer Breakdown
          </span>
          <div style={{ display: "flex", alignItems: "baseline", gap: 8 }}>
            <span style={{ fontSize: 20, fontWeight: 800, color: "var(--c-ffffff)", fontFamily: "monospace" }}>
              {selectedPeriod === "all" ? (stats?.walk_in_count ?? currentViewWalkins) : currentViewWalkins}
            </span>
            <span style={{ fontSize: 11, color: "var(--c-94a3b8)" }}>Walk-ins</span>
            <span style={{ fontSize: 14, color: "var(--c-475569)" }}>|</span>
            <span style={{ fontSize: 20, fontWeight: 800, color: "var(--c-ffffff)", fontFamily: "monospace" }}>
              {selectedPeriod === "all" ? (stats?.member_count ?? currentViewMembers) : currentViewMembers}
            </span>
            <span style={{ fontSize: 11, color: "var(--c-94a3b8)" }}>Members</span>
          </div>
          <span style={{ fontSize: 11, color: "var(--c-64748b)" }}>Distribution in period</span>
        </div>

        <div
          style={{
            background: "var(--c-141417)",
            border: "1px solid var(--c-27272e)",
            borderRadius: 10,
            padding: "16px 18px",
            display: "flex",
            flexDirection: "column",
            gap: 4,
          }}
        >
          <span style={{ fontSize: 12, fontWeight: 600, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.04em" }}>
            All-Time Total
          </span>
          <span style={{ fontSize: 24, fontWeight: 800, color: "var(--c-ffffff)", fontFamily: "monospace" }}>
            {stats?.total_count ?? 0}
          </span>
          <span style={{ fontSize: 11, color: "var(--c-64748b)" }}>Lifetime drop-in records</span>
        </div>
      </div>

      {/* Filter and Date Bar */}
      <div
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 10,
          padding: "14px 18px",
          display: "flex",
          flexDirection: "column",
          gap: 12,
        }}
      >
        {/* Top Controls Row: Customer Type, Offerings & Search */}
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 12 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            {/* Customer Type Filter */}
            <div style={{ display: "flex", background: "var(--c-0c0c0e)", padding: 3, borderRadius: 8, border: "1px solid var(--c-27272e)" }}>
              {(["all", "walk_in", "member"] as const).map((type) => {
                const active = customerTypeFilter === type;
                const label = type === "all" ? "All Customers" : type === "walk_in" ? "Walk-ins" : "Members";
                return (
                  <button
                    key={type}
                    type="button"
                    onClick={() => setCustomerTypeFilter(type)}
                    style={{
                      padding: "5px 12px",
                      borderRadius: 6,
                      fontSize: 12,
                      fontWeight: 600,
                      cursor: "pointer",
                      border: "none",
                      background: active ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
                      color: active ? "var(--c-ffffff)" : "var(--c-94a3b8)",
                      transition: "all 120ms ease",
                    }}
                  >
                    {label}
                  </button>
                );
              })}
            </div>

            {/* Service Offering Filter */}
            <select
              className="input"
              value={serviceFilter}
              onChange={(e) => setServiceFilter(e.target.value === "all" ? "all" : Number(e.target.value))}
              style={{ fontSize: 12.5, minWidth: 160 }}
            >
              <option value="all">All Offerings</option>
              {services.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.name}
                </option>
              ))}
            </select>
          </div>

          {/* Search Input */}
          <div style={{ minWidth: 220, flex: "0 1 280px" }}>
            <input
              type="text"
              className="input"
              placeholder="Search by customer, offering..."
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              style={{ width: "100%", fontSize: 12.5 }}
            />
          </div>
        </div>

        {/* Date Filter Row: Presets & Custom Range */}
        <div
          style={{
            display: "flex",
            alignItems: "center",
            flexWrap: "wrap",
            gap: 10,
            paddingTop: 10,
            borderTop: "1px solid var(--c-202026)",
          }}
        >
          <span style={{ fontSize: 11.5, fontWeight: 700, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.04em", marginRight: 2 }}>
            Date Range:
          </span>

          <div style={{ display: "flex", background: "var(--c-0c0c0e)", padding: 3, borderRadius: 8, border: "1px solid var(--c-27272e)", gap: 2 }}>
            {(
              [
                { id: "all", label: "All Time" },
                { id: "today", label: "Today" },
                { id: "thisWeek", label: "This Week" },
                { id: "thisMonth", label: "This Month" },
                { id: "custom", label: "Custom" },
              ] as const
            ).map((p) => {
              const active = selectedPeriod === p.id;
              return (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => setSelectedPeriod(p.id)}
                  style={{
                    padding: "4px 11px",
                    borderRadius: 6,
                    fontSize: 12,
                    fontWeight: 600,
                    cursor: "pointer",
                    border: "none",
                    background: active ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
                    color: active ? "var(--c-ffffff)" : "var(--c-94a3b8)",
                    transition: "all 120ms ease",
                  }}
                >
                  {p.label}
                </button>
              );
            })}
          </div>

          {/* Custom Date Pickers */}
          {selectedPeriod === "custom" && (
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <span style={{ fontSize: 11.5, color: "var(--c-94a3b8)" }}>From:</span>
                <input
                  type="text"
                  className="input"
                  placeholder={mode === "et" ? "DD/MM/YYYY" : "YYYY-MM-DD"}
                  value={customStartDate}
                  onChange={(e) => setCustomStartDate(e.target.value)}
                  style={{ width: 120, fontSize: 12, padding: "5px 8px" }}
                />
              </div>

              <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <span style={{ fontSize: 11.5, color: "var(--c-94a3b8)" }}>To:</span>
                <input
                  type="text"
                  className="input"
                  placeholder={mode === "et" ? "DD/MM/YYYY" : "YYYY-MM-DD"}
                  value={customEndDate}
                  onChange={(e) => setCustomEndDate(e.target.value)}
                  style={{ width: 120, fontSize: 12, padding: "5px 8px" }}
                />
              </div>

              {(customStartDate || customEndDate) && (
                <button
                  type="button"
                  className="button ghost"
                  onClick={() => {
                    setCustomStartDate("");
                    setCustomEndDate("");
                  }}
                  style={{ padding: "4px 8px", fontSize: 11.5 }}
                >
                  Clear Dates
                </button>
              )}
            </div>
          )}
        </div>
      </div>

      {/* Table Section */}
      <div
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 10,
          overflow: "hidden",
        }}
      >
        <div style={{ overflowX: "auto" }}>
          <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left" }}>
            <thead>
              <tr style={{ background: "var(--c-0c0c0e)", borderBottom: "1px solid var(--c-27272e)" }}>
                <th style={{ padding: "12px 14px", fontSize: 11, fontWeight: 700, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em" }}>
                  #ID
                </th>
                <th style={{ padding: "12px 14px", fontSize: 11, fontWeight: 700, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em" }}>
                  Date
                </th>
                <th style={{ padding: "12px 14px", fontSize: 11, fontWeight: 700, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em" }}>
                  Customer
                </th>
                <th style={{ padding: "12px 14px", fontSize: 11, fontWeight: 700, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em" }}>
                  Offering
                </th>
                <th style={{ padding: "12px 14px", fontSize: 11, fontWeight: 700, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em" }}>
                  Qty
                </th>
                <th style={{ padding: "12px 14px", fontSize: 11, fontWeight: 700, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em" }}>
                  Amount
                </th>
                <th style={{ padding: "12px 14px", fontSize: 11, fontWeight: 700, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.05em" }}>
                  Payment Method
                </th>
              </tr>
            </thead>
            <tbody>
              {loading ? (
                <tr>
                  <td colSpan={7} style={{ padding: "36px 16px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
                    Loading drop-ins...
                  </td>
                </tr>
              ) : filteredRecords.length === 0 ? (
                <tr>
                  <td colSpan={7} style={{ padding: "36px 16px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
                    No drop-in records found for this period. Click "+ Record Drop-In" above to log a new entry.
                  </td>
                </tr>
              ) : (
                filteredRecords.map((r) => {
                  const isMember = r.customer_type === "member";

                  return (
                    <tr
                      key={r.id}
                      onClick={() => setSelectedDetail(r)}
                      style={{
                        borderBottom: "1px solid var(--c-222228)",
                        cursor: "pointer",
                        transition: "background 100ms ease",
                      }}
                      onMouseEnter={(e) => (e.currentTarget.style.background = "rgba(var(--rgb-ov), 0.03)")}
                      onMouseLeave={(e) => (e.currentTarget.style.background = "transparent")}
                    >
                      <td style={{ padding: "12px 14px" }}>
                        <span style={{ fontFamily: "monospace", fontSize: 11.5, fontWeight: 600, color: "var(--c-cbd5e1)" }}>
                          #{r.id}
                        </span>
                      </td>

                      <td style={{ padding: "12px 14px", fontSize: 12.5, color: "var(--c-cbd5e1)", whiteSpace: "nowrap" }}>
                        {formatDisplayDate(r.usage_date)}
                      </td>

                      <td style={{ padding: "12px 14px" }}>
                        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                          <span style={{ fontWeight: 700, color: "var(--c-ffffff)", fontSize: 13 }}>
                            {r.customer_name}
                          </span>
                          <BiometricIcons {...biometricsOf(r)} />

                          <span
                            style={{
                              fontSize: 10,
                              fontWeight: 700,
                              padding: "2px 6px",
                              borderRadius: 4,
                              background: isMember ? "rgba(var(--rgb-ov), 0.12)" : "rgba(251, 146, 60, 0.15)",
                              color: isMember ? "var(--c-ffffff)" : "var(--c-fb923c)",
                            }}
                          >
                            {isMember ? "Member" : "Walk-in"}
                          </span>

                          {r.customer_phone && (
                            <span style={{ fontSize: 11, color: "var(--c-64748b)" }}>
                              ({r.customer_phone})
                            </span>
                          )}
                        </div>
                      </td>

                      <td style={{ padding: "12px 14px" }}>
                        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                          <div
                            style={{
                              width: 8,
                              height: 8,
                              borderRadius: "50%",
                              background: r.service_color || "var(--c-ffffff)",
                              flexShrink: 0,
                            }}
                          />
                          <div>
                            <span style={{ fontWeight: 600, color: "var(--c-ffffff)", fontSize: 13 }}>
                              {r.service_name}
                            </span>
                            <span
                              style={{
                                marginLeft: 6,
                                fontSize: 10.5,
                                color: "var(--c-94a3b8)",
                                textTransform: "capitalize",
                              }}
                            >
                              ({r.service_category.replace("_", " ")})
                            </span>
                            {r.trainer_name && (
                              <div style={{ fontSize: 11, color: "var(--c-94a3b8)", marginTop: 2 }}>with {r.trainer_name}</div>
                            )}
                          </div>
                        </div>
                      </td>

                      <td style={{ padding: "12px 14px", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)" }}>
                        {r.quantity}
                      </td>

                      <td style={{ padding: "12px 14px" }}>
                        <span style={{ fontWeight: 700, color: "var(--c-4ade80)", fontSize: 13, fontFamily: "monospace" }}>
                          {Number(r.total_amount).toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} ETB
                        </span>
                      </td>

                      <td style={{ padding: "12px 14px", fontSize: 12, color: "var(--c-cbd5e1)" }}>
                        {r.payment_method_name || "Cash"}
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>
        {records.length > 0 && (
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              gap: 12,
              padding: "12px 16px",
              borderTop: "1px solid var(--c-27272e)",
              fontSize: 12.5,
              color: "var(--c-94a3b8)",
            }}
          >
            <span>
              Showing {records.length} of {matchingCount}
            </span>
            {records.length < matchingCount && (
              <button
                type="button"
                className="button ghost"
                onClick={loadMore}
                disabled={loadingMore}
                style={{ fontSize: 12.5, padding: "6px 14px" }}
              >
                {loadingMore ? "Loading..." : `Load ${Math.min(PAGE_SIZE, matchingCount - records.length)} more`}
              </button>
            )}
          </div>
        )}
      </div>

      {/* Record Usage Modal */}
      <RecordServiceUsageModal
        open={openRecordModal}
        onClose={() => setOpenRecordModal(false)}
        onRecorded={loadData}
      />

      {/* Detail Card Modal */}
      {selectedDetail && (
        <div
          style={{
            position: "fixed",
            top: 0,
            left: 0,
            right: 0,
            bottom: 0,
            background: "rgba(var(--rgb-shade), calc(0.75 * var(--shade-k)))",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            zIndex: 9999,
            padding: 16,
          }}
          onClick={() => setSelectedDetail(null)}
        >
          <div
            style={{
              background: "var(--c-141417)",
              border: "1px solid var(--c-27272e)",
              borderRadius: 12,
              width: "100%",
              maxWidth: 520,
              maxHeight: "90vh",
              overflowY: "auto",
              boxShadow: "0 20px 40px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
              display: "flex",
              flexDirection: "column",
            }}
            onClick={(e) => e.stopPropagation()}
          >
            {/* Modal Header */}
            <div
              style={{
                padding: "16px 20px",
                borderBottom: "1px solid var(--c-27272e)",
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
              }}
            >
              <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
                  Drop-In Details
                </h3>
                <span style={{ fontSize: 11, fontFamily: "monospace", padding: "2px 7px", borderRadius: 4, background: "rgba(var(--rgb-ov), 0.08)", color: "var(--c-cbd5e1)" }}>
                  #USG-{selectedDetail.id}
                </span>
              </div>
              <button
                type="button"
                className="button ghost"
                onClick={() => setSelectedDetail(null)}
                style={{ padding: "4px 8px", fontSize: 13, color: "var(--c-94a3b8)" }}
              >
                ✕
              </button>
            </div>

            {/* Modal Body */}
            <div style={{ padding: "18px 20px", display: "flex", flexDirection: "column", gap: 14 }}>
              {/* Customer Section */}
              <div
                style={{
                  background: "var(--c-0c0c0e)",
                  border: "1px solid var(--c-222228)",
                  borderRadius: 8,
                  padding: "12px 14px",
                }}
              >
                <div style={{ fontSize: 11, fontWeight: 700, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.04em", marginBottom: 6 }}>
                  Customer
                </div>
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                  <div>
                    <div style={{ fontSize: 14, fontWeight: 700, color: "var(--c-ffffff)", display: "flex", alignItems: "center", gap: 6 }}>
                      {selectedDetail.customer_name}
                      <BiometricIcons {...biometricsOf(selectedDetail)} />
                    </div>
                    {(() => {
                      const b = biometricsOf(selectedDetail);
                      const parts = [b.face && "Face", b.fingers > 0 && (b.fingers === 1 ? "1 fingerprint" : `${b.fingers} fingerprints`)].filter(Boolean);
                      return (
                        <div style={{ fontSize: 12, color: "var(--c-94a3b8)", marginTop: 2 }}>
                          At the door: {parts.length ? parts.join(" and ") : "no face or fingerprint taken"}
                        </div>
                      );
                    })()}
                    {selectedDetail.customer_phone && (
                      <div style={{ fontSize: 12, color: "var(--c-94a3b8)", marginTop: 2 }}>
                        Phone: {selectedDetail.customer_phone}
                      </div>
                    )}
                  </div>
                  <span
                    style={{
                      fontSize: 11,
                      fontWeight: 700,
                      padding: "3px 8px",
                      borderRadius: 6,
                      background: selectedDetail.customer_type === "member" ? "rgba(var(--rgb-ov), 0.12)" : "rgba(251, 146, 60, 0.15)",
                      color: selectedDetail.customer_type === "member" ? "var(--c-ffffff)" : "var(--c-fb923c)",
                    }}
                  >
                    {selectedDetail.customer_type === "member" ? "Member" : "Walk-in Guest"}
                  </span>
                </div>

                {selectedDetail.customer_type === "member" && selectedDetail.member_id && onNavigateToMember && (
                  <div style={{ marginTop: 8, paddingTop: 8, borderTop: "1px solid var(--c-1a1a20)" }}>
                    <button
                      type="button"
                      onClick={() => {
                        const mid = selectedDetail.member_id!;
                        setSelectedDetail(null);
                        onNavigateToMember(mid);
                      }}
                      className="button ghost"
                      style={{ fontSize: 12, padding: "4px 8px", color: "var(--c-ffffff)" }}
                    >
                      View Member Profile →
                    </button>
                  </div>
                )}
              </div>

              {/* Offering Details */}
              <div
                style={{
                  background: "var(--c-0c0c0e)",
                  border: "1px solid var(--c-222228)",
                  borderRadius: 8,
                  padding: "12px 14px",
                }}
              >
                <div style={{ fontSize: 11, fontWeight: 700, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.04em", marginBottom: 8 }}>
                  Offering Information
                </div>

                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 8 }}>
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    <div
                      style={{
                        width: 10,
                        height: 10,
                        borderRadius: "50%",
                        background: selectedDetail.service_color || "var(--c-ffffff)",
                      }}
                    />
                    <span style={{ fontSize: 13.5, fontWeight: 700, color: "var(--c-ffffff)" }}>
                      {selectedDetail.service_name}
                    </span>
                  </div>
                  <span
                    style={{
                      fontSize: 10.5,
                      textTransform: "uppercase",
                      padding: "2px 6px",
                      borderRadius: 4,
                      background: "rgba(var(--rgb-ov), 0.06)",
                      color: "var(--c-cbd5e1)",
                    }}
                  >
                    {selectedDetail.service_category.replace("_", " ")}
                  </span>
                </div>

                <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8, fontSize: 12 }}>
                  <div>
                    <span style={{ color: "var(--c-94a3b8)" }}>Unit Price: </span>
                    <span style={{ fontWeight: 600, color: "var(--c-ffffff)", fontFamily: "monospace" }}>
                      {selectedDetail.unit_price} ETB
                    </span>
                  </div>
                  <div>
                    <span style={{ color: "var(--c-94a3b8)" }}>Quantity: </span>
                    <span style={{ fontWeight: 600, color: "var(--c-ffffff)", fontFamily: "monospace" }}>
                      {selectedDetail.quantity}
                    </span>
                  </div>
                </div>
              </div>

              {/* Payment & Financials */}
              <div
                style={{
                  background: "var(--c-0c0c0e)",
                  border: "1px solid var(--c-222228)",
                  borderRadius: 8,
                  padding: "12px 14px",
                }}
              >
                <div style={{ fontSize: 11, fontWeight: 700, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.04em", marginBottom: 8 }}>
                  Payment & Financial Ledger
                </div>

                <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10, fontSize: 12 }}>
                  <div>
                    <span style={{ color: "var(--c-94a3b8)" }}>Total Charged:</span>
                    <div style={{ fontSize: 15, fontWeight: 800, color: "var(--c-4ade80)", fontFamily: "monospace", marginTop: 2 }}>
                      {Number(selectedDetail.total_amount).toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} ETB
                    </div>
                  </div>

                  <div>
                    <span style={{ color: "var(--c-94a3b8)" }}>Payment Method:</span>
                    <div style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)", marginTop: 2 }}>
                      {selectedDetail.payment_method_name || "Cash"}
                    </div>
                  </div>

                  <div>
                    <span style={{ color: "var(--c-94a3b8)" }}>Trainer / Instructor:</span>
                    <div style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)", marginTop: 2 }}>
                      {selectedDetail.trainer_name || "—"}
                    </div>
                  </div>

                  <div>
                    <span style={{ color: "var(--c-94a3b8)" }}>Status:</span>
                    <div style={{ fontSize: 12, fontWeight: 700, color: "var(--c-4ade80)", marginTop: 2 }}>
                      Paid
                    </div>
                  </div>

                  <div>
                    <span style={{ color: "var(--c-94a3b8)" }}>Ledger Record:</span>
                    <div style={{ fontSize: 12, fontWeight: 600, color: "var(--c-cbd5e1)", marginTop: 2, fontFamily: "monospace" }}>
                      {selectedDetail.transaction_id ? `#TX-${selectedDetail.transaction_id}` : "None"}
                    </div>
                  </div>
                </div>
              </div>

              {/* Date */}
              <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12, padding: "0 4px" }}>
                <span style={{ color: "var(--c-94a3b8)" }}>Usage Date:</span>
                <span style={{ fontWeight: 600, color: "var(--c-cbd5e1)" }}>
                  {formatDisplayDate(selectedDetail.usage_date)}
                </span>
              </div>

              {/* Notes / Remarks */}
              <div
                style={{
                  background: "var(--c-0c0c0e)",
                  border: "1px solid var(--c-222228)",
                  borderRadius: 8,
                  padding: "12px 14px",
                }}
              >
                <div style={{ fontSize: 11, fontWeight: 700, color: "var(--c-94a3b8)", textTransform: "uppercase", letterSpacing: "0.04em", marginBottom: 4 }}>
                  Notes & Remarks
                </div>
                <div style={{ fontSize: 12.5, color: selectedDetail.notes ? "var(--c-ffffff)" : "var(--c-64748b)", lineHeight: 1.4 }}>
                  {selectedDetail.notes || "No remarks entered for this drop-in."}
                </div>
              </div>
            </div>

            {/* Modal Footer */}
            <div
              style={{
                padding: "14px 20px",
                borderTop: "1px solid var(--c-27272e)",
                display: "flex",
                justifyContent: "flex-end",
                alignItems: "center",
                gap: 8,
              }}
            >
              {doorPassMessage && (
                <span style={{ fontSize: 12, color: "var(--c-fb923c)", marginRight: "auto" }}>{doorPassMessage}</span>
              )}
              <button
                type="button"
                className="button"
                onClick={() => openDoorPass(selectedDetail)}
                disabled={doorPassBusy}
                style={{ fontSize: 13, padding: "6px 14px" }}
              >
                {doorPassBusy ? "Opening…" : "Door pass"}
              </button>
              <button
                type="button"
                className="button ghost"
                onClick={() => setSelectedDetail(null)}
                style={{ fontSize: 13, padding: "6px 18px" }}
              >
                Close
              </button>
            </div>
          </div>
        </div>
      )}

      {doorPass && <DayPassResult passes={[doorPass]} onClose={() => setDoorPass(null)} />}
    </div>
  );
}

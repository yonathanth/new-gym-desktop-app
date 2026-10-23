import { useEffect, useMemo, useState } from "react";
import AddonBadges, { useMemberAddonBadges } from "../components/AddonBadges";
import { useAddonSubscriptions } from "../utils/addonSubscriptionsConfig";
import {
  attendanceListByDate,
  type AttendanceListItemDto,
  type AttendanceSessionFilter,
  attendanceCountByDate,
  attendanceStatsByDate,
  type AttendanceStatsDto,
} from "../api/tauri";
import { useCalendar } from "../CalendarContext";
import {
  formatDate,
  formatDateForInput,
  parseInputToISO,
  todayLocalISO,
} from "../utils/date";
import { useAttendanceSessionTracking } from "../utils/attendanceSessionConfig";
import { usePlanColors } from "../utils/planColorsConfig";

type SortKey = "id" | "name" | "due" | "checked_in_at";

export default function AttendancePage() {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);
  const sessionTrackingEnabled = useAttendanceSessionTracking();

  const [dateInput, setDateInput] = useState<string>(
    mode === "gc" ? todayLocalISO() : formatDateForInput(new Date(), calendar)
  );

  useEffect(() => {
    setDateInput(
      mode === "gc" ? todayLocalISO() : formatDateForInput(new Date(), calendar)
    );
  }, [mode, calendar]);

  const [search, setSearch] = useState("");
  const [items, setItems] = useState<AttendanceListItemDto[]>([]);
  // Add-ons for the members in view: an active membership with a lapsed add-on is
  // exactly what the desk needs to see at check-in.
  const addonsEnabled = useAddonSubscriptions();
  const planColors = usePlanColors();
  const addonsByMember = useMemberAddonBadges(addonsEnabled ? items.map((it) => it.id) : []);
  const [loading, setLoading] = useState(false);
  const [statsLoading, setStatsLoading] = useState(false);
  const [page, setPage] = useState(0);
  const [limit, setLimit] = useState(20);
  const [sortBy, setSortBy] = useState<SortKey>("checked_in_at");
  const [sortOrder, setSortOrder] = useState<"asc" | "desc">("desc");
  const [totalCount, setTotalCount] = useState<number>(0);
  const [stats, setStats] = useState<AttendanceStatsDto | null>(null);
  const [startHour, setStartHour] = useState<string>("");
  const [endHour, setEndHour] = useState<string>("");
  const [sessionFilter, setSessionFilter] = useState<AttendanceSessionFilter>("all");

  const fetchList = async () => {
    const iso = parseInputToISO(dateInput, calendar) || "";
    setLoading(true);
    setStatsLoading(true);
    const startHourNum = startHour === "" ? null : Number(startHour);
    const endHourNum = endHour === "" ? null : Number(endHour);
    const effectiveFilter: AttendanceSessionFilter = sessionTrackingEnabled ? sessionFilter : "all";
    try {
      const [res, cnt, s] = await Promise.all([
        attendanceListByDate({
          date: iso,
          search: search.trim() || undefined,
          sort_by: sortBy,
          sort_order: sortOrder,
          limit,
          offset: page * limit,
          start_hour: startHourNum,
          end_hour: endHourNum,
          session_filter: effectiveFilter,
        }),
        attendanceCountByDate({
          date: iso,
          start_hour: startHourNum,
          end_hour: endHourNum,
          session_filter: effectiveFilter,
        }),
        attendanceStatsByDate({
          date: iso,
          start_hour: startHourNum,
          end_hour: endHourNum,
          session_filter: effectiveFilter,
        }),
      ]);
      setItems(res);
      setTotalCount(cnt.count);
      setStats(s);
    } finally {
      setLoading(false);
      setStatsLoading(false);
    }
  };

  useEffect(() => {
    fetchList();
  }, [
    dateInput,
    search,
    page,
    limit,
    sortBy,
    sortOrder,
    startHour,
    endHour,
    sessionFilter,
    sessionTrackingEnabled,
  ]);

  useEffect(() => {
    const t = setInterval(() => {
      fetchList();
    }, 60_000);
    return () => clearInterval(t);
  }, [
    dateInput,
    search,
    page,
    limit,
    sortBy,
    sortOrder,
    startHour,
    endHour,
    sessionFilter,
    sessionTrackingEnabled,
  ]);

  const handleSort = (key: SortKey) => {
    if (sortBy === key) {
      setSortOrder(sortOrder === "asc" ? "desc" : "asc");
      return;
    }
    setSortBy(key);
    setSortOrder(key === "checked_in_at" ? "desc" : "asc");
  };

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
      {/* Header */}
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
            Check-ins & Daily Logs
          </h2>
          <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)" }}>
            {sessionTrackingEnabled
              ? "Live attendance tracking, workout session statuses, and daily entrance history."
              : "Live attendance tracking and daily entrance history."}
          </p>
        </div>

        <button
          className="button ghost"
          onClick={() => fetchList()}
          style={{ fontSize: 13, padding: "7px 14px" }}
        >
          Refresh Feed
        </button>
      </div>

      {/* Segmented Pill Tabs (Only visible when session tracking is enabled) */}
      {sessionTrackingEnabled && (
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
            onClick={() => {
              setSessionFilter("all");
              setPage(0);
            }}
            style={{
              background: sessionFilter === "all" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
              border: sessionFilter === "all" ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
              color: sessionFilter === "all" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
              borderRadius: 6,
              padding: "6px 14px",
              fontSize: 13,
              fontWeight: sessionFilter === "all" ? 600 : 500,
              cursor: "pointer",
              transition: "all 120ms ease",
            }}
          >
            All Check-ins
          </button>

          <button
            onClick={() => {
              setSessionFilter("on_floor");
              setPage(0);
            }}
            style={{
              background: sessionFilter === "on_floor" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
              border: sessionFilter === "on_floor" ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
              color: sessionFilter === "on_floor" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
              borderRadius: 6,
              padding: "6px 14px",
              fontSize: 13,
              fontWeight: sessionFilter === "on_floor" ? 600 : 500,
              cursor: "pointer",
              transition: "all 120ms ease",
            }}
          >
            Currently Active (On Floor)
          </button>

          <button
            onClick={() => {
              setSessionFilter("likely_left");
              setPage(0);
            }}
            style={{
              background: sessionFilter === "likely_left" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
              border: sessionFilter === "likely_left" ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
              color: sessionFilter === "likely_left" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
              borderRadius: 6,
              padding: "6px 14px",
              fontSize: 13,
              fontWeight: sessionFilter === "likely_left" ? 600 : 500,
              cursor: "pointer",
              transition: "all 120ms ease",
            }}
          >
            Completed Sessions
          </button>
        </div>
      )}

      {/* Summary Cards */}
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(4, minmax(0, 1fr))",
          gap: 14,
          width: "100%",
          boxSizing: "border-box",
        }}
      >
        <StatCard label="Total Check-ins" value={stats?.total} loading={statsLoading} />
        <StatCard label="Unique Members" value={stats?.unique_members} loading={statsLoading} />
        <StatCard
          label="Top Service"
          value={stats?.service_counts?.[0]?.service_name || "—"}
          helper={stats?.service_counts?.[0]?.count ? `${stats.service_counts[0].count} visits` : ""}
          loading={statsLoading}
        />
        <StatCard
          label="Active Service Plans"
          value={stats?.service_counts?.length}
          loading={statsLoading}
        />
      </div>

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
            Filter Check-in Records
          </span>

          <button
            className="button ghost"
            onClick={() => {
              setDateInput(mode === "gc" ? todayLocalISO() : formatDateForInput(new Date(), calendar));
              setSearch("");
              setStartHour("");
              setEndHour("");
              setPage(0);
            }}
            style={{ fontSize: 12, padding: "4px 10px" }}
          >
            Reset to Today
          </button>
        </div>

        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))",
            gap: 10,
          }}
        >
          {/* Date Input */}
          <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
            <input
              type={mode === "gc" ? "date" : "text"}
              className="input"
              value={dateInput}
              onChange={(e) => {
                setDateInput(e.target.value);
                setPage(0);
              }}
              placeholder={mode === "gc" ? "All dates" : "All dates (or yyyy-MM-dd)"}
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", fontSize: 13, flex: 1 }}
            />
            {dateInput && (
              <button
                className="button ghost"
                onClick={() => {
                  setDateInput("");
                  setPage(0);
                }}
                style={{ padding: "6px 10px", fontSize: 12 }}
              >
                All
              </button>
            )}
          </div>

          {/* Search Member */}
          <div style={{ position: "relative" }}>
            <input
              className="input"
              placeholder="Search member / phone / ID..."
              value={search}
              onChange={(e) => {
                setSearch(e.target.value);
                setPage(0);
              }}
              style={{ paddingLeft: 34, background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", fontSize: 13, width: "100%" }}
            />
            <div
              style={{
                position: "absolute",
                left: 10,
                top: "50%",
                transform: "translateY(-50%)",
                color: "var(--c-94a3b8)",
                pointerEvents: "none",
                display: "grid",
                placeItems: "center",
              }}
            >
              <SearchIcon />
            </div>
          </div>

          {/* Hour Range */}
          <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
            <select
              className="select"
              value={startHour}
              onChange={(e) => {
                setStartHour(e.target.value);
                setPage(0);
              }}
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", fontSize: 13 }}
            >
              <option value="">Start Hour</option>
              {Array.from({ length: 24 }).map((_, i) => (
                <option key={i} value={i}>
                  {String(i).padStart(2, "0")}:00
                </option>
              ))}
            </select>
            <span style={{ color: "var(--c-94a3b8)", fontSize: 12 }}>to</span>
            <select
              className="select"
              value={endHour}
              onChange={(e) => {
                setEndHour(e.target.value);
                setPage(0);
              }}
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", fontSize: 13 }}
            >
              <option value="">End Hour</option>
              {Array.from({ length: 24 }).map((_, i) => (
                <option key={i} value={i}>
                  {String(i).padStart(2, "0")}:00
                </option>
              ))}
            </select>
          </div>
        </div>
      </div>

      {/* Check-ins Table Card */}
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
            Attendance Feed ({items.length})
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
                <Th sortable onClick={() => handleSort("id")} active={sortBy === "id"} dir={sortOrder} style={{ width: sessionTrackingEnabled ? "6%" : "7%", minWidth: 55 }}>
                  ID
                </Th>
                <Th sortable onClick={() => handleSort("name")} active={sortBy === "name"} dir={sortOrder} style={{ width: sessionTrackingEnabled ? "20%" : "22%", minWidth: 150 }}>
                  Member Name
                </Th>
                <Th style={{ width: sessionTrackingEnabled ? "13%" : "14%", minWidth: 110 }}>Phone</Th>
                <Th style={{ width: sessionTrackingEnabled ? "8%" : "9%", minWidth: 80 }}>Status</Th>
                <Th style={{ width: sessionTrackingEnabled ? "19%" : "21%", minWidth: 130 }}>Services</Th>
                <Th sortable onClick={() => handleSort("due")} active={sortBy === "due"} dir={sortOrder} style={{ width: sessionTrackingEnabled ? "9%" : "10%", minWidth: 80 }}>
                  Days Left
                </Th>
                <Th style={{ width: sessionTrackingEnabled ? "11%" : "11%", minWidth: 100 }}>Start Date</Th>
                <Th sortable onClick={() => handleSort("checked_in_at")} active={sortBy === "checked_in_at"} dir={sortOrder} style={{ width: sessionTrackingEnabled ? "8%" : "6%", minWidth: 80 }}>
                  Check-in
                </Th>
                {sessionTrackingEnabled && (
                  <Th style={{ width: "6%", minWidth: 70 }}>Session</Th>
                )}
              </tr>
            </thead>
            <tbody>
              {loading ? (
                <tr>
                  <td colSpan={sessionTrackingEnabled ? 9 : 8} style={{ padding: "36px 16px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
                    Loading check-in feed...
                  </td>
                </tr>
              ) : items.length === 0 ? (
                <tr>
                  <td colSpan={sessionTrackingEnabled ? 9 : 8} style={{ padding: "36px 16px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
                    No check-in entries found for the selected date or filters.
                  </td>
                </tr>
              ) : (
                items.map((it) => {
                  const daysLeftColor =
                    it.days_left <= 1
                      ? "var(--c-f87171)"
                      : it.days_left <= 5
                      ? "var(--c-fbbf24)"
                      : "var(--c-4ade80)";

                  return (
                    <tr
                      key={`${it.id}-${it.checked_in_at}`}
                      style={{
                        borderBottom: "1px solid var(--c-222228)",
                        transition: "background 100ms ease",
                      }}
                    >
                      <td
                        style={{
                          padding: "12px 14px",
                          // The plan's color as a stripe down the row's edge.
                          boxShadow: planColors && it.service_color ? `inset 4px 0 0 ${it.service_color}` : undefined,
                        }}
                      >
                        <span style={{ fontFamily: "monospace", fontSize: 12, fontWeight: 600, color: "var(--c-cbd5e1)" }}>
                          #{it.id}
                        </span>
                      </td>
                      <td style={{ padding: "12px 14px", fontWeight: 600, color: "var(--c-ffffff)", fontSize: 13.5 }}>
                        {it.full_name}
                      </td>
                      <td style={{ padding: "12px 14px", color: "var(--c-cbd5e1)", fontSize: 13, fontFamily: "monospace" }}>
                        {it.phone_number}
                      </td>
                      <td style={{ padding: "12px 14px" }}>
                        <span
                          style={{
                            fontSize: 12,
                            fontWeight: 600,
                            color: it.status === "active" ? "var(--c-4ade80)" : it.status === "pending" ? "var(--c-fbbf24)" : "var(--c-94a3b8)",
                            textTransform: "capitalize",
                          }}
                        >
                          {it.status}
                        </span>
                      </td>
                      <td style={{ padding: "12px 14px", color: "var(--c-ffffff)", fontSize: 13 }}>
                        {planColors && it.service_color && (
                          <span
                            aria-hidden="true"
                            style={{ display: "inline-block", width: 9, height: 9, borderRadius: "50%", background: it.service_color, marginRight: 7 }}
                          />
                        )}
                        {it.service_name?.trim() ? it.service_name : "—"}
                        {addonsEnabled && (addonsByMember.get(it.id)?.length ?? 0) > 0 && (
                          <div style={{ marginTop: 5 }}>
                            <AddonBadges list={addonsByMember.get(it.id) ?? []} calendar={calendar} emptyText={null} max={3} />
                          </div>
                        )}
                      </td>
                      <td style={{ padding: "12px 14px", fontSize: 12, fontWeight: 600, color: daysLeftColor }}>
                        {it.days_left <= 0 ? "Expired" : `${it.days_left}d left`}
                      </td>
                      <td style={{ padding: "12px 14px", color: "var(--c-94a3b8)", fontSize: 13 }}>
                        {formatDate(it.start_date, calendar)}
                      </td>
                      <td style={{ padding: "12px 14px", fontWeight: 600, color: "var(--c-ffffff)", fontSize: 13, fontFamily: "monospace" }}>
                        {formatCheckInTime(it.checked_in_at)}
                      </td>
                      {sessionTrackingEnabled && (
                        <td style={{ padding: "12px 14px" }}>
                          <span
                            style={{
                              fontSize: 12,
                              fontWeight: 600,
                              color: it.session_on_floor ? "var(--c-4ade80)" : "var(--c-94a3b8)",
                            }}
                          >
                            {it.session_on_floor ? "Active" : "Completed"}
                          </span>
                        </td>
                      )}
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
            alignItems: "center",
            justifyContent: "space-between",
            marginTop: 16,
            paddingTop: 14,
            borderTop: "1px solid var(--c-222228)",
            gap: 8,
            flexWrap: "wrap",
          }}
        >
          <div style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>
            Showing {items.length === 0 ? 0 : page * limit + 1}–{page * limit + items.length} of {totalCount} check-in(s)
          </div>
          <div style={{ display: "flex", gap: 8 }}>
            <button
              className="button ghost"
              onClick={() => setPage(Math.max(0, page - 1))}
              disabled={page === 0}
              style={{ fontSize: 12, padding: "5px 12px" }}
            >
              Previous
            </button>
            <button
              className="button ghost"
              onClick={() => setPage(page + 1)}
              disabled={!loading && items.length < limit}
              style={{ fontSize: 12, padding: "5px 12px" }}
            >
              Next
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

function formatCheckInTime(iso: string): string {
  try {
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return "—";
    return d.toLocaleTimeString(undefined, {
      hour: "2-digit",
      minute: "2-digit",
    });
  } catch {
    return "—";
  }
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

function StatCard({
  label,
  value,
  helper,
  loading,
}: {
  label: string;
  value: string | number | undefined | null;
  helper?: string;
  loading?: boolean;
}) {
  return (
    <div
      style={{
        background: "var(--c-141417)",
        border: "1px solid var(--c-27272e)",
        borderRadius: 10,
        padding: "14px 18px",
        display: "flex",
        flexDirection: "column",
        gap: 6,
        minHeight: 76,
        boxSizing: "border-box",
      }}
    >
      <div style={{ fontSize: 12, color: "var(--c-94a3b8)", fontWeight: 500 }}>
        {label}
      </div>
      <div style={{ fontSize: 20, fontWeight: 700, color: "var(--c-ffffff)", fontFamily: "monospace" }}>
        {loading ? "..." : value ?? "—"}
      </div>
      {helper ? (
        <div style={{ fontSize: 11, color: "var(--c-64748b)" }}>
          {helper}
        </div>
      ) : null}
    </div>
  );
}

function SearchIcon() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="11" cy="11" r="8" />
      <line x1="21" y1="21" x2="16.65" y2="16.65" />
    </svg>
  );
}

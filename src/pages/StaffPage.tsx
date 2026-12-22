import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import {
  staffList,
  staffCount,
  staffDelete,
  staffAttendanceListByDate,
  staffAttendanceListByStaffAndRange,
  staffAttendanceDaysInRange,
  type StaffDto,
  type StaffAttendanceRecordDto,
} from "../api/tauri";
import { useCalendar } from "../CalendarContext";
import {
  formatDate,
  formatDateForInput,
  parseInputToISO,
  todayLocalISO,
  gregorianToEthiopianParts,
  ethiopianMonthDays,
} from "../utils/date";
import ConfirmModal from "../components/ConfirmModal";
import StaffModal from "../components/StaffModal";
import PaidPayoutsModal from "../components/PaidPayoutsModal";
import { useAuth } from "../AuthContext";
import { ModalShell } from "../components/ui/PageKit";
import { useActiveAccessDevice, useDeviceBiometrics } from "../utils/accessDevice";
import BiometricIcons from "../components/BiometricIcons";
import { staffBiometricCounts, type StaffBiometricCounts } from "../api/tauri";

type TabId = "list" | "daily";

function pad(n: number) {
  return String(n).padStart(2, "0");
}

function formatTime(iso: string): string {
  try {
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return iso;
    return d.toLocaleTimeString(undefined, {
      hour: "2-digit",
      minute: "2-digit",
    });
  } catch {
    return iso;
  }
}

/** One person's scans on one day, oldest first. */
interface ScanGroup {
  key: string;
  staffId: number;
  name: string;
  scans: StaffAttendanceRecordDto[];
}

/** One group per person per local day, in the order each is first met. */
function groupScans(records: StaffAttendanceRecordDto[]): ScanGroup[] {
  const groups = new Map<string, ScanGroup>();
  for (const r of records) {
    const d = new Date(r.scanned_at);
    const key = `${r.staff_id}-${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
    const g = groups.get(key);
    if (g) g.scans.push(r);
    else groups.set(key, { key, staffId: r.staff_id, name: r.full_name, scans: [r] });
  }
  const at = (r: StaffAttendanceRecordDto) => new Date(r.scanned_at).getTime();
  for (const g of groups.values()) g.scans.sort((a, b) => at(a) - at(b));
  return [...groups.values()];
}

/**
 * A day's first scan as In and its last as Out, with the scans between them behind a
 * button. A single scan is an In with no Out.
 */
function ScanGroupRow({ group, lead, leadCols, padding }: { group: ScanGroup; lead: ReactNode; leadCols: number; padding: string }) {
  const [open, setOpen] = useState(false);
  const { scans } = group;
  const between = scans.slice(1, -1);
  const time: React.CSSProperties = { padding, color: "var(--c-cbd5e1)", fontFamily: "monospace", fontSize: 13, whiteSpace: "nowrap" };
  return (
    <>
      <tr style={{ borderBottom: open ? "none" : "1px solid var(--c-222228)" }}>
        {lead}
        <td style={time}>{formatTime(scans[0].scanned_at)}</td>
        <td style={time}>
          {scans.length > 1 ? formatTime(scans[scans.length - 1].scanned_at) : <span style={{ color: "var(--c-64748b)" }}>—</span>}
        </td>
        <td style={{ padding, textAlign: "right" }}>
          {between.length > 0 && (
            <button
              type="button"
              className="button ghost"
              aria-expanded={open}
              onClick={() => setOpen((o) => !o)}
              style={{ fontSize: 12, padding: "3px 10px", whiteSpace: "nowrap" }}
            >
              {open ? "Hide" : `+${between.length} more`}
            </button>
          )}
        </td>
      </tr>
      {open && (
        <tr style={{ borderBottom: "1px solid var(--c-222228)" }}>
          <td colSpan={leadCols + 3} style={{ padding: "0 14px 12px" }}>
            <div style={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 6, fontSize: 12, color: "var(--c-94a3b8)" }}>
              Scans in between:
              {between.map((r) => (
                <span
                  key={r.id}
                  style={{
                    fontFamily: "monospace",
                    color: "var(--c-cbd5e1)",
                    background: "var(--c-0c0c0e)",
                    border: "1px solid var(--c-27272e)",
                    borderRadius: 6,
                    padding: "2px 8px",
                  }}
                >
                  {formatTime(r.scanned_at)}
                </span>
              ))}
            </div>
          </td>
        </tr>
      )}
    </>
  );
}

export default function StaffPage() {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);
  // Pay decides what people earn: managers (admin accounts) only.
  const { isManager } = useAuth();
  const [payStaff, setPayStaff] = useState<StaffDto | null>(null);
  const [showPayroll, setShowPayroll] = useState(false);

  const [activeTab, setActiveTab] = useState<TabId>("list");
  const [search, setSearch] = useState("");
  const [staffItems, setStaffItems] = useState<StaffDto[]>([]);
  const [staffTotal, setStaffTotal] = useState(0);
  const [loading, setLoading] = useState(false);
  const [page, setPage] = useState(0);
  const [limit] = useState(20);

  const [selectedStaff, setSelectedStaff] = useState<StaffDto | null>(null);
  const [showHistoryModal, setShowHistoryModal] = useState(false);
  const [historyStaffId, setHistoryStaffId] = useState<number | null>(null);
  const [historyStaffName, setHistoryStaffName] = useState("");
  const [confirmDelete, setConfirmDelete] = useState<{ id: number; name: string } | null>(null);
  const [showStaffModal, setShowStaffModal] = useState<"add" | "edit" | null>(null);

  const [dateInput, setDateInput] = useState<string>(
    mode === "gc" ? todayLocalISO() : formatDateForInput(new Date(), calendar)
  );
  const [dailyRecords, setDailyRecords] = useState<StaffAttendanceRecordDto[]>([]);
  const dailyGroups = useMemo(() => groupScans(dailyRecords), [dailyRecords]);
  const [dailyLoading, setDailyLoading] = useState(false);
  const [todayAttendanceCount, setTodayAttendanceCount] = useState<number>(0);

  useEffect(() => {
    setDateInput(
      mode === "gc" ? todayLocalISO() : formatDateForInput(new Date(), calendar)
    );
  }, [mode, calendar]);

  const fetchStaffList = async () => {
    setLoading(true);
    try {
      const [list, total] = await Promise.all([
        staffList({ search: search.trim() || undefined, limit, offset: page * limit }),
        staffCount(search.trim() || undefined),
      ]);
      setStaffItems(list);
      setStaffTotal(total);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (activeTab === "list") fetchStaffList();
  }, [activeTab, search, page, limit]);

  const fetchDailyLog = async () => {
    const iso = parseInputToISO(dateInput, calendar) || todayLocalISO();
    setDailyLoading(true);
    try {
      const list = await staffAttendanceListByDate(iso);
      setDailyRecords(list);
    } finally {
      setDailyLoading(false);
    }
  };

  useEffect(() => {
    if (activeTab === "daily") fetchDailyLog();
  }, [activeTab, dateInput, calendar]);

  // Load today's staff attendance count for KPI card
  useEffect(() => {
    (async () => {
      try {
        const todayIso = todayLocalISO();
        const list = await staffAttendanceListByDate(todayIso);
        setTodayAttendanceCount(list.length);
      } catch {}
    })();
  }, [staffItems]);

  const handleDelete = async (id: number) => {
    try {
      await staffDelete(id);
      setConfirmDelete(null);
      if (selectedStaff?.id === id) setSelectedStaff(null);
      fetchStaffList();
    } catch (e) {
      console.error(e);
    }
  };

  // With a door terminal the credentials live on the device, so `has_fingerprint`
  // — which only ever described the USB reader — reports everyone as un-enrolled.
  const biometrics = useDeviceBiometrics("staff");
  const { terminalSelected } = useActiveAccessDevice();
  const biometricsOf = useCallback(
    (s: StaffDto): { face: boolean; fingers: number } => {
      if (!terminalSelected) return { face: false, fingers: s.has_fingerprint ? 1 : 0 };
      const b = biometrics.get(s.id);
      return { face: b?.face ?? false, fingers: b?.fingers ?? 0 };
    },
    [terminalSelected, biometrics]
  );

  // Counted across the whole team by the backend, not from the rows on this page.
  // Re-read when the list reloads or any registration changes (the biometrics map
  // is replaced exactly then), never on a timer.
  const [teamCounts, setTeamCounts] = useState<StaffBiometricCounts | null>(null);
  useEffect(() => {
    let cancelled = false;
    staffBiometricCounts()
      .then((c) => !cancelled && setTeamCounts(c))
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [staffItems, biometrics]);
  const enrolledCount = teamCounts
    ? terminalSelected
      ? teamCounts.terminal_enrolled
      : teamCounts.usb_enrolled
    : 0;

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
      {/* Header & Add Button */}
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
            Staff & Team Management
          </h2>
          <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)" }}>
            Manage staff profiles, assign roles, enroll biometric fingerprints, and track attendance.
          </p>
        </div>

        <div style={{ display: "flex", gap: 8 }}>
          {isManager && (
            <button
              className="button ghost"
              onClick={() => setShowPayroll(true)}
              style={{ fontSize: 13, padding: "8px 16px", fontWeight: 600 }}
            >
              Paid payouts
            </button>
          )}
          <button
            className="button"
            onClick={() => setShowStaffModal("add")}
            style={{ fontSize: 13, padding: "8px 16px", fontWeight: 600 }}
          >
            + Add Staff
          </button>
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
          onClick={() => setActiveTab("list")}
          style={{
            background: activeTab === "list" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
            border: activeTab === "list" ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
            color: activeTab === "list" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
            borderRadius: 6,
            padding: "6px 14px",
            fontSize: 13,
            fontWeight: activeTab === "list" ? 600 : 500,
            cursor: "pointer",
            transition: "all 120ms ease",
          }}
        >
          Staff Directory ({staffTotal})
        </button>

        <button
          onClick={() => setActiveTab("daily")}
          style={{
            background: activeTab === "daily" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
            border: activeTab === "daily" ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
            color: activeTab === "daily" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
            borderRadius: 6,
            padding: "6px 14px",
            fontSize: 13,
            fontWeight: activeTab === "daily" ? 600 : 500,
            cursor: "pointer",
            transition: "all 120ms ease",
          }}
        >
          Daily Attendance Logs
        </button>
      </div>

      {/* Summary Cards */}
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(3, 1fr)",
          gap: 16,
          width: "100%",
          boxSizing: "border-box",
        }}
      >
        <StatCard label="Total Team Members" value={teamCounts?.total ?? staffTotal} />
        <StatCard
          label="Biometrics Enrolled"
          value={`${enrolledCount} / ${teamCounts?.total ?? staffTotal}`}
          accent="var(--c-4ade80)"
        />
        <StatCard label="Today's Check-ins" value={todayAttendanceCount} accent="var(--c-ffffff)" />
      </div>

      {/* TAB 1: STAFF DIRECTORY */}
      {activeTab === "list" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 16, width: "100%" }}>
          {/* Toolbar Search Bar */}
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              gap: 12,
              flexWrap: "wrap",
            }}
          >
            <div style={{ position: "relative", width: 320, maxWidth: "100%" }}>
              <input
                className="input"
                placeholder="Search staff name, phone, or ID..."
                value={search}
                onChange={(e) => {
                  setSearch(e.target.value);
                  setPage(0);
                }}
                style={{ paddingLeft: 34, background: "var(--c-141417)", borderColor: "var(--c-27272e)", fontSize: 13 }}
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

            <span style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>
              Showing {staffItems.length} of {staffTotal} team member(s)
            </span>
          </div>

          <div style={{ display: "flex", gap: 20, width: "100%", minHeight: 0 }}>
            {/* Main Staff List Card */}
            <div
              style={{
                flex: 1,
                background: "var(--c-141417)",
                borderRadius: 10,
                padding: "20px 24px",
                border: "1px solid var(--c-27272e)",
                boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
                display: "flex",
                flexDirection: "column",
                minWidth: 0,
                boxSizing: "border-box",
              }}
            >
              {/* Staff Table */}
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
                    <th style={{ padding: "12px 14px", width: "8%", minWidth: 60 }}>ID</th>
                    <th style={{ padding: "12px 14px", width: "30%", minWidth: 160 }}>Full Name</th>
                    <th style={{ padding: "12px 14px", width: "22%", minWidth: 120 }}>Role</th>
                    <th style={{ padding: "12px 14px", width: "22%", minWidth: 130 }}>Phone Number</th>
                    <th style={{ padding: "12px 14px", width: "18%", minWidth: 110 }}>
                      Biometrics
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {loading ? (
                    <tr>
                      <td colSpan={5} style={{ padding: "36px 16px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
                        Loading staff records...
                      </td>
                    </tr>
                  ) : staffItems.length === 0 ? (
                    <tr>
                      <td colSpan={5} style={{ padding: "36px 16px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
                        No staff members found matching the search.
                      </td>
                    </tr>
                  ) : (
                    staffItems.map((s) => {
                      const isSelected = selectedStaff?.id === s.id;
                      return (
                        <tr
                          key={s.id}
                          onClick={() => setSelectedStaff(s)}
                          style={{
                            borderBottom: "1px solid var(--c-222228)",
                            cursor: "pointer",
                            background: isSelected ? "rgba(var(--rgb-ov), 0.05)" : "transparent",
                            transition: "background 100ms ease",
                          }}
                        >
                          <td style={{ padding: "12px 14px" }}>
                            <span style={{ fontFamily: "monospace", fontSize: 12, fontWeight: 600, color: "var(--c-cbd5e1)" }}>
                              #{s.id}
                            </span>
                          </td>
                          <td style={{ padding: "12px 14px", fontWeight: 600, color: "var(--c-ffffff)", fontSize: 13.5 }}>
                            {s.full_name}
                          </td>
                          <td style={{ padding: "12px 14px", color: "var(--c-cbd5e1)", fontSize: 13 }}>
                            {s.role || "—"}
                          </td>
                          <td style={{ padding: "12px 14px", color: "var(--c-94a3b8)", fontSize: 13, fontFamily: "monospace" }}>
                            {s.phone_number || "—"}
                          </td>
                          <td style={{ padding: "12px 14px" }}>
                            <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                              <BiometricIcons {...biometricsOf(s)} />
                            </span>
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
                Showing {staffItems.length === 0 ? 0 : page * limit + 1}–{page * limit + staffItems.length} of {staffTotal}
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
                  disabled={!loading && staffItems.length < limit}
                  style={{ fontSize: 12, padding: "5px 12px" }}
                >
                  Next
                </button>
              </div>
            </div>
          </div>


        </div>
      </div>
      )}

      {/* TAB 2: DAILY ATTENDANCE LOGS */}
      {activeTab === "daily" && (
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
          {/* Controls */}
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12, marginBottom: 16, flexWrap: "wrap" }}>
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <label style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>Select Date:</label>
              <input
                type={mode === "gc" ? "date" : "text"}
                className="input"
                value={dateInput}
                onChange={(e) => setDateInput(e.target.value)}
                placeholder={mode === "gc" ? "" : "yyyy-MM-dd"}
                style={{ width: 160, background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", fontSize: 13 }}
              />
              <button
                className="button ghost"
                onClick={() => setDateInput(mode === "gc" ? todayLocalISO() : formatDateForInput(new Date(), calendar))}
                style={{ fontSize: 12, padding: "5px 10px" }}
              >
                Today
              </button>
            </div>

            <span style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>
              {dailyGroups.length} staff present · {dailyRecords.length} {dailyRecords.length === 1 ? "scan" : "scans"} on {dateInput || "selected day"}
            </span>
          </div>

          {/* Logs Table */}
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
                  <th style={{ padding: "12px 14px", width: "10%", minWidth: 60 }}>#</th>
                  <th style={{ padding: "12px 14px", width: "42%", minWidth: 180 }}>Staff Member Name</th>
                  <th style={{ padding: "12px 14px", width: "16%", minWidth: 90 }}>In</th>
                  <th style={{ padding: "12px 14px", width: "16%", minWidth: 90 }}>Out</th>
                  <th style={{ padding: "12px 14px", width: "16%", minWidth: 100 }} />
                </tr>
              </thead>
              <tbody>
                {dailyLoading ? (
                  <tr>
                    <td colSpan={5} style={{ padding: "36px 16px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
                      Loading daily logs...
                    </td>
                  </tr>
                ) : dailyRecords.length === 0 ? (
                  <tr>
                    <td colSpan={5} style={{ padding: "36px 16px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
                      No staff attendance records logged for this date.
                    </td>
                  </tr>
                ) : (
                  dailyGroups.map((g, i) => (
                    <ScanGroupRow
                      key={g.key}
                      group={g}
                      leadCols={2}
                      padding="12px 14px"
                      lead={
                        <>
                          <td style={{ padding: "12px 14px", color: "var(--c-94a3b8)", fontFamily: "monospace", fontSize: 12 }}>{i + 1}</td>
                          <td style={{ padding: "12px 14px", fontWeight: 600, color: "var(--c-ffffff)", fontSize: 13.5 }}>{g.name}</td>
                        </>
                      }
                    />
                  ))
                )}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {/* Selected staff profile, centered like the other dialogs. */}
      {selectedStaff && (
        <ModalShell title="Staff Profile" onClose={() => setSelectedStaff(null)} width={420}>
            <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
              <div style={{ display: "flex", alignItems: "center", gap: 14 }}>
                <div
                  style={{
                    width: 44,
                    height: 44,
                    borderRadius: "50%",
                    background: "rgba(var(--rgb-ov), 0.1)",
                    border: "1px solid var(--c-27272e)",
                    display: "grid",
                    placeItems: "center",
                    color: "var(--c-ffffff)",
                    fontWeight: 700,
                    fontSize: 16,
                  }}
                >
                  {selectedStaff.full_name?.charAt(0)?.toUpperCase()}
                </div>
                <div style={{ minWidth: 0 }}>
                  <h4 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                    {selectedStaff.full_name}
                  </h4>
                  <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
                    {selectedStaff.role || "Team Member"}
                  </span>
                </div>
              </div>

              <div
                style={{
                  background: "var(--c-0c0c0e)",
                  borderRadius: 8,
                  padding: 12,
                  border: "1px solid var(--c-222228)",
                  display: "grid",
                  gap: 8,
                  fontSize: 12.5,
                }}
              >
                <div style={{ display: "flex", justifyContent: "space-between" }}>
                  <span style={{ color: "var(--c-94a3b8)" }}>Staff ID:</span>
                  <span style={{ color: "var(--c-ffffff)", fontFamily: "monospace" }}>#{selectedStaff.id}</span>
                </div>
                <div style={{ display: "flex", justifyContent: "space-between" }}>
                  <span style={{ color: "var(--c-94a3b8)" }}>Phone:</span>
                  <span style={{ color: "var(--c-ffffff)", fontFamily: "monospace" }}>{selectedStaff.phone_number || "—"}</span>
                </div>
                <div style={{ display: "flex", justifyContent: "space-between" }}>
                  <span style={{ color: "var(--c-94a3b8)" }}>
                    {terminalSelected ? "Access:" : "Fingerprint:"}
                  </span>
                  {(() => {
                    const b = biometricsOf(selectedStaff);
                    const parts = [
                      b.face ? "Face" : null,
                      b.fingers > 0 ? (b.fingers === 1 ? "Fingerprint" : `${b.fingers} fingerprints`) : null,
                    ].filter(Boolean);
                    return (
                      <span style={{ fontWeight: 600, color: parts.length ? "var(--c-4ade80)" : "var(--c-94a3b8)" }}>
                        {parts.length ? parts.join(" · ") : "None registered"}
                      </span>
                    );
                  })()}
                </div>
              </div>

              <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                <button
                  className="button"
                  onClick={() => {
                    setHistoryStaffId(selectedStaff.id);
                    setHistoryStaffName(selectedStaff.full_name);
                    setShowHistoryModal(true);
                  }}
                  style={{ width: "100%", fontSize: 13, padding: "9px 12px" }}
                >
                  View Attendance History
                </button>

                <button
                  className="button ghost"
                  onClick={() => setShowStaffModal("edit")}
                  style={{ width: "100%", fontSize: 13, padding: "8px 12px" }}
                >
                  Edit Profile
                </button>

                {isManager && (
                  <button
                    className="button ghost"
                    onClick={() => setPayStaff(selectedStaff)}
                    style={{ width: "100%", fontSize: 13, padding: "8px 12px" }}
                  >
                    Pay history
                  </button>
                )}

                <button
                  className="button ghost"
                  style={{ width: "100%", fontSize: 13, padding: "8px 12px", color: "var(--c-f87171)" }}
                  onClick={() => setConfirmDelete({ id: selectedStaff.id, name: selectedStaff.full_name })}
                >
                  Delete Staff
                </button>
              </div>
            </div>
        </ModalShell>
      )}

      {payStaff && <PaidPayoutsModal staff={payStaff} onClose={() => setPayStaff(null)} />}
      {showPayroll && <PaidPayoutsModal onClose={() => setShowPayroll(false)} />}

      {/* Attendance History Modal */}
      {showHistoryModal && historyStaffId !== null && (
        <AttendanceHistoryModal
          staffId={historyStaffId}
          staffName={historyStaffName}
          calendar={calendar}
          onClose={() => {
            setShowHistoryModal(false);
            setHistoryStaffId(null);
            setHistoryStaffName("");
          }}
        />
      )}

      {/* Delete Confirmation Modal */}
      {confirmDelete && (
        <ConfirmModal
          open={true}
          title="Delete Staff Member"
          message={`Are you sure you want to delete "${confirmDelete.name}"? This action will remove their profile and biometric template.`}
          onConfirm={() => handleDelete(confirmDelete.id)}
          onClose={() => setConfirmDelete(null)}
          confirmLabel="Delete Staff"
          danger
        />
      )}

      {/* Staff Add / Edit Modal */}
      {showStaffModal && (
        <StaffModal
          open={true}
          onClose={() => setShowStaffModal(null)}
          initial={showStaffModal === "edit" ? selectedStaff ?? undefined : undefined}
          onSaved={(s) => {
            fetchStaffList();
            if (selectedStaff && s.id === selectedStaff.id) setSelectedStaff(s);
          }}
        />
      )}
    </div>
  );
}

/** Days per page in the attendance history. */
const HISTORY_PAGE_SIZE = 10;

function AttendanceHistoryModal({
  staffId,
  staffName,
  calendar,
  onClose,
}: {
  staffId: number;
  staffName: string;
  calendar: { calendar: "gc" | "et" };
  onClose: () => void;
}) {
  const [rangePreset, setRangePreset] = useState<"today" | "yesterday" | "week" | "month" | "custom">("month");
  const [page, setPage] = useState(0);
  const fmtForCalendar = useCallback(
    (x: Date) =>
      calendar.calendar === "gc"
        ? `${x.getFullYear()}-${pad(x.getMonth() + 1)}-${pad(x.getDate())}`
        : formatDateForInput(x, calendar),
    [calendar]
  );

  const getMonthRange = () => {
    const d = new Date();
    if (calendar.calendar === "et") {
      const et = gregorianToEthiopianParts(d);
      const lastDay = ethiopianMonthDays(et.year, et.month);
      return {
        from: `${et.year}-${pad(et.month)}-01`,
        to: `${et.year}-${pad(et.month)}-${pad(lastDay)}`,
      };
    }
    const monthStart = new Date(d.getFullYear(), d.getMonth(), 1);
    const monthEnd = new Date(d.getFullYear(), d.getMonth() + 1, 0);
    return { from: fmtForCalendar(monthStart), to: fmtForCalendar(monthEnd) };
  };

  const [fromDate, setFromDate] = useState(() => getMonthRange().from);
  const [toDate, setToDate] = useState(() => getMonthRange().to);
  const [records, setRecords] = useState<StaffAttendanceRecordDto[]>([]);
  // Newest day first; the records already arrive newest first.
  const days = useMemo(() => groupScans(records), [records]);
  const [daysInfo, setDaysInfo] = useState<{ days_with_attendance: number; total_days_in_range: number } | null>(null);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    const d = new Date();
    if (rangePreset === "today" || rangePreset === "yesterday") {
      const day = new Date(d);
      if (rangePreset === "yesterday") day.setDate(d.getDate() - 1);
      setFromDate(fmtForCalendar(day));
      setToDate(fmtForCalendar(day));
    } else if (rangePreset === "week") {
      const weekStart = new Date(d);
      weekStart.setDate(d.getDate() - d.getDay());
      const weekEnd = new Date(weekStart);
      weekEnd.setDate(weekStart.getDate() + 6);
      setFromDate(fmtForCalendar(weekStart));
      setToDate(fmtForCalendar(weekEnd));
    } else if (rangePreset === "month") {
      if (calendar.calendar === "et") {
        const et = gregorianToEthiopianParts(d);
        const lastDay = ethiopianMonthDays(et.year, et.month);
        setFromDate(`${et.year}-${pad(et.month)}-01`);
        setToDate(`${et.year}-${pad(et.month)}-${pad(lastDay)}`);
      } else {
        const monthStart = new Date(d.getFullYear(), d.getMonth(), 1);
        const monthEnd = new Date(d.getFullYear(), d.getMonth() + 1, 0);
        setFromDate(fmtForCalendar(monthStart));
        setToDate(fmtForCalendar(monthEnd));
      }
    }
  }, [rangePreset, fmtForCalendar, calendar.calendar]);

  useEffect(() => {
    if (!fromDate || !toDate) return;
    const fromIso = parseInputToISO(fromDate, calendar) || todayLocalISO();
    const toIso = parseInputToISO(toDate, calendar) || todayLocalISO();
    if (!fromIso || !toIso) return;
    let cancelled = false;
    setLoading(true);
    Promise.all([
      staffAttendanceListByStaffAndRange(staffId, fromIso, toIso),
      staffAttendanceDaysInRange(staffId, fromIso, toIso),
    ])
      .then(([list, days]) => {
        if (!cancelled) {
          // Newest first. The query returns oldest first, which the daily log relies
          // on to tell a check-in from a check-out, so it is reordered here only.
          setRecords(
            [...list].sort((a, b) => new Date(b.scanned_at).getTime() - new Date(a.scanned_at).getTime())
          );
          setDaysInfo(days);
          setPage(0);
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [staffId, fromDate, toDate, calendar]);

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal"
        onClick={(e) => e.stopPropagation()}
        style={{ width: 560, padding: 24 }}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 16 }}>
          <div>
            <h3 style={{ margin: 0, fontSize: 17, fontWeight: 700, color: "var(--c-ffffff)" }}>
              Attendance History: {staffName}
            </h3>
            <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
              First scan in and last scan out for each day
            </span>
          </div>
          <button className="button ghost" onClick={onClose} style={{ padding: "4px 8px", fontSize: 13 }}>
            ✕
          </button>
        </div>

        {/* Range Controls */}
        <div style={{ display: "flex", gap: 8, marginBottom: 16, flexWrap: "wrap", alignItems: "center" }}>
          <div style={{ display: "flex", gap: 4, background: "var(--c-0c0c0e)", padding: 3, borderRadius: 6, border: "1px solid var(--c-27272e)", flexWrap: "wrap" }}>
            {(
              [
                ["today", "Today"],
                ["yesterday", "Yesterday"],
                ["week", "This Week"],
                ["month", "This Month"],
                ["custom", "Custom"],
              ] as const
            ).map(([key, label]) => (
              <button
                key={key}
                className={`button ${rangePreset === key ? "" : "ghost"}`}
                style={{ fontSize: 12, padding: "4px 10px", borderRadius: 4 }}
                onClick={() => setRangePreset(key)}
              >
                {label}
              </button>
            ))}
          </div>

          {rangePreset === "custom" && (
            <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
              {/* A date picker in the Gregorian calendar; typed yyyy-MM-dd in the Ethiopian one,
                  which the browser's picker cannot show. */}
              <input
                className="input"
                type={calendar.calendar === "gc" ? "date" : "text"}
                value={fromDate}
                max={calendar.calendar === "gc" ? toDate || undefined : undefined}
                onChange={(e) => setFromDate(e.target.value)}
                placeholder="yyyy-MM-dd"
                style={{ width: 140, fontSize: 12, background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
              />
              <span style={{ color: "var(--c-94a3b8)", fontSize: 12 }}>to</span>
              <input
                className="input"
                type={calendar.calendar === "gc" ? "date" : "text"}
                value={toDate}
                min={calendar.calendar === "gc" ? fromDate || undefined : undefined}
                onChange={(e) => setToDate(e.target.value)}
                placeholder="yyyy-MM-dd"
                style={{ width: 140, fontSize: 12, background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
              />
            </div>
          )}
        </div>

        {/* Days Summary */}
        {daysInfo && (
          <div
            style={{
              background: "var(--c-0c0c0e)",
              borderRadius: 8,
              padding: "10px 14px",
              border: "1px solid var(--c-27272e)",
              marginBottom: 16,
              display: "flex",
              justifyContent: "space-between",
              fontSize: 13,
            }}
          >
            <span style={{ color: "var(--c-94a3b8)" }}>Days Active in Range:</span>
            <span style={{ fontWeight: 700, color: "var(--c-ffffff)", fontFamily: "monospace" }}>
              {daysInfo.days_with_attendance} of {daysInfo.total_days_in_range} days
            </span>
          </div>
        )}

        {/* Records Table */}
        <div style={{ maxHeight: 280, overflowY: "auto", border: "1px solid var(--c-27272e)", borderRadius: 8 }}>
          <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left" }}>
            <thead>
              <tr
                style={{
                  background: "var(--c-0e0e11)",
                  borderBottom: "1px solid var(--c-27272e)",
                  color: "var(--c-94a3b8)",
                  fontSize: 11,
                  textTransform: "uppercase",
                }}
              >
                <th style={{ padding: "10px 12px" }}>Date</th>
                <th style={{ padding: "10px 12px" }}>In</th>
                <th style={{ padding: "10px 12px" }}>Out</th>
                <th style={{ padding: "10px 12px" }} />
              </tr>
            </thead>
            <tbody>
              {loading ? (
                <tr>
                  <td colSpan={4} style={{ padding: 24, textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
                    Loading history...
                  </td>
                </tr>
              ) : records.length === 0 ? (
                <tr>
                  <td colSpan={4} style={{ padding: 24, textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
                    No check-ins recorded in this date range.
                  </td>
                </tr>
              ) : (
                days.slice(page * HISTORY_PAGE_SIZE, (page + 1) * HISTORY_PAGE_SIZE).map((g) => (
                  <ScanGroupRow
                    key={g.key}
                    group={g}
                    leadCols={1}
                    padding="10px 12px"
                    lead={
                      <td style={{ padding: "10px 12px", color: "var(--c-ffffff)", fontSize: 13 }}>
                        {formatDate(g.scans[0].scanned_at, calendar)}
                      </td>
                    }
                  />
                ))
              )}
            </tbody>
          </table>
        </div>

        {days.length > HISTORY_PAGE_SIZE && (
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", marginTop: 10, gap: 10 }}>
            <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
              {page * HISTORY_PAGE_SIZE + 1}–{Math.min(days.length, (page + 1) * HISTORY_PAGE_SIZE)} of {days.length} days
            </span>
            <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
              <button
                type="button"
                className="button ghost"
                disabled={page === 0}
                onClick={() => setPage((p) => p - 1)}
                style={{ fontSize: 12, padding: "4px 10px" }}
              >
                ‹ Newer
              </button>
              <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
                {page + 1} / {Math.ceil(days.length / HISTORY_PAGE_SIZE)}
              </span>
              <button
                type="button"
                className="button ghost"
                disabled={(page + 1) * HISTORY_PAGE_SIZE >= days.length}
                onClick={() => setPage((p) => p + 1)}
                style={{ fontSize: 12, padding: "4px 10px" }}
              >
                Older ›
              </button>
            </div>
          </div>
        )}

        <button
          className="button"
          onClick={onClose}
          style={{ width: "100%", marginTop: 18 }}
        >
          Close
        </button>
      </div>
    </div>
  );
}

function StatCard({
  label,
  value,
  accent,
}: {
  label: string;
  value: string | number;
  accent?: string;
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
        }}
      >
        <span style={{ fontSize: 13, fontWeight: 500, color: "var(--c-94a3b8)" }}>{label}</span>
        <div style={{ fontSize: 20, fontWeight: 700, color: accent || "var(--c-ffffff)", fontFamily: "monospace" }}>
          {value}
        </div>
      </div>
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

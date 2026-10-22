import { useState, useEffect, useMemo, useRef } from "react";
import type { ScheduleDto, ScheduleItemDto } from "../api/tauri";
import { scheduleList, scheduleItemList, scheduleSetMain, scheduleDelete } from "../api/tauri";
import ScheduleModal from "../components/ScheduleModal";
import ScheduleItemModal from "../components/ScheduleItemModal";
import ConfirmModal from "../components/ConfirmModal";
import {
  Badge,
  CARD,
  CardGrid,
  Chip,
  Clip,
  EmptyState,
  ErrorBanner,
  Page,
  PageHeader,
  SearchInput,
  SegTabs,
  SummaryCard,
  TD,
  TH,
  Toolbar,
  UI,
} from "../components/ui/PageKit";

const DAYS_OF_WEEK = [
  { value: 1, name: "Monday", short: "Mon" },
  { value: 2, name: "Tuesday", short: "Tue" },
  { value: 3, name: "Wednesday", short: "Wed" },
  { value: 4, name: "Thursday", short: "Thu" },
  { value: 5, name: "Friday", short: "Fri" },
  { value: 6, name: "Saturday", short: "Sat" },
  { value: 7, name: "Sunday", short: "Sun" },
];

/** Morning and afternoon keep one colour each wherever they appear. */
const PERIOD = {
  morning: { label: "Morning", short: "AM", color: "var(--c-38bdf8)" },
  afternoon: { label: "Afternoon & evening", short: "PM", color: "var(--c-fbbf24)" },
} as const;

const DEFAULT_CLASS_COLOR = "var(--c-3b82f6)";

/** Monday = 1 … Sunday = 7, like the schedule. */
function todayDow(): number {
  const d = new Date().getDay();
  return d === 0 ? 7 : d;
}

function trainerOf(item: ScheduleItemDto): { name: string; kind: "staff" | "guest" | "none" } {
  if (item.staff_name) return { name: item.staff_name, kind: "staff" };
  if (item.custom_trainer_name) return { name: item.custom_trainer_name, kind: "guest" };
  return { name: "Unassigned", kind: "none" };
}

/** Actions on the whole timetable, tucked into one menu so the header stays calm. */
function ScheduleMenu({
  schedule,
  canDelete,
  onSetMain,
  onRename,
  onDuplicate,
  onPrint,
  onDelete,
}: {
  schedule: ScheduleDto;
  canDelete: boolean;
  onSetMain: () => void;
  onRename: () => void;
  onDuplicate: () => void;
  onPrint: () => void;
  onDelete: () => void;
}) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const onDoc = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", onDoc);
    return () => document.removeEventListener("mousedown", onDoc);
  }, [open]);

  const Item = ({ label, onClick, danger, hint }: { label: string; onClick: () => void; danger?: boolean; hint?: string }) => (
    <button
      type="button"
      onClick={() => {
        setOpen(false);
        onClick();
      }}
      style={{
        display: "grid",
        textAlign: "left",
        width: "100%",
        background: "transparent",
        border: "none",
        padding: "8px 12px",
        borderRadius: 6,
        cursor: "pointer",
        color: danger ? UI.red : UI.text2,
        fontSize: 13,
        font: "inherit",
      }}
      onMouseEnter={(e) => (e.currentTarget.style.background = "rgba(var(--rgb-ov), 0.06)")}
      onMouseLeave={(e) => (e.currentTarget.style.background = "transparent")}
    >
      <span style={{ fontSize: 13 }}>{label}</span>
      {hint && <span style={{ fontSize: 11, color: UI.faint }}>{hint}</span>}
    </button>
  );

  return (
    <div ref={ref} style={{ position: "relative" }}>
      <button type="button" className="button ghost" onClick={() => setOpen((v) => !v)} style={{ fontSize: 13, padding: "8px 14px" }}>
        Timetable ▾
      </button>
      {open && (
        <div
          style={{
            position: "absolute",
            right: 0,
            top: "calc(100% + 6px)",
            width: 230,
            background: "var(--c-18181c)",
            border: `1px solid ${UI.border}`,
            borderRadius: 10,
            padding: 6,
            boxShadow: "0 12px 32px rgba(var(--rgb-shade), calc(0.5 * var(--shade-k)))",
            zIndex: 30,
          }}
        >
          {!schedule.is_main && <Item label="Make this the main timetable" hint="Shown by default" onClick={onSetMain} />}
          <Item label="Rename" onClick={onRename} />
          <Item label="Duplicate" hint="Copy into a new timetable" onClick={onDuplicate} />
          <Item label="Print" onClick={onPrint} />
          {canDelete && (
            <>
              <div style={{ height: 1, background: UI.border, margin: "4px 6px" }} />
              <Item label="Delete timetable" danger onClick={onDelete} />
            </>
          )}
        </div>
      )}
    </div>
  );
}

/** One class in the week view. */
function ClassCard({ item, onClick }: { item: ScheduleItemDto; onClick: () => void }) {
  const t = trainerOf(item);
  const color = item.color || DEFAULT_CLASS_COLOR;
  return (
    <button
      type="button"
      onClick={onClick}
      title={[item.title, `${item.start_time}–${item.end_time}`, t.name, item.room, item.notes].filter(Boolean).join("\n")}
      style={{
        display: "grid",
        gap: 3,
        textAlign: "left",
        width: "100%",
        background: UI.surface,
        border: `1px solid ${UI.border}`,
        borderRadius: 8,
        padding: "8px 10px",
        cursor: "pointer",
        font: "inherit",
        minWidth: 0,
        transition: "border-color 120ms ease, transform 120ms ease",
      }}
      onMouseEnter={(e) => (e.currentTarget.style.borderColor = "var(--c-3f3f4c)")}
      onMouseLeave={(e) => (e.currentTarget.style.borderColor = UI.border)}
    >
      <span style={{ fontSize: 11, fontWeight: 700, fontFamily: "monospace", color: UI.text3, whiteSpace: "nowrap" }}>
        {item.start_time}–{item.end_time}
      </span>
      <span style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0 }}>
        <span style={{ width: 8, height: 8, borderRadius: "50%", background: color, flexShrink: 0 }} />
        <Clip style={{ fontWeight: 700, fontSize: 13, color: UI.text }}>{item.title}</Clip>
      </span>
      <Clip style={{ fontSize: 11.5, color: t.kind === "none" ? UI.faint : UI.text3, fontStyle: t.kind === "none" ? "italic" : "normal" }}>
        {t.name}
        {t.kind === "guest" ? " · guest" : ""}
      </Clip>
      {(item.room || item.capacity) && (
        <Clip style={{ fontSize: 11, color: UI.faint }}>
          {[item.room, item.capacity ? `${item.capacity} spots` : null].filter(Boolean).join(" · ")}
        </Clip>
      )}
    </button>
  );
}

/**
 * Weekly class timetables. Several timetables can exist (a summer one, a Ramadan
 * one); one is the main. The week view shows each day as a column split into
 * morning and afternoon; the agenda view lists every class in a table.
 */
export default function SchedulesPage() {
  const [schedules, setSchedules] = useState<ScheduleDto[]>([]);
  const [selectedScheduleId, setSelectedScheduleId] = useState<number | null>(null);
  const [items, setItems] = useState<ScheduleItemDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadingItems, setLoadingItems] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [periodFilter, setPeriodFilter] = useState<"all" | "morning" | "afternoon">("all");
  const [dayFilter, setDayFilter] = useState<number | "all">("all");
  const [searchQuery, setSearchQuery] = useState("");
  const [viewMode, setViewMode] = useState<"week" | "agenda">("week");

  const [scheduleModalOpen, setScheduleModalOpen] = useState(false);
  const [editingSchedule, setEditingSchedule] = useState<ScheduleDto | null>(null);
  const [duplicatingSchedule, setDuplicatingSchedule] = useState<ScheduleDto | null>(null);
  const [confirmDeleteScheduleId, setConfirmDeleteScheduleId] = useState<number | null>(null);

  const [itemModalOpen, setItemModalOpen] = useState(false);
  const [editingItem, setEditingItem] = useState<ScheduleItemDto | null>(null);
  const [quickAddDay, setQuickAddDay] = useState<number>(1);
  const [quickAddPeriod, setQuickAddPeriod] = useState<"morning" | "afternoon">("morning");

  const today = todayDow();

  const loadSchedules = async (targetSelectId?: number) => {
    setLoading(true);
    setError(null);
    try {
      const data = await scheduleList();
      const list = Array.isArray(data) ? data : [];
      setSchedules(list);
      if (list.length > 0) {
        if (targetSelectId && list.some((s) => s.id === targetSelectId)) {
          setSelectedScheduleId(targetSelectId);
        } else if (!selectedScheduleId || !list.some((s) => s.id === selectedScheduleId)) {
          const mainSched = list.find((s) => s.is_main) || list[0];
          setSelectedScheduleId(mainSched.id);
        }
      } else {
        setSelectedScheduleId(null);
      }
    } catch (err: any) {
      setError(err?.message || "Failed to load schedules");
    } finally {
      setLoading(false);
    }
  };

  const loadItems = async () => {
    if (!selectedScheduleId) {
      setItems([]);
      return;
    }
    setLoadingItems(true);
    try {
      const data = await scheduleItemList(selectedScheduleId);
      setItems(Array.isArray(data) ? data : []);
    } catch (err: any) {
      console.error("Failed to load schedule items:", err);
    } finally {
      setLoadingItems(false);
    }
  };

  useEffect(() => {
    loadSchedules();
  }, []);

  useEffect(() => {
    loadItems();
  }, [selectedScheduleId]);

  const currentSchedule = useMemo(() => schedules.find((s) => s.id === selectedScheduleId) || null, [schedules, selectedScheduleId]);

  const handleSetMain = async () => {
    if (!selectedScheduleId) return;
    try {
      await scheduleSetMain(selectedScheduleId);
      await loadSchedules(selectedScheduleId);
    } catch (err: any) {
      setError(err?.message || "Failed to set main schedule");
    }
  };

  const handleDeleteSchedule = async () => {
    if (!confirmDeleteScheduleId) return;
    try {
      await scheduleDelete(confirmDeleteScheduleId);
      setConfirmDeleteScheduleId(null);
      await loadSchedules();
    } catch (err: any) {
      setError(err?.message || "Failed to delete schedule");
    }
  };

  const filteredItems = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return items.filter((item) => {
      if (periodFilter !== "all" && item.time_period !== periodFilter) return false;
      if (dayFilter !== "all" && item.day_of_week !== dayFilter) return false;
      if (q) {
        const hay = [item.title, item.staff_name, item.custom_trainer_name, item.room].filter(Boolean).join(" ").toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
  }, [items, periodFilter, dayFilter, searchQuery]);

  const itemsByDay = useMemo(() => {
    const map: Record<number, ScheduleItemDto[]> = {};
    for (const day of DAYS_OF_WEEK) map[day.value] = [];
    for (const item of filteredItems) map[item.day_of_week]?.push(item);
    for (const day of DAYS_OF_WEEK) map[day.value].sort((a, b) => a.start_time.localeCompare(b.start_time));
    return map;
  }, [filteredItems]);

  // Figures for the whole timetable, not the filtered view.
  const stats = useMemo(() => {
    const trainers = new Set(items.map((i) => i.staff_name || i.custom_trainer_name).filter(Boolean));
    const perDay = DAYS_OF_WEEK.map((d) => ({ d, n: items.filter((i) => i.day_of_week === d.value).length }));
    const busiest = perDay.reduce((a, b) => (b.n > a.n ? b : a), perDay[0]);
    return {
      total: items.length,
      morning: items.filter((i) => i.time_period === "morning").length,
      afternoon: items.filter((i) => i.time_period === "afternoon").length,
      trainers: trainers.size,
      unassigned: items.filter((i) => !i.staff_name && !i.custom_trainer_name).length,
      busiest: busiest && busiest.n > 0 ? busiest : null,
      perDay: Object.fromEntries(perDay.map((p) => [p.d.value, p.n])) as Record<number, number>,
    };
  }, [items]);

  const openAddItem = (day: number, period: "morning" | "afternoon" = "morning") => {
    setQuickAddDay(day);
    setQuickAddPeriod(period);
    setEditingItem(null);
    setItemModalOpen(true);
  };

  const openEditItem = (item: ScheduleItemDto) => {
    setEditingItem(item);
    setItemModalOpen(true);
  };

  const filtersOn = periodFilter !== "all" || dayFilter !== "all" || searchQuery.trim() !== "";
  const visibleDays = DAYS_OF_WEEK.filter((d) => dayFilter === "all" || dayFilter === d.value);

  return (
    <Page>
      <PageHeader
        left={
          loading && schedules.length === 0 ? (
            <span style={{ fontSize: 13, color: UI.muted }}>Loading timetables…</span>
          ) : schedules.length === 0 ? (
            <span style={{ fontSize: 15, fontWeight: 700, color: UI.text }}>Class Schedules</span>
          ) : (
            <SegTabs
              value={selectedScheduleId ?? schedules[0].id}
              onChange={(id) => setSelectedScheduleId(id)}
              tabs={schedules.map((s) => ({
                id: s.id,
                label: (
                  <>
                    <span>{s.name}</span>
                    {s.is_main && (
                      <span title="Main timetable" style={{ width: 7, height: 7, borderRadius: "50%", background: UI.green, flexShrink: 0 }} />
                    )}
                  </>
                ),
              }))}
            />
          )
        }
        right={
          <>
            <button
              type="button"
              className="button ghost"
              onClick={() => {
                setEditingSchedule(null);
                setDuplicatingSchedule(null);
                setScheduleModalOpen(true);
              }}
              style={{ fontSize: 13, padding: "8px 14px" }}
            >
              + New Timetable
            </button>
            {currentSchedule && (
              <ScheduleMenu
                schedule={currentSchedule}
                canDelete={!currentSchedule.is_main && schedules.length > 1}
                onSetMain={handleSetMain}
                onRename={() => {
                  setEditingSchedule(currentSchedule);
                  setDuplicatingSchedule(null);
                  setScheduleModalOpen(true);
                }}
                onDuplicate={() => {
                  setDuplicatingSchedule(currentSchedule);
                  setEditingSchedule(null);
                  setScheduleModalOpen(true);
                }}
                onPrint={() => window.print()}
                onDelete={() => setConfirmDeleteScheduleId(currentSchedule.id)}
              />
            )}
            {selectedScheduleId && (
              <button className="button" type="button" onClick={() => openAddItem(dayFilter === "all" ? today : dayFilter, "morning")} style={{ fontSize: 13, padding: "8px 16px", fontWeight: 600 }}>
                + Add Class
              </button>
            )}
          </>
        }
      />

      {error && <ErrorBanner>{error}</ErrorBanner>}

      {!loading && !selectedScheduleId ? (
        <div style={CARD}>
          <EmptyState
            title="No timetable yet"
            sub="Create a weekly timetable, then add classes to each day with a time, trainer and room."
            action={
              <button
                type="button"
                className="button"
                onClick={() => {
                  setEditingSchedule(null);
                  setDuplicatingSchedule(null);
                  setScheduleModalOpen(true);
                }}
              >
                + New Timetable
              </button>
            }
          />
        </div>
      ) : (
        <>
          {/* Summary: the AM / PM cards double as filters. */}
          <CardGrid min={180}>
            <SummaryCard label="Classes per week" value={stats.total} active={periodFilter === "all" && filtersOn === false} onClick={() => setPeriodFilter("all")} />
            <SummaryCard
              label="Morning"
              value={stats.morning}
              active={periodFilter === "morning"}
              onClick={() => setPeriodFilter(periodFilter === "morning" ? "all" : "morning")}
            />
            <SummaryCard
              label="Afternoon & evening"
              value={stats.afternoon}
              active={periodFilter === "afternoon"}
              onClick={() => setPeriodFilter(periodFilter === "afternoon" ? "all" : "afternoon")}
            />
            <SummaryCard
              label="Trainers"
              value={stats.trainers}
              sub={stats.unassigned > 0 ? <span style={{ color: UI.amber }}>{stats.unassigned} class{stats.unassigned === 1 ? "" : "es"} unassigned</span> : "every class has a trainer"}
            />
            <SummaryCard label="Busiest day" value={stats.busiest ? stats.busiest.d.short : "—"} sub={stats.busiest ? `${stats.busiest.n} classes` : "no classes yet"} />
          </CardGrid>

          {/* Filters: search, day, and the view. */}
          <Toolbar>
            <SearchInput value={searchQuery} onChange={setSearchQuery} placeholder="Search class, trainer or room…" maxWidth={300} />
            <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center" }}>
              <Chip on={dayFilter === "all"} label="All week" onClick={() => setDayFilter("all")} />
              {DAYS_OF_WEEK.map((d) => (
                <Chip
                  key={d.value}
                  on={dayFilter === d.value}
                  label={d.short}
                  count={stats.perDay[d.value] || undefined}
                  color={d.value === today ? UI.green : undefined}
                  onClick={() => setDayFilter(dayFilter === d.value ? "all" : d.value)}
                />
              ))}
            </div>
            <div style={{ marginLeft: "auto", display: "flex", gap: 10, alignItems: "center" }}>
              {filtersOn && (
                <button
                  type="button"
                  onClick={() => {
                    setPeriodFilter("all");
                    setDayFilter("all");
                    setSearchQuery("");
                  }}
                  style={{ background: "none", border: "none", color: UI.muted, fontSize: 12, cursor: "pointer", textDecoration: "underline" }}
                >
                  Clear filters
                </button>
              )}
              <SegTabs
                size="sm"
                value={viewMode}
                onChange={setViewMode}
                tabs={[
                  { id: "week", label: "Week" },
                  { id: "agenda", label: "Agenda" },
                ]}
              />
            </div>
          </Toolbar>

          {loadingItems && items.length === 0 ? (
            <div style={{ ...CARD, padding: 40, textAlign: "center", color: UI.muted, fontSize: 13 }}>Loading timetable…</div>
          ) : viewMode === "week" ? (
            /* Week: a column per day, split into morning and afternoon. */
            <div style={{ ...CARD, padding: 12, overflowX: "auto", opacity: loadingItems ? 0.6 : 1 }}>
              <div
                style={{
                  display: "grid",
                  gridTemplateColumns: visibleDays.length === 1 ? "minmax(0, 1fr)" : `repeat(${visibleDays.length}, minmax(160px, 1fr))`,
                  gap: 10,
                  minWidth: visibleDays.length === 1 ? undefined : visibleDays.length * 170,
                }}
              >
                {visibleDays.map((day) => {
                  const dayItems = itemsByDay[day.value] || [];
                  const isToday = day.value === today;
                  const groups = (["morning", "afternoon"] as const)
                    .filter((p) => periodFilter === "all" || periodFilter === p)
                    .map((p) => ({ p, list: dayItems.filter((i) => i.time_period === p) }));
                  return (
                    <div
                      key={day.value}
                      style={{
                        background: isToday ? "rgba(var(--rgb-green), 0.04)" : UI.surfaceDeep,
                        border: `1px solid ${isToday ? "rgba(var(--rgb-green), 0.35)" : UI.border}`,
                        borderRadius: 10,
                        display: "flex",
                        flexDirection: "column",
                        minWidth: 0,
                        minHeight: 360,
                      }}
                    >
                      <div
                        style={{
                          padding: "10px 12px",
                          borderBottom: `1px solid ${UI.border}`,
                          display: "flex",
                          justifyContent: "space-between",
                          alignItems: "center",
                          gap: 6,
                        }}
                      >
                        <div style={{ display: "flex", alignItems: "baseline", gap: 6, minWidth: 0 }}>
                          <span style={{ fontWeight: 700, fontSize: 13, color: UI.text }}>{visibleDays.length === 1 ? day.name : day.short}</span>
                          {isToday && <span style={{ fontSize: 10.5, fontWeight: 700, color: UI.green, textTransform: "uppercase", letterSpacing: "0.04em" }}>Today</span>}
                          <span style={{ fontSize: 11, color: UI.faint }}>{dayItems.length}</span>
                        </div>
                        <button
                          type="button"
                          onClick={() => openAddItem(day.value, periodFilter === "afternoon" ? "afternoon" : "morning")}
                          title={`Add a class on ${day.name}`}
                          style={{
                            background: "rgba(var(--rgb-ov), 0.06)",
                            border: `1px solid ${UI.border}`,
                            color: UI.text2,
                            borderRadius: 6,
                            width: 24,
                            height: 24,
                            fontSize: 14,
                            lineHeight: 1,
                            cursor: "pointer",
                          }}
                        >
                          +
                        </button>
                      </div>
                      <div style={{ padding: 8, display: "flex", flexDirection: "column", gap: 10, flex: 1 }}>
                        {groups.map(({ p, list }) => (
                          <div key={p} style={{ display: "grid", gap: 6 }}>
                            <div style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 10.5, fontWeight: 700, color: PERIOD[p].color, textTransform: "uppercase", letterSpacing: "0.05em" }}>
                              <span>{PERIOD[p].short}</span>
                              <span style={{ flex: 1, height: 1, background: UI.border }} />
                            </div>
                            {list.length === 0 ? (
                              <button
                                type="button"
                                onClick={() => openAddItem(day.value, p)}
                                style={{
                                  border: `1px dashed ${UI.border}`,
                                  background: "transparent",
                                  color: UI.faint,
                                  borderRadius: 8,
                                  padding: "8px",
                                  fontSize: 11.5,
                                  cursor: "pointer",
                                }}
                              >
                                + Add
                              </button>
                            ) : (
                              list.map((item) => <ClassCard key={item.id} item={item} onClick={() => openEditItem(item)} />)
                            )}
                          </div>
                        ))}
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          ) : filteredItems.length === 0 ? (
            <div style={CARD}>
              <EmptyState title={filtersOn ? "No classes match these filters." : "No classes yet."} sub={filtersOn ? undefined : "Use + Add Class to put the first class on the timetable."} />
            </div>
          ) : (
            /* Agenda: every class in one table, grouped by day. */
            <div style={{ ...CARD, overflow: "hidden", opacity: loadingItems ? 0.6 : 1 }}>
              <div style={{ overflowX: "auto" }}>
                <table style={{ width: "100%", minWidth: 720, borderCollapse: "collapse", textAlign: "left", tableLayout: "fixed" }}>
                  <colgroup>
                    <col style={{ width: 120 }} />
                    <col />
                    <col style={{ width: "22%" }} />
                    <col style={{ width: "16%" }} />
                    <col style={{ width: 90 }} />
                    <col style={{ width: 80 }} />
                  </colgroup>
                  <thead>
                    <tr>
                      <th style={TH}>Time</th>
                      <th style={TH}>Class</th>
                      <th style={TH}>Trainer</th>
                      <th style={TH}>Room</th>
                      <th style={TH}>Period</th>
                      <th style={{ ...TH, textAlign: "right" }} />
                    </tr>
                  </thead>
                  <tbody>
                    {visibleDays.map((day) => {
                      const dayItems = itemsByDay[day.value] || [];
                      if (dayItems.length === 0) return null;
                      return [
                        <tr key={`h${day.value}`}>
                          <td
                            colSpan={6}
                            style={{
                              padding: "8px 14px",
                              background: "rgba(var(--rgb-ov), 0.03)",
                              borderBottom: `1px solid ${UI.border}`,
                              fontSize: 12,
                              fontWeight: 700,
                              color: day.value === today ? UI.green : UI.text2,
                              textTransform: "uppercase",
                              letterSpacing: "0.05em",
                            }}
                          >
                            {day.name}
                            {day.value === today ? " · today" : ""}
                            <span style={{ color: UI.faint, fontWeight: 500, marginLeft: 8 }}>{dayItems.length}</span>
                          </td>
                        </tr>,
                        ...dayItems.map((item) => {
                          const t = trainerOf(item);
                          return (
                            <tr key={item.id} className="kit-row" style={{ cursor: "pointer" }} onClick={() => openEditItem(item)}>
                              <td style={{ ...TD, fontFamily: "monospace", fontWeight: 700, color: UI.text, whiteSpace: "nowrap" }}>
                                {item.start_time}–{item.end_time}
                              </td>
                              <td style={TD}>
                                <span style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0 }}>
                                  <span style={{ width: 10, height: 10, borderRadius: 3, background: item.color || DEFAULT_CLASS_COLOR, flexShrink: 0 }} />
                                  <Clip style={{ fontWeight: 600, color: UI.text }}>{item.title}</Clip>
                                </span>
                              </td>
                              <td style={TD}>
                                <span style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0 }}>
                                  <Clip style={{ color: t.kind === "none" ? UI.faint : UI.text3 }}>{t.name}</Clip>
                                  {t.kind === "guest" && <Badge tone="accent">Guest</Badge>}
                                </span>
                              </td>
                              <td style={TD}>
                                <Clip style={{ color: UI.muted }}>{item.room || "—"}</Clip>
                              </td>
                              <td style={TD}>
                                <Badge color={PERIOD[item.time_period].color}>{PERIOD[item.time_period].short}</Badge>
                              </td>
                              <td style={{ ...TD, textAlign: "right" }}>
                                <button
                                  type="button"
                                  className="button ghost"
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    openEditItem(item);
                                  }}
                                  style={{ padding: "4px 10px", fontSize: 12 }}
                                >
                                  Edit
                                </button>
                              </td>
                            </tr>
                          );
                        }),
                      ];
                    })}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </>
      )}

      {scheduleModalOpen && (
        <ScheduleModal
          open={scheduleModalOpen}
          editingSchedule={editingSchedule}
          duplicatingSchedule={duplicatingSchedule}
          onClose={() => {
            setScheduleModalOpen(false);
            setEditingSchedule(null);
            setDuplicatingSchedule(null);
          }}
          onSaved={(saved) => {
            loadSchedules(saved.id);
          }}
        />
      )}

      {itemModalOpen && selectedScheduleId && (
        <ScheduleItemModal
          open={itemModalOpen}
          scheduleId={selectedScheduleId}
          editingItem={editingItem}
          initialDay={quickAddDay}
          initialPeriod={quickAddPeriod}
          onClose={() => {
            setItemModalOpen(false);
            setEditingItem(null);
          }}
          onSaved={loadItems}
        />
      )}

      {confirmDeleteScheduleId && (
        <ConfirmModal
          open={Boolean(confirmDeleteScheduleId)}
          title="Delete Timetable"
          message="Delete this weekly timetable? Every class on it is removed permanently."
          danger
          confirmLabel="Delete Timetable"
          onClose={() => setConfirmDeleteScheduleId(null)}
          onConfirm={handleDeleteSchedule}
        />
      )}
    </Page>
  );
}

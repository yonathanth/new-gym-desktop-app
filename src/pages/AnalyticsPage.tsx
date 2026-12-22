import { useEffect, useMemo, useRef, useState } from "react";
import {
  analyticsDashboard,
  analyticsPeople,
  type AnalyticsDashboard,
  type AnalyticsPeoplePage,
  type DashboardPerson,
  type DashboardPoint,
} from "../api/tauri";
import { useCalendar } from "../CalendarContext";
import { formatDate } from "../utils/date";
import {
  Badge,
  CARD as KIT_CARD,
  Clip,
  EmptyState,
  ErrorBanner,
  Page,
  PageHeader,
  Pager,
  SearchInput,
  SectionTitle,
  SegTabs,
  TD,
  TH,
  UI,
} from "../components/ui/PageKit";
import { getMemberFieldsConfig } from "../utils/memberFieldsConfig";
import FinanceFromTag from "../components/FinanceFromTag";

/*
 * Colour roles (dark surface). Each area has one series colour, validated together
 * with the data-viz palette checker against the card surface #141417 (lightness,
 * chroma, CVD and normal-vision separation, 3:1 contrast): revenue aqua,
 * attendance blue, members magenta. Deltas use the reserved status colours and
 * always carry an arrow and a word, never colour alone. The heatmap is one hue
 * (blue) from dark to light.
 */
const C = {
  surface: "var(--c-141417)",
  surfaceDeep: "var(--c-0c0c0e)",
  border: "var(--c-27272e)",
  grid: "var(--c-232329)",
  text: "var(--c-ffffff)",
  text2: "var(--c-cbd5e1)",
  muted: "var(--c-94a3b8)",
  faint: "var(--c-64748b)",
  revenue: "var(--c-199e70)",
  attendance: "var(--c-3987e5)",
  members: "var(--c-d55181)",
  good: "var(--c-0ca30c)",
  critical: "var(--c-d03b3b)",
};

/** Sequential blue, low (near the surface) to high, for the attendance heatmap. */
const HEAT = ["var(--c-104281)", "var(--c-184f95)", "var(--c-1c5cab)", "var(--c-256abf)", "var(--c-2a78d6)", "var(--c-3987e5)", "var(--c-5598e7)", "var(--c-6da7ec)", "var(--c-86b6ef)"];

const CARD: React.CSSProperties = { ...KIT_CARD, borderRadius: 12, padding: "16px 18px", minWidth: 0 };

type RangeKey = "7d" | "30d" | "90d" | "month" | "year" | "custom";
const RANGES: Array<{ id: RangeKey; label: string }> = [
  { id: "7d", label: "7 days" },
  { id: "30d", label: "30 days" },
  { id: "90d", label: "90 days" },
  { id: "month", label: "This month" },
  { id: "year", label: "This year" },
  { id: "custom", label: "Custom" },
];

type TabKey = "overview" | "revenue" | "attendance" | "members" | "follow_up";

function ymd(d: Date): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function rangeDates(key: RangeKey, from: string, to: string): { from: string; to: string } {
  const today = new Date();
  const back = (n: number) => ymd(new Date(today.getFullYear(), today.getMonth(), today.getDate() - n));
  switch (key) {
    case "7d":
      return { from: back(6), to: ymd(today) };
    case "30d":
      return { from: back(29), to: ymd(today) };
    case "90d":
      return { from: back(89), to: ymd(today) };
    case "month":
      return { from: ymd(new Date(today.getFullYear(), today.getMonth(), 1)), to: ymd(today) };
    case "year":
      return { from: ymd(new Date(today.getFullYear(), 0, 1)), to: ymd(today) };
    default:
      return { from: from || back(29), to: to || ymd(today) };
  }
}

/** 1,284 / 12.9K / 4.2M */
function compact(n: number): string {
  const abs = Math.abs(n);
  if (abs >= 1_000_000) return `${(n / 1_000_000).toFixed(abs >= 10_000_000 ? 0 : 1)}M`;
  if (abs >= 10_000) return `${(n / 1000).toFixed(abs >= 100_000 ? 0 : 1)}K`;
  return Math.round(n).toLocaleString();
}

function etb(n: number): string {
  return `${Math.round(n).toLocaleString()} ETB`;
}

/**
 * Every day (or week, or month for long ranges) in the range, with zeros where
 * nothing happened, so gaps show as gaps instead of disappearing.
 */
function bucketed(points: DashboardPoint[], from: string, to: string): Array<{ key: string; start: Date; value: number }> {
  const start = new Date(`${from}T00:00:00`);
  const end = new Date(`${to}T00:00:00`);
  const days = Math.round((end.getTime() - start.getTime()) / 86400000) + 1;
  const unit: "day" | "week" | "month" = days > 400 ? "month" : days > 92 ? "week" : "day";
  const keyOf = (d: Date) => {
    if (unit === "month") return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`;
    if (unit === "week") {
      const m = new Date(d);
      m.setDate(d.getDate() - ((d.getDay() + 6) % 7));
      return ymd(m);
    }
    return ymd(d);
  };
  const out = new Map<string, { key: string; start: Date; value: number }>();
  for (let i = 0; i < days; i++) {
    const d = new Date(start.getFullYear(), start.getMonth(), start.getDate() + i);
    const k = keyOf(d);
    if (!out.has(k)) out.set(k, { key: k, start: d, value: 0 });
  }
  for (const p of points) {
    const k = keyOf(new Date(`${p.date}T00:00:00`));
    const b = out.get(k);
    if (b) b.value += p.value;
  }
  return [...out.values()];
}

function openMember(id: number) {
  window.dispatchEvent(new CustomEvent("app:navigate", { detail: { route: "member_detail", id } }));
}

// ---------------------------------------------------------------------------
// Pieces
// ---------------------------------------------------------------------------

function Delta({ now, before, upIsGood = true }: { now: number; before: number; upIsGood?: boolean }) {
  if (before === 0 && now === 0) return <span style={{ fontSize: 11.5, color: C.faint }}>No change</span>;
  if (before === 0) return <span style={{ fontSize: 11.5, color: C.faint }}>None in the period before</span>;
  const pct = ((now - before) / before) * 100;
  const up = pct > 0;
  const flat = Math.abs(pct) < 0.5;
  const good = flat ? null : up === upIsGood;
  return (
    <span style={{ fontSize: 11.5, fontWeight: 600, color: good == null ? C.faint : good ? C.good : C.critical, whiteSpace: "nowrap" }}>
      {flat ? "→" : up ? "▲" : "▼"} {Math.abs(pct).toFixed(pct > -10 && pct < 10 ? 1 : 0)}%{" "}
      <span style={{ color: C.faint, fontWeight: 500 }}>{flat ? "no change" : up ? "up" : "down"}</span>
    </span>
  );
}

/** A period figure with its change from the period before. */
function Kpi({
  label,
  value,
  now,
  before,
  upIsGood,
  onClick,
  hint,
}: {
  label: string;
  value: string;
  now: number;
  before: number;
  upIsGood?: boolean;
  onClick?: () => void;
  hint?: string;
}) {
  return (
    <div
      onClick={onClick}
      role={onClick ? "button" : undefined}
      title={hint}
      style={{
        ...CARD,
        display: "grid",
        gap: 6,
        alignContent: "start",
        cursor: onClick ? "pointer" : "default",
        transition: "background 120ms ease",
      }}
    >
      <span style={{ fontSize: 12, color: C.muted, display: "flex", justifyContent: "space-between", gap: 8 }}>
        <Clip>{label}</Clip>
        {onClick && <span style={{ color: C.faint, flexShrink: 0 }}>›</span>}
      </span>
      <span style={{ fontSize: 24, fontWeight: 700, color: C.text, letterSpacing: "-0.01em", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
        {value}
      </span>
      <Delta now={now} before={before} upIsGood={upIsGood} />
    </div>
  );
}

/** Shared floating tooltip, positioned from the pointer and kept on screen. */
function useTooltip() {
  const [tip, setTip] = useState<{ x: number; y: number; lines: string[] } | null>(null);
  const flip = tip ? tip.x > window.innerWidth - 200 : false;
  const node = tip ? (
    <div
      style={{
        position: "fixed",
        left: flip ? undefined : tip.x + 14,
        right: flip ? window.innerWidth - tip.x + 14 : undefined,
        top: tip.y - 10,
        background: "var(--c-0b0b0d)",
        border: `1px solid ${C.border}`,
        borderRadius: 8,
        padding: "7px 10px",
        pointerEvents: "none",
        zIndex: 50,
        boxShadow: "0 8px 24px rgba(var(--rgb-shade), calc(0.5 * var(--shade-k)))",
        whiteSpace: "nowrap",
      }}
    >
      {tip.lines.map((l, i) => (
        <div key={i} style={{ fontSize: i === 0 ? 11.5 : 13, color: i === 0 ? C.muted : C.text, fontWeight: i === 0 ? 500 : 700 }}>
          {l}
        </div>
      ))}
    </div>
  ) : null;
  return { node, show: (e: React.MouseEvent, lines: string[]) => setTip({ x: e.clientX, y: e.clientY, lines }), hide: () => setTip(null) };
}

/**
 * Columns over time: one series, 4px rounded tops, 2px gaps, hairline grid, a
 * hover tooltip per column, and a table view for exact values.
 */
function ColumnChart({
  points,
  from,
  to,
  format,
  label,
  color,
  calendar,
  height = 180,
}: {
  points: DashboardPoint[];
  from: string;
  to: string;
  format: (n: number) => string;
  label: string;
  color: string;
  calendar: { calendar: "gc" | "et" };
  height?: number;
}) {
  const buckets = useMemo(() => bucketed(points, from, to), [points, from, to]);
  const [asTable, setAsTable] = useState(false);
  const { node, show, hide } = useTooltip();
  const wrap = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(600);
  useEffect(() => {
    const el = wrap.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setWidth(el.clientWidth));
    ro.observe(el);
    setWidth(el.clientWidth);
    return () => ro.disconnect();
  }, []);

  const H = height;
  const padL = 44;
  const padB = 22;
  // Room above the plot for the top tick label, so it is never cut off.
  const padT = 10;
  const plotW = Math.max(100, width - padL - 6);
  const max = Math.max(1, ...buckets.map((b) => b.value));
  // A clean top tick: 1, 2 or 5 × 10^n.
  const mag = Math.pow(10, Math.floor(Math.log10(max)));
  const niceMax = [1, 2, 5, 10].map((m) => m * mag).find((v) => v >= max) ?? max;
  const slot = plotW / Math.max(1, buckets.length);
  const barW = Math.max(2, Math.min(24, slot - 2));
  const gap = buckets.length > 1 ? buckets[1].start.getTime() - buckets[0].start.getTime() : 0;
  const unit = gap > 86400000 * 20 ? "month" : gap > 86400000 * 2 ? "week" : "day";
  const labelOf = (b: { start: Date }) =>
    unit === "week"
      ? `Week of ${formatDate(b.start, calendar)}`
      : unit === "month"
      ? b.start.toLocaleDateString(undefined, { month: "long", year: "numeric" })
      : formatDate(b.start, calendar);
  const tickIdx = buckets.length <= 1 ? [0] : [0, Math.floor((buckets.length - 1) / 2), buckets.length - 1];
  const total = buckets.reduce((s, b) => s + b.value, 0);

  return (
    <div ref={wrap} style={{ display: "grid", gap: 8, minWidth: 0 }}>
      <div style={{ display: "flex", alignItems: "baseline", gap: 8, flexWrap: "wrap" }}>
        <span style={{ fontSize: 13, fontWeight: 600, color: C.text }}>{label}</span>
        <span style={{ fontSize: 12, color: C.muted, flex: 1, minWidth: 0 }}>
          {unit === "day" ? "per day" : unit === "week" ? "per week" : "per month"} · total{" "}
          <strong style={{ color: C.text2 }}>{format(total)}</strong>
        </span>
        <button
          type="button"
          onClick={() => setAsTable((v) => !v)}
          style={{ background: "none", border: "none", color: C.muted, fontSize: 11.5, cursor: "pointer", textDecoration: "underline" }}
        >
          {asTable ? "Show chart" : "Show table"}
        </button>
      </div>
      {asTable ? (
        <div style={{ maxHeight: H + padT + padB, overflowY: "auto", fontSize: 12.5 }}>
          <table style={{ width: "100%", borderCollapse: "collapse" }}>
            <tbody>
              {buckets.map((b) => (
                <tr key={b.key} style={{ borderTop: `1px solid ${C.grid}` }}>
                  <td style={{ padding: "5px 4px", color: C.text2 }}>{labelOf(b)}</td>
                  <td style={{ padding: "5px 4px", color: C.text, textAlign: "right", fontVariantNumeric: "tabular-nums" }}>{format(b.value)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        <svg width={width} height={H + padT + padB} style={{ display: "block", maxWidth: "100%" }} onMouseLeave={hide}>
          <g transform={`translate(0, ${padT})`}>
          {[0, 0.5, 1].map((f) => {
            const y = H - f * H;
            return (
              <g key={f}>
                <line x1={padL} x2={padL + plotW} y1={y} y2={y} stroke={C.grid} strokeWidth={1} />
                <text x={padL - 8} y={y + 4} textAnchor="end" fontSize={10.5} fill={C.faint}>
                  {compact(niceMax * f)}
                </text>
              </g>
            );
          })}
          {buckets.map((b, i) => {
            const h = (b.value / niceMax) * (H - 2);
            const x = padL + i * slot + (slot - barW) / 2;
            const r = Math.min(4, barW / 2, h);
            return (
              <g key={b.key}>
                {/* The hit target is the whole column slot, not just the bar. */}
                <rect x={padL + i * slot} y={0} width={slot} height={H} fill="transparent" onMouseMove={(e) => show(e, [labelOf(b), format(b.value)])} />
                {h > 0 && (
                  <path
                    d={`M${x},${H} L${x},${H - h + r} Q${x},${H - h} ${x + r},${H - h} L${x + barW - r},${H - h} Q${x + barW},${H - h} ${x + barW},${H - h + r} L${x + barW},${H} Z`}
                    fill={color}
                    pointerEvents="none"
                  />
                )}
              </g>
            );
          })}
          {tickIdx.map((i) => (
            <text
              key={i}
              x={padL + i * slot + slot / 2}
              y={H + 16}
              textAnchor={i === 0 ? "start" : i === buckets.length - 1 ? "end" : "middle"}
              fontSize={10.5}
              fill={C.faint}
            >
              {buckets[i] ? (unit === "month" ? buckets[i].start.toLocaleDateString(undefined, { month: "short" }) : formatDate(buckets[i].start, calendar)) : ""}
            </text>
          ))}
          </g>
        </svg>
      )}
      {node}
    </div>
  );
}

/** Horizontal bars for comparing categories: one hue, value at the tip. With
 *  `onSelect`, each row opens what it counts; `selected` marks the one open. */
function BarList({
  items,
  format,
  empty,
  color,
  onSelect,
  selected,
}: {
  items: Array<{ label: string; value: number; note?: string }>;
  format: (n: number) => string;
  empty: string;
  color: string;
  onSelect?: (index: number) => void;
  selected?: number | null;
}) {
  if (items.length === 0) return <div style={{ fontSize: 12.5, color: C.faint, padding: "8px 0" }}>{empty}</div>;
  const max = Math.max(1, ...items.map((i) => i.value));
  const total = items.reduce((s, i) => s + i.value, 0);
  return (
    <div style={{ display: "grid", gap: 10 }}>
      {items.map((it, i) => (
        <div
          key={it.label}
          role={onSelect ? "button" : undefined}
          tabIndex={onSelect ? 0 : undefined}
          onClick={onSelect ? () => onSelect(i) : undefined}
          onKeyDown={onSelect ? (e) => (e.key === "Enter" || e.key === " ") && onSelect(i) : undefined}
          className={onSelect ? "kit-row" : undefined}
          style={{
            display: "grid",
            gap: 4,
            minWidth: 0,
            cursor: onSelect ? "pointer" : undefined,
            borderRadius: 6,
            padding: onSelect ? "4px 6px" : undefined,
            margin: onSelect ? "-4px -6px" : undefined,
            outline: selected === i ? `1px solid ${color}` : undefined,
          }}
          title={`${it.label}: ${format(it.value)}${it.note ? ` · ${it.note}` : ""}${onSelect ? " · click to see who" : ""}`}
        >
          <div style={{ display: "flex", alignItems: "baseline", gap: 8, fontSize: 12.5, minWidth: 0 }}>
            <span style={{ color: C.text2, flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{it.label}</span>
            {it.note && <span style={{ color: C.faint, fontSize: 11, whiteSpace: "nowrap" }}>{it.note}</span>}
            <span style={{ color: C.text, fontWeight: 700, fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap" }}>{format(it.value)}</span>
            {total > 0 && (
              <span style={{ color: C.faint, fontSize: 11, width: 36, textAlign: "right", fontVariantNumeric: "tabular-nums" }}>
                {Math.round((it.value / total) * 100)}%
              </span>
            )}
          </div>
          <div style={{ height: 8, borderRadius: 4, background: C.surfaceDeep }}>
            <div style={{ width: `${(it.value / max) * 100}%`, minWidth: it.value > 0 ? 4 : 0, height: "100%", borderRadius: 4, background: color }} />
          </div>
        </div>
      ))}
    </div>
  );
}

const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/** Check-ins by weekday and hour: when the floor is busy. */
function Heatmap({ cells }: { cells: AnalyticsDashboard["heatmap"] }) {
  const { node, show, hide } = useTooltip();
  if (cells.length === 0) return <div style={{ fontSize: 12.5, color: C.faint }}>No check-ins in this period.</div>;
  // Only the hours anyone came, so the grid is not mostly empty night.
  const hours = cells.map((c) => c.hour);
  const lo = Math.min(...hours);
  const hi = Math.max(...hours);
  const grid = new Map<string, number>();
  for (const c of cells) grid.set(`${(c.weekday + 6) % 7}:${c.hour}`, c.count);
  const max = Math.max(...cells.map((c) => c.count));
  const cols = hi - lo + 1;
  const busiest = cells.reduce((a, b) => (b.count > a.count ? b : a));

  return (
    <div style={{ display: "grid", gap: 10, minWidth: 0 }} onMouseLeave={hide}>
      <div style={{ display: "flex", alignItems: "baseline", gap: 8, flexWrap: "wrap" }}>
        <span style={{ fontSize: 13, fontWeight: 600, color: C.text }}>Busy hours</span>
        <span style={{ fontSize: 12, color: C.muted }}>
          busiest{" "}
          <strong style={{ color: C.text2 }}>
            {WEEKDAYS[(busiest.weekday + 6) % 7]} {String(busiest.hour).padStart(2, "0")}:00
          </strong>{" "}
          ({busiest.count} check-ins)
        </span>
      </div>
      <div style={{ overflowX: "auto" }}>
        <div style={{ display: "grid", gridTemplateColumns: `36px repeat(${cols}, minmax(14px, 1fr))`, gap: 2, minWidth: 36 + cols * 16 }}>
          <span />
          {Array.from({ length: cols }, (_, i) => (
            <span key={i} style={{ fontSize: 9.5, color: C.faint, textAlign: "center" }}>
              {(lo + i) % 3 === 0 ? String(lo + i).padStart(2, "0") : ""}
            </span>
          ))}
          {WEEKDAYS.map((wd, r) => (
            <div key={wd} style={{ display: "contents" }}>
              <span style={{ fontSize: 11, color: C.muted, alignSelf: "center" }}>{wd}</span>
              {Array.from({ length: cols }, (_, i) => {
                const h = lo + i;
                const v = grid.get(`${r}:${h}`) ?? 0;
                const step = v === 0 ? -1 : Math.min(HEAT.length - 1, Math.floor((v / max) * (HEAT.length - 1)));
                return (
                  <div
                    key={h}
                    onMouseMove={(e) => show(e, [`${wd} ${String(h).padStart(2, "0")}:00`, `${v} check-in${v === 1 ? "" : "s"}`])}
                    style={{ height: 20, borderRadius: 3, background: step < 0 ? C.surfaceDeep : HEAT[step] }}
                  />
                );
              })}
            </div>
          ))}
        </div>
      </div>
      <div style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 10.5, color: C.faint }}>
        Fewer
        {HEAT.filter((_, i) => i % 2 === 0).map((c) => (
          <span key={c} style={{ width: 14, height: 8, borderRadius: 2, background: c }} />
        ))}
        More
      </div>
      {node}
    </div>
  );
}

/** A short list of people to act on, each opening the member. */
function PeopleList({
  title,
  sub,
  people,
  empty,
  calendar,
  dateLabel,
  tone,
}: {
  title: string;
  sub: string;
  people: DashboardPerson[];
  empty: string;
  calendar: { calendar: "gc" | "et" };
  dateLabel: string;
  tone: "warn" | "bad";
}) {
  return (
    <div style={{ ...CARD, padding: 0, display: "flex", flexDirection: "column", minHeight: 0 }}>
      <div style={{ padding: "14px 18px", borderBottom: `1px solid ${C.border}`, display: "flex", alignItems: "center", gap: 10 }}>
        <div style={{ flex: 1, minWidth: 0 }}>
          <div style={{ fontSize: 13.5, fontWeight: 700, color: C.text }}>{title}</div>
          <div style={{ fontSize: 11.5, color: C.faint }}>{sub}</div>
        </div>
        <Badge tone={tone}>{people.length}{people.length >= 25 ? "+" : ""}</Badge>
      </div>
      {people.length === 0 ? (
        <EmptyState title={empty} />
      ) : (
        <div style={{ display: "grid", maxHeight: 360, overflowY: "auto" }}>
          {people.map((p) => (
            <button
              key={p.id}
              type="button"
              onClick={() => openMember(p.id)}
              style={{
                display: "grid",
                gridTemplateColumns: "minmax(0, 1fr) auto",
                gap: 10,
                alignItems: "center",
                textAlign: "left",
                background: "transparent",
                border: "none",
                borderBottom: `1px solid ${C.grid}`,
                padding: "10px 18px",
                cursor: "pointer",
                font: "inherit",
              }}
            >
              <span style={{ display: "grid", minWidth: 0 }}>
                <Clip style={{ fontSize: 13, color: C.text, fontWeight: 600 }}>{p.full_name}</Clip>
                <Clip style={{ fontSize: 11, color: C.faint }}>
                  {p.plan ?? "No plan"} · {p.phone_number}
                </Clip>
              </span>
              <span style={{ fontSize: 11.5, color: C.text2, whiteSpace: "nowrap" }}>
                {dateLabel} {formatDate(p.end_date, calendar)}
              </span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

const STATUS_TONE: Record<string, "good" | "info" | "warn" | "bad" | "neutral"> = {
  active: "good",
  frozen: "info",
  pending: "warn",
  inactive: "bad",
  expired: "bad",
};

/**
 * Who joined and who renewed in the period. The counts come with the dashboard;
 * the lists are only fetched when asked for, a page at a time.
 */
function MemberMovement({
  from,
  to,
  data,
  calendar,
}: {
  from: string;
  to: string;
  data: AnalyticsDashboard;
  calendar: { calendar: "gc" | "et" };
}) {
  const [kind, setKind] = useState<"new" | "renewed">("new");
  const [opened, setOpened] = useState(false);
  /** The package the list is narrowed to, from a click on its breakdown. */
  const [plan, setPlan] = useState<{ id: number; label: string } | null>(null);
  /** Or to one source, "" being not recorded. Only one of the two at a time. */
  const [source, setSource] = useState<string | null>(null);
  const [page, setPage] = useState(1);
  const [search, setSearch] = useState("");
  const [q, setQ] = useState("");
  const [res, setRes] = useState<AnalyticsPeoplePage | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const PAGE = 15;

  useEffect(() => {
    const t = window.setTimeout(() => setQ(search.trim()), 250);
    return () => window.clearTimeout(t);
  }, [search]);

  useEffect(() => setPage(1), [kind, q, from, to, plan, source]);
  const clearFilter = () => {
    setPlan(null);
    setSource(null);
  };
  // A filter belongs to the range it was picked in.
  useEffect(clearFilter, [from, to]);

  useEffect(() => {
    if (!opened) return;
    let cancelled = false;
    setLoading(true);
    analyticsPeople({ kind, from, to, q, plan: plan?.id ?? null, source, page, pageSize: PAGE })
      .then((r) => {
        if (cancelled) return;
        setRes(r);
        setError(null);
      })
      .catch((e) => !cancelled && setError(String((e as { message?: string })?.message ?? e)))
      .finally(() => !cancelled && setLoading(false));
    return () => {
      cancelled = true;
    };
  }, [opened, kind, from, to, q, page, plan, source]);

  const cur = data.current;
  const prev = data.previous;
  const vsBefore = (n: number) => `${n} before`;
  const showPlan = (k: "new" | "renewed", p: { plan_id: number; label: string }) => {
    setKind(k);
    setSource(null);
    setPlan({ id: p.plan_id, label: p.label });
    setOpened(true);
  };
  const sourceLabel = (s: string) => s || "Not recorded";
  // Shown once it is asked for or anyone in the period has an answer.
  const showSources = getMemberFieldsConfig().heardFrom || data.new_by_source.some((s) => s.source !== "");

  return (
    <div style={{ display: "grid", gap: 12 }}>
      <SectionTitle title="New and renewed" sub="who joined and who came back for another period" />
      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(220px, 1fr))", gap: 12 }}>
        <Kpi
          label="New members"
          value={compact(cur.new_members)}
          now={cur.new_members}
          before={prev.new_members}
          onClick={() => {
            setKind("new");
            clearFilter();
            setOpened(true);
          }}
          hint="Show who joined"
        />
        <Kpi
          label="Membership renewals"
          value={compact(cur.renewals)}
          now={cur.renewals}
          before={prev.renewals}
          onClick={() => {
            setKind("renewed");
            clearFilter();
            setOpened(true);
          }}
          hint="Show who renewed"
        />
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(300px, 1fr))", gap: 12 }}>
        <div style={{ ...CARD, display: "grid", gap: 12, alignContent: "start" }}>
          <SectionTitle title="New members by package" sub="click a package to see who" />
          <BarList
            items={data.new_by_plan.map((p) => ({ label: p.label, value: p.count, note: vsBefore(p.previous) }))}
            format={(n) => compact(n)}
            empty="Nobody joined in this period."
            color={C.members}
            onSelect={(i) => showPlan("new", data.new_by_plan[i])}
            selected={kind === "new" && plan ? data.new_by_plan.findIndex((p) => p.plan_id === plan.id) : null}
          />
        </div>
        <div style={{ ...CARD, display: "grid", gap: 12, alignContent: "start" }}>
          <SectionTitle title="Renewals by package" sub="the package each renewal paid for" />
          <BarList
            items={data.renewals_by_plan.map((p) => ({
              label: p.label,
              value: p.count,
              note: `${etb(p.amount)} · ${vsBefore(p.previous)}`,
            }))}
            format={(n) => compact(n)}
            empty="Nobody renewed in this period."
            color={C.members}
            onSelect={(i) => showPlan("renewed", data.renewals_by_plan[i])}
            selected={kind === "renewed" && plan ? data.renewals_by_plan.findIndex((p) => p.plan_id === plan.id) : null}
          />
        </div>
        {showSources && (
          <div style={{ ...CARD, display: "grid", gap: 12, alignContent: "start" }}>
            <SectionTitle title="How new members heard about us" sub="click a source to see who" />
            <BarList
              items={data.new_by_source.map((s) => ({ label: sourceLabel(s.source), value: s.count, note: vsBefore(s.previous) }))}
              format={(n) => compact(n)}
              empty="Nobody joined in this period."
              color={C.members}
              onSelect={(i) => {
                setKind("new");
                setPlan(null);
                setSource(data.new_by_source[i].source);
                setOpened(true);
              }}
              selected={kind === "new" && source !== null ? data.new_by_source.findIndex((s) => s.source === source) : null}
            />
          </div>
        )}
      </div>

      <div style={{ ...KIT_CARD, overflow: "hidden" }}>
        <div
          style={{
            padding: "12px 16px",
            display: "flex",
            alignItems: "center",
            gap: 12,
            flexWrap: "wrap",
            borderBottom: opened ? `1px solid ${UI.border}` : "none",
          }}
        >
          <SegTabs
            size="sm"
            value={kind}
            onChange={(k) => {
              setKind(k);
              clearFilter();
            }}
            tabs={[
              { id: "new", label: "New members", count: cur.new_members },
              { id: "renewed", label: "Renewed", count: cur.renewals },
            ]}
          />
          {opened ? (
            <>
              <SearchInput value={search} onChange={setSearch} placeholder="Search by name or phone…" maxWidth={300} />
              {plan && (
                <button
                  type="button"
                  className="button ghost"
                  onClick={() => setPlan(null)}
                  title="Show every package"
                  style={{ fontSize: 12, padding: "4px 10px", borderRadius: 999 }}
                >
                  Package: {plan.label} ✕
                </button>
              )}
              {source !== null && (
                <button
                  type="button"
                  className="button ghost"
                  onClick={() => setSource(null)}
                  title="Show every source"
                  style={{ fontSize: 12, padding: "4px 10px", borderRadius: 999 }}
                >
                  Heard from: {sourceLabel(source)} ✕
                </button>
              )}
              <span style={{ fontSize: 12, color: UI.muted, marginLeft: "auto" }}>
                {res && kind === "renewed" && res.events !== res.total
                  ? `${res.total} member${res.total === 1 ? "" : "s"} · ${res.events} renewals`
                  : null}
              </span>
            </>
          ) : (
            <button type="button" className="button" onClick={() => setOpened(true)} style={{ marginLeft: "auto", fontSize: 12.5, padding: "7px 14px" }}>
              Show {kind === "new" ? "new members" : "who renewed"}
            </button>
          )}
        </div>

        {!opened ? null : error ? (
          <div style={{ padding: 16 }}>
            <ErrorBanner>{error}</ErrorBanner>
          </div>
        ) : !res ? (
          <div style={{ padding: 20, fontSize: 13, color: UI.muted }}>Loading…</div>
        ) : res.items.length === 0 ? (
          <EmptyState
            title={
              q
                ? "Nobody matches that search."
                : plan
                  ? `Nobody on ${plan.label} in this list.`
                  : kind === "new"
                    ? "Nobody joined in this period."
                    : "Nobody renewed in this period."
            }
          />
        ) : (
          <div style={{ opacity: loading ? 0.55 : 1, transition: "opacity 120ms" }}>
            <div style={{ overflowX: "auto" }}>
              <table style={{ width: "100%", minWidth: 620, borderCollapse: "collapse", textAlign: "left", tableLayout: "fixed" }}>
                <colgroup>
                  <col style={{ width: "34%" }} />
                  <col style={{ width: "22%" }} />
                  <col style={{ width: "16%" }} />
                  <col style={{ width: "14%" }} />
                  <col style={{ width: "14%" }} />
                </colgroup>
                <thead>
                  <tr>
                    <th style={TH}>Member</th>
                    <th style={TH}>Plan</th>
                    <th style={TH}>{kind === "new" ? "Joined" : "Last renewed"}</th>
                    <th style={{ ...TH, textAlign: kind === "renewed" ? "right" : "left" }}>{kind === "new" ? "Status" : "Renewals"}</th>
                    <th style={{ ...TH, textAlign: kind === "renewed" ? "right" : "left" }}>{kind === "new" ? "" : "Paid"}</th>
                  </tr>
                </thead>
                <tbody>
                  {res.items.map((p) => (
                    <tr key={p.id} onClick={() => openMember(p.id)} style={{ cursor: "pointer" }} className="kit-row">
                      <td style={TD}>
                        <Clip style={{ color: UI.text, fontWeight: 600 }}>{p.full_name}</Clip>
                        <Clip style={{ fontSize: 11.5, color: UI.faint }}>{p.phone_number}</Clip>
                      </td>
                      <td style={TD}>
                        <Clip>{p.plan ?? "—"}</Clip>
                      </td>
                      <td style={{ ...TD, whiteSpace: "nowrap" }}>{formatDate(p.date, calendar)}</td>
                      {kind === "new" ? (
                        <>
                          <td style={TD}>
                            <Badge tone={STATUS_TONE[p.status] ?? "neutral"}>{p.status}</Badge>
                          </td>
                          <td style={TD} />
                        </>
                      ) : (
                        <>
                          <td style={{ ...TD, textAlign: "right", fontVariantNumeric: "tabular-nums" }}>{p.count}</td>
                          <td style={{ ...TD, textAlign: "right", fontVariantNumeric: "tabular-nums", color: UI.text, whiteSpace: "nowrap" }}>
                            {etb(p.amount ?? 0)}
                          </td>
                        </>
                      )}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <Pager page={page} pageSize={PAGE} total={res.total} onPage={setPage} />
          </div>
        )}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Page
// ---------------------------------------------------------------------------

/**
 * How the gym is doing over a chosen period, split into tabs: an overview,
 * revenue, attendance, members (including who joined and who renewed) and who to
 * follow up with. Every period figure is compared with the same-length period
 * just before it. Admin only.
 */
export default function AnalyticsPage() {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);
  const [tab, setTab] = useState<TabKey>("overview");
  const [range, setRange] = useState<RangeKey>("30d");
  const [customFrom, setCustomFrom] = useState("");
  const [customTo, setCustomTo] = useState("");
  const [data, setData] = useState<AnalyticsDashboard | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const dates = useMemo(() => rangeDates(range, customFrom, customTo), [range, customFrom, customTo]);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    analyticsDashboard(dates.from, dates.to)
      .then((d) => {
        if (cancelled) return;
        setData(d);
        setError(null);
      })
      .catch((e) => !cancelled && setError(String((e as { message?: string })?.message ?? e)))
      .finally(() => !cancelled && setLoading(false));
    return () => {
      cancelled = true;
    };
  }, [dates.from, dates.to]);

  const followUps = data ? data.expiring.length + data.lapsed.length : undefined;

  return (
    <Page gap={18}>
      <PageHeader
        left={
          <SegTabs
            value={tab}
            onChange={setTab}
            tabs={[
              { id: "overview", label: "Overview" },
              { id: "revenue", label: "Revenue" },
              { id: "attendance", label: "Attendance" },
              { id: "members", label: "Members" },
              { id: "follow_up", label: "Follow up", count: followUps },
            ]}
          />
        }
        right={<SegTabs size="sm" value={range} onChange={setRange} tabs={RANGES} />}
      />

      {/* What period the numbers cover, and the custom dates when chosen. */}
      <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap", marginTop: -4 }}>
        <FinanceFromTag />
        <span style={{ fontSize: 12.5, color: C.muted, flex: 1, minWidth: 220 }}>
          {data ? (
            <>
              <strong style={{ color: C.text2 }}>
                {formatDate(data.range.from, calendar)} – {formatDate(data.range.to, calendar)}
              </strong>{" "}
              · changes compared with the {data.range.days} days before
            </>
          ) : (
            "Loading period…"
          )}
          {loading && data && <span style={{ color: C.faint }}> · updating…</span>}
        </span>
        {range === "custom" && (
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <input type="date" className="input" value={customFrom} onChange={(e) => setCustomFrom(e.target.value)} style={{ fontSize: 12.5, padding: "5px 8px", width: 150 }} />
            <span style={{ fontSize: 12, color: C.muted }}>to</span>
            <input type="date" className="input" value={customTo} onChange={(e) => setCustomTo(e.target.value)} style={{ fontSize: 12.5, padding: "5px 8px", width: 150 }} />
          </div>
        )}
      </div>

      {error && <ErrorBanner>{error}</ErrorBanner>}

      {!data ? (
        <div style={{ ...CARD, color: C.muted, fontSize: 13 }}>{loading ? "Loading…" : "No data."}</div>
      ) : (
        <div style={{ display: "grid", gap: 18, opacity: loading ? 0.6 : 1, transition: "opacity 120ms", minWidth: 0 }}>
          {tab === "overview" && <OverviewTab data={data} calendar={calendar} onOpen={setTab} />}

          {tab === "revenue" && (
            <>
              <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))", gap: 12 }}>
                <Kpi label="Revenue" value={etb(data.current.revenue)} now={data.current.revenue} before={data.previous.revenue} />
                <Kpi label="Renewals" value={compact(data.current.renewals)} now={data.current.renewals} before={data.previous.renewals} />
                <Kpi label="Add-on sales" value={compact(data.current.addon_sales)} now={data.current.addon_sales} before={data.previous.addon_sales} />
                <Kpi label="Drop-ins" value={compact(data.current.dropins)} now={data.current.dropins} before={data.previous.dropins} />
              </div>
              <div style={CARD}>
                <ColumnChart points={data.revenue_by_day} from={data.range.from} to={data.range.to} format={etb} label="Revenue" color={C.revenue} calendar={calendar} height={220} />
              </div>
              <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(300px, 1fr))", gap: 12 }}>
                <div style={{ ...CARD, display: "grid", gap: 12, alignContent: "start" }}>
                  <SectionTitle title="By source" sub="paid income only" />
                  <BarList items={data.revenue_by_source} format={etb} empty="No income in this period." color={C.revenue} />
                </div>
                <div style={{ ...CARD, display: "grid", gap: 12, alignContent: "start" }}>
                  <SectionTitle title="By payment method" />
                  <BarList items={data.revenue_by_method} format={etb} empty="No income in this period." color={C.revenue} />
                </div>
              </div>
            </>
          )}

          {tab === "attendance" && (
            <>
              <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))", gap: 12 }}>
                <Kpi label="Check-ins" value={compact(data.current.checkins)} now={data.current.checkins} before={data.previous.checkins} />
                <Kpi label="Drop-ins" value={compact(data.current.dropins)} now={data.current.dropins} before={data.previous.dropins} />
              </div>
              <div style={CARD}>
                <ColumnChart points={data.checkins_by_day} from={data.range.from} to={data.range.to} format={(n) => compact(n)} label="Check-ins" color={C.attendance} calendar={calendar} height={200} />
              </div>
              <div style={{ display: "grid", gridTemplateColumns: "minmax(0, 2fr) minmax(260px, 1fr)", gap: 12 }} className="analytics-split">
                <div style={CARD}>
                  <Heatmap cells={data.heatmap} />
                </div>
                <TopAttendees people={data.top_attendees} />
              </div>
            </>
          )}

          {tab === "members" && (
            <>
              <MemberMovement from={data.range.from} to={data.range.to} data={data} calendar={calendar} />
              <div style={CARD}>
                <ColumnChart points={data.new_members_by_day} from={data.range.from} to={data.range.to} format={(n) => compact(n)} label="New members" color={C.members} calendar={calendar} />
              </div>
              <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(300px, 1fr))", gap: 12 }}>
                <div style={{ ...CARD, display: "grid", gap: 12, alignContent: "start" }}>
                  <SectionTitle title="Active members by plan" sub="right now" />
                  <BarList
                    items={data.plans.slice(0, 8).map((p) => ({ label: p.label, value: p.active, note: `of ${p.total}` }))}
                    format={(n) => compact(n)}
                    empty="No plans in use."
                    color={C.members}
                  />
                </div>
                <div style={{ ...CARD, display: "grid", gap: 12, alignContent: "start" }}>
                  <SectionTitle title="Active add-ons" sub="right now" />
                  <BarList
                    items={data.addons.slice(0, 8).map((a) => ({ label: a.label, value: a.active, note: a.expired > 0 ? `${a.expired} expired` : undefined }))}
                    format={(n) => compact(n)}
                    empty="No add-on subscriptions yet."
                    color={C.members}
                  />
                </div>
              </div>
            </>
          )}

          {tab === "follow_up" && (
            <>
              <div style={{ fontSize: 12.5, color: C.muted }}>Click a name to open the member.</div>
              <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(320px, 1fr))", gap: 12, alignItems: "start" }}>
                <PeopleList
                  title="Expiring this week"
                  sub="Active members whose membership ends in the next 7 days"
                  people={data.expiring}
                  empty="Nobody expires in the next 7 days."
                  calendar={calendar}
                  dateLabel="ends"
                  tone="warn"
                />
                <PeopleList
                  title="Lapsed in this period"
                  sub="Membership ended in the period and they have not renewed"
                  people={data.lapsed}
                  empty="Nobody lapsed in this period."
                  calendar={calendar}
                  dateLabel="ended"
                  tone="bad"
                />
              </div>
            </>
          )}
        </div>
      )}
    </Page>
  );
}

function TopAttendees({ people }: { people: AnalyticsDashboard["top_attendees"] }) {
  const max = Math.max(1, ...people.map((p) => p.count));
  return (
    <div style={{ ...CARD, display: "grid", gap: 10, alignContent: "start" }}>
      <SectionTitle title="Most frequent" sub="check-ins this period" />
      {people.length === 0 ? (
        <div style={{ fontSize: 12.5, color: C.faint }}>No check-ins in this period.</div>
      ) : (
        <div style={{ display: "grid" }}>
          {people.map((p, i) => (
            <button
              key={p.id}
              type="button"
              onClick={() => openMember(p.id)}
              style={{
                display: "grid",
                gridTemplateColumns: "20px minmax(0, 1fr) 60px 28px",
                gap: 8,
                alignItems: "center",
                textAlign: "left",
                background: "transparent",
                border: "none",
                borderTop: i === 0 ? "none" : `1px solid ${C.grid}`,
                padding: "8px 2px",
                cursor: "pointer",
                font: "inherit",
              }}
            >
              <span style={{ fontSize: 11.5, color: C.faint }}>{i + 1}</span>
              <Clip style={{ fontSize: 13, color: C.text, fontWeight: 600 }}>{p.full_name}</Clip>
              <span style={{ height: 6, borderRadius: 3, background: C.surfaceDeep }}>
                <span style={{ display: "block", width: `${(p.count / max) * 100}%`, height: "100%", borderRadius: 3, background: C.attendance }} />
              </span>
              <span style={{ fontSize: 12.5, color: C.text2, fontVariantNumeric: "tabular-nums", textAlign: "right" }}>{p.count}</span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

/** The headline of every area, each card leading to its tab. */
function OverviewTab({
  data,
  calendar,
  onOpen,
}: {
  data: AnalyticsDashboard;
  calendar: { calendar: "gc" | "et" };
  onOpen: (t: TabKey) => void;
}) {
  const cur = data.current;
  const prev = data.previous;
  return (
    <>
      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(190px, 1fr))", gap: 12 }}>
        <Kpi label="Revenue" value={etb(cur.revenue)} now={cur.revenue} before={prev.revenue} onClick={() => onOpen("revenue")} />
        <Kpi label="New members" value={compact(cur.new_members)} now={cur.new_members} before={prev.new_members} onClick={() => onOpen("members")} />
        <Kpi label="Renewals" value={compact(cur.renewals)} now={cur.renewals} before={prev.renewals} onClick={() => onOpen("members")} />
        <Kpi label="Check-ins" value={compact(cur.checkins)} now={cur.checkins} before={prev.checkins} onClick={() => onOpen("attendance")} />
        <Kpi label="Lapsed (not back)" value={compact(cur.lapsed)} now={cur.lapsed} before={prev.lapsed} upIsGood={false} onClick={() => onOpen("follow_up")} />
        <Kpi label="Drop-ins" value={compact(cur.dropins)} now={cur.dropins} before={prev.dropins} onClick={() => onOpen("attendance")} />
      </div>

      <div style={{ display: "grid", gap: 10 }}>
        <SectionTitle title="Right now" sub="current state, not tied to the period" />
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(150px, 1fr))", gap: 12 }}>
          {[
            { label: "Active members", value: data.now.active_members, color: UI.green },
            { label: "Frozen", value: data.now.frozen_members, color: UI.blue },
            { label: "Pending", value: data.now.pending_members, color: UI.amber },
            { label: "Expiring in 7 days", value: data.now.expiring_7d, color: UI.amber, tab: "follow_up" as TabKey },
            { label: "Active add-ons", value: data.now.active_addons, color: UI.violet },
          ].map((s) => (
            <div
              key={s.label}
              onClick={s.tab ? () => onOpen(s.tab!) : undefined}
              style={{ ...CARD, padding: "12px 16px", display: "flex", alignItems: "center", gap: 10, cursor: s.tab ? "pointer" : "default" }}
            >
              <span style={{ width: 8, height: 8, borderRadius: "50%", background: s.color, flexShrink: 0 }} />
              <span style={{ display: "grid", minWidth: 0 }}>
                <span style={{ fontSize: 18, fontWeight: 700, color: C.text }}>{compact(s.value)}</span>
                <Clip style={{ fontSize: 11.5, color: C.muted }}>{s.label}</Clip>
              </span>
            </div>
          ))}
        </div>
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(340px, 1fr))", gap: 12 }}>
        <div style={CARD}>
          <ColumnChart points={data.revenue_by_day} from={data.range.from} to={data.range.to} format={etb} label="Revenue" color={C.revenue} calendar={calendar} height={150} />
        </div>
        <div style={CARD}>
          <ColumnChart points={data.checkins_by_day} from={data.range.from} to={data.range.to} format={(n) => compact(n)} label="Check-ins" color={C.attendance} calendar={calendar} height={150} />
        </div>
      </div>
    </>
  );
}

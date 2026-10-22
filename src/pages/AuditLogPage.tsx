import { useCallback, useEffect, useMemo, useState } from "react";
import { auditLogFacets, auditLogList, type AuditEntryDto, type AuditFacets } from "../api/tauri";
import { useAuth } from "../AuthContext";
import {
  Badge,
  CARD,
  CardGrid,
  Chip,
  EmptyState,
  ErrorBanner,
  Page,
  PageHeader,
  Pager,
  SearchInput,
  SegTabs,
  SummaryCard,
  Toolbar,
  UI,
} from "../components/ui/PageKit";

const PAGE_SIZE = 50;

const MUTED: React.CSSProperties = { fontSize: 11.5, color: UI.muted };

const AREA_LABEL: Record<string, string> = {
  finance: "Finance",
  member: "Members",
  staff: "Staff",
  service: "Plans",
  settings: "Settings",
  sms: "SMS",
  drop_in: "Drop-ins",
  addon: "Add-ons",
  user: "Accounts",
  device: "Door",
  discount: "Discounts",
  group: "Groups",
};

/**
 * Colour per kind of action. Green adds, blue changes, amber changes state,
 * red removes or fails, violet sends, grey is sign-in noise.
 */
const ACTION_STYLE: Record<string, { label: string; color: string }> = {
  create: { label: "Created", color: UI.green },
  update: { label: "Changed", color: UI.blue },
  status_change: { label: "Status", color: UI.amber },
  delete: { label: "Deleted", color: UI.red },
  send: { label: "Sent", color: UI.violet },
  renew: { label: "Renewed", color: UI.green },
  freeze: { label: "Froze", color: "var(--c-93c5fd)" },
  unfreeze: { label: "Unfroze", color: "var(--c-93c5fd)" },
  login: { label: "Sign-in", color: UI.muted },
  logout: { label: "Sign-out", color: UI.faint },
  login_failed: { label: "Failed sign-in", color: UI.red },
  unlock: { label: "Gate", color: UI.text2 },
};

function actionStyle(action: string) {
  return ACTION_STYLE[action] ?? { label: action.replace(/_/g, " "), color: UI.muted };
}

type Range = "today" | "7d" | "30d" | "custom";

/** SQLite timestamps are UTC without a zone marker. */
function parseWhen(raw: string): Date {
  return new Date(raw.includes("T") ? raw : raw.replace(" ", "T") + "Z");
}

function ymd(d: Date): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function dayHeading(d: Date): string {
  const today = new Date();
  const yesterday = new Date(Date.now() - 86400000);
  if (ymd(d) === ymd(today)) return "Today";
  if (ymd(d) === ymd(yesterday)) return "Yesterday";
  return d.toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" });
}

function initials(name: string | null): string {
  if (!name) return "?";
  return (
    name
      .replace(/[^a-z0-9]/gi, " ")
      .trim()
      .split(/\s+/)
      .map((p) => p[0])
      .join("")
      .slice(0, 2)
      .toUpperCase() || "?"
  );
}

/** The changed-fields JSON as a small before/after table. */
function ChangeTable({ detail }: { detail: string }) {
  let parsed: Record<string, { from: unknown; to: unknown }>;
  try {
    parsed = JSON.parse(detail);
  } catch {
    return <div style={{ ...MUTED, fontFamily: "monospace", wordBreak: "break-word" }}>{detail}</div>;
  }
  const rows = Object.entries(parsed);
  if (rows.length === 0) return null;
  const show = (v: unknown) => (v === null || v === undefined || v === "" ? "—" : typeof v === "object" ? JSON.stringify(v) : String(v));
  return (
    <div style={{ background: UI.surfaceDeep, border: `1px solid ${UI.border}`, borderRadius: 8, overflow: "hidden" }}>
      <table style={{ width: "100%", borderCollapse: "collapse", fontSize: 12, tableLayout: "fixed" }}>
        <colgroup>
          <col style={{ width: "26%" }} />
          <col style={{ width: "37%" }} />
          <col style={{ width: "37%" }} />
        </colgroup>
        <thead>
          <tr>
            {["Field", "Before", "After"].map((h) => (
              <th key={h} style={{ ...MUTED, textAlign: "left", padding: "7px 12px", fontWeight: 600, borderBottom: `1px solid ${UI.border}` }}>
                {h}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map(([field, change]) => (
            <tr key={field}>
              <td style={{ padding: "6px 12px", color: UI.text3, textTransform: "capitalize", verticalAlign: "top", wordBreak: "break-word" }}>
                {field.replace(/_/g, " ")}
              </td>
              <td style={{ padding: "6px 12px", color: "var(--c-fca5a5)", verticalAlign: "top", wordBreak: "break-word", textDecoration: "line-through", textDecorationColor: "rgba(var(--rgb-red-soft), 0.4)" }}>
                {show(change?.from)}
              </td>
              <td style={{ padding: "6px 12px", color: "var(--c-86efac)", verticalAlign: "top", wordBreak: "break-word" }}>{show(change?.to)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** One log line: time, who, what, and the change table when opened. */
function EntryRow({ e, first, open, onToggle }: { e: AuditEntryDto; first: boolean; open: boolean; onToggle: () => void }) {
  const st = actionStyle(e.action);
  const hasDetail = !!e.detail;
  return (
    <div
      className="kit-row"
      style={{
        borderTop: first ? "none" : `1px solid ${UI.rowBorder}`,
        padding: "11px 16px",
        display: "grid",
        gap: 10,
        cursor: hasDetail ? "pointer" : "default",
        background: open ? "rgba(var(--rgb-ov), 0.02)" : undefined,
      }}
      onClick={hasDetail ? onToggle : undefined}
    >
      <div style={{ display: "grid", gridTemplateColumns: "50px 30px minmax(0, 1fr) auto", gap: 12, alignItems: "center" }}>
        <span style={{ fontSize: 12, color: UI.faint, fontVariantNumeric: "tabular-nums" }}>
          {parseWhen(e.created_at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}
        </span>
        <span
          title={e.actor_username ?? "No one signed in"}
          style={{
            width: 30,
            height: 30,
            borderRadius: "50%",
            display: "grid",
            placeItems: "center",
            fontSize: 10.5,
            fontWeight: 700,
            color: e.actor_username ? UI.text : UI.muted,
            background: e.actor_username ? `color-mix(in srgb, ${st.color} 15%, transparent)` : UI.border,
            border: `1px solid ${e.actor_username ? `color-mix(in srgb, ${st.color} 33%, transparent)` : UI.border}`,
          }}
        >
          {initials(e.actor_username)}
        </span>
        <div style={{ display: "grid", gap: 2, minWidth: 0 }}>
          <span
            title={e.summary}
            style={{
              fontSize: 13.5,
              color: UI.text,
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: open ? "normal" : "nowrap",
              wordBreak: open ? "break-word" : undefined,
            }}
          >
            {e.summary}
          </span>
          <span style={{ ...MUTED, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
            <strong style={{ color: UI.text3, fontWeight: 600 }}>{e.actor_username ?? "No one signed in"}</strong>
            {e.actor_role ? ` · ${e.actor_role}` : ""}
            {" · "}
            {AREA_LABEL[e.area] ?? e.area}
          </span>
        </div>
        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <Badge color={st.color}>{st.label}</Badge>
          {hasDetail && (
            <span style={{ fontSize: 12, color: UI.faint, width: 12, textAlign: "center" }} aria-hidden>
              {open ? "▾" : "▸"}
            </span>
          )}
        </div>
      </div>
      {open && e.detail && (
        <div style={{ marginLeft: 104 }} onClick={(ev) => ev.stopPropagation()}>
          <ChangeTable detail={e.detail} />
        </div>
      )}
    </div>
  );
}

/**
 * Who changed what, and when.
 *
 * Admin only, enforced by the backend rather than by hiding the route. Entries are
 * kept for 30 days. Filters combine; each shows how many entries it holds.
 */
export default function AuditLogPage() {
  const { isManager } = useAuth();
  const [entries, setEntries] = useState<AuditEntryDto[]>([]);
  const [total, setTotal] = useState(0);
  const [facets, setFacets] = useState<AuditFacets | null>(null);
  const [area, setArea] = useState<string>("all");
  const [action, setAction] = useState<string>("all");
  const [actor, setActor] = useState<number | "all">("all");
  const [range, setRange] = useState<Range>("30d");
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [search, setSearch] = useState("");
  const [debounced, setDebounced] = useState("");
  const [page, setPage] = useState(1);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [expanded, setExpanded] = useState<Set<number>>(new Set());

  useEffect(() => {
    const t = window.setTimeout(() => setDebounced(search.trim()), 250);
    return () => window.clearTimeout(t);
  }, [search]);

  const dates = useMemo(() => {
    const today = ymd(new Date());
    if (range === "today") return { from: today, to: today };
    if (range === "7d") return { from: ymd(new Date(Date.now() - 6 * 86400000)), to: today };
    if (range === "custom") return { from: from || undefined, to: to || undefined };
    return { from: undefined, to: undefined };
  }, [range, from, to]);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const res = await auditLogList({
        area: area === "all" ? undefined : area,
        action: action === "all" ? undefined : action,
        actorUserId: actor === "all" ? undefined : actor,
        search: debounced || undefined,
        from: dates.from,
        to: dates.to,
        limit: PAGE_SIZE,
        offset: (page - 1) * PAGE_SIZE,
      });
      setEntries(res.entries);
      setTotal(res.total);
      setError(null);
    } catch (e) {
      setError(String((e as { message?: string })?.message ?? e));
      setEntries([]);
    } finally {
      setLoading(false);
    }
  }, [area, action, actor, debounced, dates, page]);

  useEffect(() => {
    if (isManager) load();
  }, [load, isManager]);

  useEffect(() => {
    setPage(1);
  }, [area, action, actor, debounced, dates]);

  const loadFacets = useCallback(() => {
    if (isManager) auditLogFacets().then(setFacets).catch(() => {});
  }, [isManager]);

  useEffect(loadFacets, [loadFacets]);

  // Entries grouped by calendar day, in order.
  const groups = useMemo(() => {
    const out: Array<{ day: string; items: AuditEntryDto[] }> = [];
    for (const e of entries) {
      const day = dayHeading(parseWhen(e.created_at));
      if (out.length === 0 || out[out.length - 1].day !== day) out.push({ day, items: [] });
      out[out.length - 1].items.push(e);
    }
    return out;
  }, [entries]);

  if (!isManager) {
    return (
      <Page>
        <div style={{ ...CARD, padding: 20, color: UI.amber, fontSize: 13, lineHeight: 1.6 }}>The activity log is available to manager accounts only.</div>
      </Page>
    );
  }

  const count = (a: string) => facets?.actions.find((x) => x.action === a)?.count ?? 0;
  const facetTotal = facets?.actions.reduce((s, a) => s + a.count, 0) ?? 0;
  const anyFilter = area !== "all" || action !== "all" || actor !== "all" || debounced !== "" || range !== "30d";
  const toggleAction = (a: string) => setAction(action === a ? "all" : a);

  return (
    <Page>
      <PageHeader
        left={
          <SegTabs
            value={range}
            onChange={setRange}
            tabs={[
              { id: "today", label: "Today" },
              { id: "7d", label: "Last 7 days" },
              { id: "30d", label: "Last 30 days" },
              { id: "custom", label: "Custom" },
            ]}
          />
        }
        right={
          <>
            <span style={{ fontSize: 12.5, color: UI.muted }}>
              <strong style={{ color: UI.text2 }}>{total.toLocaleString()}</strong> entr{total === 1 ? "y" : "ies"}
            </span>
            <button
              type="button"
              className="button ghost"
              onClick={() => {
                load();
                loadFacets();
              }}
              style={{ fontSize: 13, padding: "8px 14px" }}
            >
              Refresh
            </button>
          </>
        }
      />

      <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap", marginTop: -6 }}>
        <span style={{ fontSize: 12.5, color: UI.muted, flex: 1, minWidth: 240 }}>
          Every change, with the account that made it. Entries are kept for 30 days.
        </span>
        {range === "custom" && (
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <input type="date" className="input" value={from} onChange={(e) => setFrom(e.target.value)} style={{ fontSize: 12.5, padding: "5px 8px", width: 150 }} />
            <span style={MUTED}>to</span>
            <input type="date" className="input" value={to} onChange={(e) => setTo(e.target.value)} style={{ fontSize: 12.5, padding: "5px 8px", width: 150 }} />
          </div>
        )}
      </div>

      {/* Last-30-day counts; the kinds that need attention filter on click. */}
      <CardGrid min={170}>
        <SummaryCard label="All activity" value={facetTotal.toLocaleString()} active={action === "all"} onClick={() => setAction("all")} sub="last 30 days" />
        <SummaryCard label="Changes" value={count("update")} active={action === "update"} onClick={() => toggleAction("update")} />
        <SummaryCard label="Created" value={count("create")} active={action === "create"} onClick={() => toggleAction("create")} />
        <SummaryCard label="Deleted" value={count("delete")} active={action === "delete"} onClick={() => toggleAction("delete")} />
        <SummaryCard label="Failed sign-ins" value={count("login_failed")} active={action === "login_failed"} onClick={() => toggleAction("login_failed")} />
      </CardGrid>

      <Toolbar>
        <SearchInput value={search} onChange={setSearch} placeholder="Search what happened, a name, a value…" maxWidth={340} />
        <select
          className="select"
          value={actor}
          onChange={(e) => setActor(e.target.value === "all" ? "all" : Number(e.target.value))}
          style={{ fontSize: 13, width: "auto", minWidth: 160, maxWidth: 240 }}
        >
          <option value="all">Everyone</option>
          {(facets?.actors ?? []).map((a) => (
            <option key={a.user_id} value={a.user_id}>
              {a.username}
              {a.role ? ` (${a.role})` : ""} · {a.count}
            </option>
          ))}
        </select>
        <select className="select" value={action} onChange={(e) => setAction(e.target.value)} style={{ fontSize: 13, width: "auto", minWidth: 150, maxWidth: 220 }}>
          <option value="all">Any action</option>
          {(facets?.actions ?? []).map((a) => (
            <option key={a.action} value={a.action}>
              {actionStyle(a.action).label} · {a.count}
            </option>
          ))}
        </select>
        {anyFilter && (
          <button
            type="button"
            onClick={() => {
              setArea("all");
              setAction("all");
              setActor("all");
              setSearch("");
              setRange("30d");
            }}
            style={{ marginLeft: "auto", background: "none", border: "none", color: UI.muted, fontSize: 12, cursor: "pointer", textDecoration: "underline" }}
          >
            Clear filters
          </button>
        )}
        <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center", width: "100%", paddingTop: 10, borderTop: `1px solid ${UI.rowBorder}` }}>
          <span style={{ ...MUTED, marginRight: 4 }}>Area</span>
          <Chip on={area === "all"} label="All" onClick={() => setArea("all")} />
          {(facets?.areas ?? []).map((a) => (
            <Chip key={a.area} on={area === a.area} label={AREA_LABEL[a.area] ?? a.area} count={a.count} onClick={() => setArea(area === a.area ? "all" : a.area)} />
          ))}
        </div>
      </Toolbar>

      {error && <ErrorBanner>{error}</ErrorBanner>}

      {loading && entries.length === 0 ? (
        <div style={{ ...CARD, padding: 24, color: UI.muted, fontSize: 13 }}>Loading…</div>
      ) : entries.length === 0 ? (
        <div style={CARD}>
          <EmptyState title="Nothing recorded for these filters." sub={anyFilter ? "Try a wider date range or clear the filters." : undefined} />
        </div>
      ) : (
        <div style={{ ...CARD, overflow: "hidden", opacity: loading ? 0.6 : 1, transition: "opacity 120ms" }}>
          {groups.map((g, gi) => (
            <div key={`${g.day}-${gi}`}>
              <div
                style={{
                  padding: "8px 16px",
                  background: UI.surfaceDeep,
                  borderTop: gi === 0 ? "none" : `1px solid ${UI.border}`,
                  borderBottom: `1px solid ${UI.border}`,
                  display: "flex",
                  alignItems: "center",
                  gap: 8,
                }}
              >
                <span style={{ fontSize: 11.5, fontWeight: 700, color: UI.text3, textTransform: "uppercase", letterSpacing: "0.06em" }}>{g.day}</span>
                <span style={{ fontSize: 11.5, color: UI.faint }}>{g.items.length}</span>
              </div>
              {g.items.map((e, i) => (
                <EntryRow
                  key={e.id}
                  e={e}
                  first={i === 0}
                  open={expanded.has(e.id)}
                  onToggle={() =>
                    setExpanded((prev) => {
                      const next = new Set(prev);
                      if (next.has(e.id)) next.delete(e.id);
                      else next.add(e.id);
                      return next;
                    })
                  }
                />
              ))}
            </div>
          ))}
          <div style={{ borderTop: `1px solid ${UI.border}` }}>
            <Pager page={page} pageSize={PAGE_SIZE} total={total} onPage={setPage} />
          </div>
        </div>
      )}
    </Page>
  );
}

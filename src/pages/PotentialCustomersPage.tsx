import { useAuth } from "../AuthContext";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  potentialCustomerCounts,
  potentialCustomerDelete,
  potentialCustomerFetch,
  potentialCustomerList,
  potentialCustomerSetStatus,
  serviceList,
  type LeadCounts,
  type LeadFilter,
  type MemberDto,
  type PotentialCustomerDto,
  type ServiceDto,
} from "../api/tauri";
import { formatDate } from "../utils/date";
import { RANGE_PRESETS } from "../utils/dateRange";
import ProspectFilterModal, {
  EMPTY_PROSPECT_FILTER,
  prospectFilterCount,
  toLeadFilter,
  type ProspectFilter,
} from "../components/ProspectFilterModal";
import { useCalendar } from "../CalendarContext";
import ConfirmModal from "../components/ConfirmModal";
import MemberModal from "../components/MemberModal";
import ProspectModal from "../components/ProspectModal";
import ProspectSmsModal, { type ProspectSmsTarget } from "../components/ProspectSmsModal";
import { prospectBatchSummary } from "../utils/prospectSms";
import {
  Badge,
  CardGrid,
  Clip,
  EmptyState,
  Page,
  PageHeader,
  Pager,
  SearchInput,
  SegTabs,
  SummaryCard,
  TableCard,
  TD,
  TH,
  Toolbar,
  UI,
} from "../components/ui/PageKit";

type StatusFilter = "pending" | "all" | "converted" | "ignored";

const PAGE_SIZE = 20;

const STATUS: Record<string, { label: string; tone: "warn" | "good" | "neutral" }> = {
  pending: { label: "Waiting", tone: "warn" },
  converted: { label: "Joined", tone: "good" },
  ignored: { label: "Not interested", tone: "neutral" },
};

function openMember(id: number) {
  window.dispatchEvent(new CustomEvent("app:navigate", { detail: { route: "member_detail", id } }));
}

/** "Today", "3 days ago", then the date. */
function ago(iso: string, calendar: { calendar: "gc" | "et" }): string {
  const d = new Date(iso);
  const days = Math.floor((Date.now() - d.getTime()) / 86400000);
  if (days <= 0) return "Today";
  if (days === 1) return "Yesterday";
  if (days < 7) return `${days} days ago`;
  return formatDate(d, calendar);
}

/** Whole days since they were added. */
function daysSince(iso: string): number {
  return Math.max(0, Math.floor((Date.now() - new Date(iso).getTime()) / 86400000));
}

/** Row actions beyond Convert, in a small menu. */
function RowMenu({
  p,
  onEdit,
  onStatus,
  onDelete,
  onSms,
}: {
  p: PotentialCustomerDto;
  onEdit: () => void;
  onStatus: (s: "pending" | "ignored") => void;
  onDelete: () => void;
  onSms?: () => void;
}) {
  const canDelete = useAuth().can("prospects.delete");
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

  const item = (text: string, fn: () => void, danger?: boolean) => (
    <button
      type="button"
      onClick={(e) => {
        e.stopPropagation();
        setOpen(false);
        fn();
      }}
      style={{
        display: "block",
        width: "100%",
        textAlign: "left",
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
      {text}
    </button>
  );

  return (
    <div ref={ref} style={{ position: "relative" }} onClick={(e) => e.stopPropagation()}>
      <button
        type="button"
        className="button ghost"
        aria-label="More actions"
        onClick={() => setOpen((v) => !v)}
        style={{ padding: "5px 10px", fontSize: 14, lineHeight: 1 }}
      >
        ⋯
      </button>
      {open && (
        <div
          style={{
            position: "absolute",
            right: 0,
            top: "calc(100% + 4px)",
            width: 190,
            background: "var(--c-18181c)",
            border: `1px solid ${UI.border}`,
            borderRadius: 10,
            padding: 6,
            boxShadow: "0 12px 32px rgba(var(--rgb-shade), calc(0.5 * var(--shade-k)))",
            zIndex: 30,
          }}
        >
          {p.status !== "converted" && onSms && item("Send SMS", onSms)}
          {p.status !== "converted" && item("Edit details", onEdit)}
          {p.status === "pending" && item("Mark not interested", () => onStatus("ignored"))}
          {p.status === "ignored" && item("Move back to waiting", () => onStatus("pending"))}
          {p.status === "converted" && p.converted_to_member_id != null && item("Open member", () => openMember(p.converted_to_member_id!))}
          {canDelete && <div style={{ height: 1, background: UI.border, margin: "4px 6px" }} />}
          {canDelete && item("Delete", onDelete, true)}
        </div>
      )}
    </div>
  );
}

/**
 * Prospects: people who showed interest but have not joined. They arrive from the
 * website (fetched from the cloud) or are added at the desk, and convert into
 * members through the usual member form with their details filled in.
 */
export default function PotentialCustomersPage() {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);

  const [items, setItems] = useState<PotentialCustomerDto[]>([]);
  const [counts, setCounts] = useState<LeadCounts | null>(null);
  const [services, setServices] = useState<ServiceDto[]>([]);
  const [loading, setLoading] = useState(false);
  const [fetching, setFetching] = useState(false);
  const [status, setStatus] = useState<StatusFilter>("pending");
  const [search, setSearch] = useState("");
  const [q, setQ] = useState("");
  const [page, setPage] = useState(1);
  // Filters beyond status and search, set in the Filters dialog.
  const [filter, setFilter] = useState<ProspectFilter>(EMPTY_PROSPECT_FILTER);
  const [showFilters, setShowFilters] = useState(false);

  const [editing, setEditing] = useState<PotentialCustomerDto | null>(null);
  const [adding, setAdding] = useState(false);
  const [converting, setConverting] = useState<PotentialCustomerDto | null>(null);
  const [toDelete, setToDelete] = useState<PotentialCustomerDto | null>(null);
  const [feedback, setFeedback] = useState<{ type: "success" | "error"; text: string; memberId?: number } | null>(null);
  // SMS: one prospect needs sms.send, several (ticked rows) need sms.bulk; the backend checks too.
  const { can } = useAuth();
  const canSms = can("sms.send");
  const canBulkSms = can("sms.bulk");
  const [selected, setSelected] = useState<Map<number, PotentialCustomerDto>>(new Map());
  const [smsTargets, setSmsTargets] = useState<ProspectSmsTarget[] | null>(null);

  const toTarget = (p: PotentialCustomerDto): ProspectSmsTarget => ({
    id: p.id,
    name: p.full_name,
    phone: p.phone_number,
    days: daysSince(p.registered_at),
    service: serviceName(p.service_id)?.name ?? null,
    smsCount: p.sms_count ?? 0,
    lastSmsAt: p.last_sms_at ?? null,
  });

  const toggleSelected = (p: PotentialCustomerDto) =>
    setSelected((prev) => {
      const next = new Map(prev);
      if (next.has(p.id)) next.delete(p.id);
      else next.set(p.id, p);
      return next;
    });
  const selectable = (p: PotentialCustomerDto) => p.status !== "converted";

  useEffect(() => {
    const t = window.setTimeout(() => setQ(search.trim()), 250);
    return () => window.clearTimeout(t);
  }, [search]);

  const leadFilter = useMemo(() => toLeadFilter(filter, mode as "gc" | "et"), [filter, mode]);
  const filtersOn = prospectFilterCount(filter) > 0;

  useEffect(() => setPage(1), [status, q, leadFilter]);

  useEffect(() => {
    serviceList()
      .then(setServices)
      .catch(() => setServices([]));
  }, []);

  const serviceName = useMemo(() => {
    const m = new Map(services.map((s) => [s.id, s]));
    return (id?: number | null) => (id != null ? m.get(id) : undefined);
  }, [services]);

  const fetchList = useCallback(async () => {
    setLoading(true);
    const query: LeadFilter = {
      ...leadFilter,
      status: status === "all" ? undefined : status,
      search: q || undefined,
    };
    try {
      const [res, c] = await Promise.all([
        potentialCustomerList({ ...query, limit: PAGE_SIZE, offset: (page - 1) * PAGE_SIZE }),
        potentialCustomerCounts(query),
      ]);
      setItems(res);
      setCounts(c);
    } catch (e: any) {
      setFeedback({ type: "error", text: e?.message || "Could not load prospects" });
    } finally {
      setLoading(false);
    }
  }, [status, q, page, leadFilter]);

  useEffect(() => {
    fetchList();
  }, [fetchList]);

  const handleFetchFromCloud = async () => {
    setFetching(true);
    setFeedback(null);
    try {
      const count = await potentialCustomerFetch();
      setFeedback({
        type: "success",
        text: count === 0 ? "Website is up to date — no new prospects." : `Synced ${count} prospect${count === 1 ? "" : "s"} from the website.`,
      });
      fetchList();
    } catch (error: any) {
      const msg = String(error?.message || error);
      setFeedback({
        type: "error",
        text: msg.includes("Sync is disabled")
          ? "Cloud sync is turned off. Turn it on in Settings to receive prospects from the website, or add them here."
          : `Could not sync from the website: ${msg}`,
      });
    } finally {
      setFetching(false);
    }
  };

  const setProspectStatus = async (p: PotentialCustomerDto, s: "pending" | "ignored") => {
    try {
      await potentialCustomerSetStatus(p.id, s);
      setFeedback({ type: "success", text: s === "ignored" ? `${p.full_name} marked as not interested.` : `${p.full_name} is back on the waiting list.` });
      fetchList();
    } catch (e: any) {
      setFeedback({ type: "error", text: e?.message || "Could not update the prospect" });
    }
  };

  const handleDeleteConfirm = async () => {
    if (!toDelete) return;
    try {
      await potentialCustomerDelete(toDelete.id);
      setToDelete(null);
      fetchList();
    } catch (e: any) {
      setFeedback({ type: "error", text: `Could not delete: ${e?.message || e}` });
    }
  };

  const convRate = counts && counts.all > 0 ? Math.round((counts.converted / counts.all) * 100) : 0;

  return (
    <Page>
      <PageHeader
        left={
          <SegTabs
            value={status}
            onChange={setStatus}
            tabs={[
              { id: "pending", label: "Waiting", count: counts?.pending },
              { id: "converted", label: "Joined", count: counts?.converted },
              { id: "ignored", label: "Not interested", count: counts?.ignored },
              { id: "all", label: "All", count: counts?.all },
            ]}
          />
        }
        right={
          <>
            <button type="button" className="button ghost" onClick={handleFetchFromCloud} disabled={fetching} style={{ fontSize: 13, padding: "8px 14px" }}>
              {fetching ? "Syncing…" : "Sync from website"}
            </button>
            <button type="button" className="button" onClick={() => setAdding(true)} style={{ fontSize: 13, padding: "8px 16px", fontWeight: 600 }}>
              + Add Prospect
            </button>
          </>
        }
      />

      {feedback && (
        <div
          style={{
            background: feedback.type === "success" ? "rgba(var(--rgb-green), 0.1)" : "rgba(239, 68, 68, 0.1)",
            border: `1px solid ${feedback.type === "success" ? "rgba(var(--rgb-green), 0.35)" : "rgba(239, 68, 68, 0.35)"}`,
            borderRadius: 8,
            padding: "10px 14px",
            color: feedback.type === "success" ? UI.green : "var(--c-fca5a5)",
            fontSize: 13,
            display: "flex",
            alignItems: "center",
            gap: 12,
            flexWrap: "wrap",
          }}
        >
          <span style={{ flex: 1, minWidth: 200 }}>{feedback.text}</span>
          {feedback.memberId != null && (
            <button type="button" className="button" onClick={() => openMember(feedback.memberId!)} style={{ fontSize: 12, padding: "5px 12px" }}>
              Open member
            </button>
          )}
          <button type="button" className="button ghost" onClick={() => setFeedback(null)} style={{ fontSize: 11, padding: "3px 8px" }}>
            ✕
          </button>
        </div>
      )}

      <CardGrid min={180}>
        <SummaryCard label="Waiting to join" value={counts?.pending ?? "—"} active={status === "pending"} onClick={() => setStatus("pending")} />
        <SummaryCard label="New this week" value={counts?.this_week ?? "—"} sub="from the website and the desk" />
        <SummaryCard
          label="Joined"
          value={counts?.converted ?? "—"}
          active={status === "converted"}
          onClick={() => setStatus("converted")}
          sub={counts && counts.all > 0 ? `${convRate}% of all prospects` : undefined}
        />
        <SummaryCard label="Added at the desk" value={counts?.local ?? "—"} sub={counts ? `${counts.all - counts.local} from the website` : undefined} />
      </CardGrid>

      <Toolbar>
        <SearchInput value={search} onChange={setSearch} placeholder="Search name, phone or email…" />
        {/* One Filters button for dates, plans and source together, like the members page. */}
        <button
          type="button"
          className="button ghost"
          onClick={() => setShowFilters(true)}
          style={{
            display: "flex",
            alignItems: "center",
            gap: 7,
            fontSize: 12,
            padding: "7px 12px",
            borderColor: filtersOn ? "rgba(var(--rgb-silver), 0.45)" : undefined,
          }}
        >
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
            <path d="M3 5h18" />
            <path d="M6 12h12" />
            <path d="M10 19h4" />
          </svg>
          Filters
          {filtersOn && (
            <span
              style={{
                minWidth: 18,
                height: 18,
                borderRadius: 9,
                background: "var(--c-e2e8f0)",
                color: "var(--c-09090b)",
                fontSize: 11,
                fontWeight: 700,
                display: "inline-grid",
                placeItems: "center",
                padding: "0 5px",
              }}
            >
              {prospectFilterCount(filter)}
            </span>
          )}
        </button>
        <span style={{ fontSize: 12.5, color: UI.muted, marginLeft: "auto" }}>
          {counts ? `${counts.matching.toLocaleString()} prospect${counts.matching === 1 ? "" : "s"}` : ""}
        </span>
        {canBulkSms && selected.size > 0 && (
          <>
            <button type="button" className="button ghost" onClick={() => setSelected(new Map())} style={{ fontSize: 12, padding: "7px 12px" }}>
              Clear ({selected.size})
            </button>
            <button
              type="button"
              className="button"
              onClick={() => setSmsTargets([...selected.values()].map(toTarget))}
              style={{ fontSize: 12, padding: "7px 14px", fontWeight: 600 }}
            >
              Send SMS to {selected.size}
            </button>
          </>
        )}
      </Toolbar>

      {filtersOn && (
        <ActiveProspectFilters
          filter={filter}
          services={services}
          onChange={setFilter}
          customLabel={
            filter.range === "custom"
              ? [filter.custom_from || "…", filter.custom_to || "…"].join(" → ")
              : undefined
          }
        />
      )}

      {showFilters && (
        <ProspectFilterModal
          initial={filter}
          services={services}
          calendar={mode as "gc" | "et"}
          base={{ status: status === "all" ? undefined : status, search: q || undefined }}
          onClose={() => setShowFilters(false)}
          onApply={(f) => {
            setFilter(f);
            setShowFilters(false);
          }}
        />
      )}

      <div style={{ opacity: loading && items.length > 0 ? 0.6 : 1, transition: "opacity 120ms" }}>
        <TableCard minWidth={820} fixed>
          <colgroup>
            {canBulkSms && <col style={{ width: 40 }} />}
            <col style={{ width: "25%" }} />
            <col style={{ width: "15%" }} />
            <col style={{ width: "19%" }} />
            <col style={{ width: "10%" }} />
            <col style={{ width: "11%" }} />
            <col style={{ width: "10%" }} />
            <col style={{ width: 200 }} />
          </colgroup>
          <thead>
            <tr>
              {canBulkSms && (
                <th style={{ ...TH, paddingRight: 0 }}>
                  <input
                    type="checkbox"
                    aria-label="Select all on this page"
                    checked={items.some(selectable) && items.filter(selectable).every((p) => selected.has(p.id))}
                    onChange={(e) =>
                      setSelected((prev) => {
                        const next = new Map(prev);
                        items.filter(selectable).forEach((p) => (e.target.checked ? next.set(p.id, p) : next.delete(p.id)));
                        return next;
                      })
                    }
                    style={{ accentColor: "var(--c-ffffff)", cursor: "pointer" }}
                  />
                </th>
              )}
              <th style={TH}>Prospect</th>
              <th style={TH}>Phone</th>
              <th style={TH}>Interested in</th>
              <th style={TH}>Source</th>
              <th style={TH}>Added</th>
              <th style={TH}>Status</th>
              <th style={{ ...TH, textAlign: "right" }}>Actions</th>
            </tr>
          </thead>
          <tbody>
            {loading && items.length === 0 ? (
              <tr>
                <td colSpan={canBulkSms ? 8 : 7} style={{ ...TD, padding: 36, textAlign: "center", color: UI.muted }}>
                  Loading prospects…
                </td>
              </tr>
            ) : items.length === 0 ? (
              <tr>
                <td colSpan={canBulkSms ? 8 : 7} style={{ ...TD, borderBottom: "none" }}>
                  <EmptyState
                    title={q || filtersOn ? "No prospects match these filters." : status === "pending" ? "Nobody is waiting to join." : "No prospects here yet."}
                    sub={q ? undefined : "Add someone who asked about joining, or sync the website's sign-ups."}
                    action={
                      !q && (
                        <button type="button" className="button" onClick={() => setAdding(true)} style={{ fontSize: 13 }}>
                          + Add Prospect
                        </button>
                      )
                    }
                  />
                </td>
              </tr>
            ) : (
              items.map((p) => {
                const plan = serviceName(p.service_id);
                const st = STATUS[p.status] ?? { label: p.status, tone: "neutral" as const };
                const canConvert = p.status !== "converted";
                return (
                  <tr
                    key={p.id}
                    className="kit-row"
                    onClick={() => (canConvert ? setEditing(p) : p.converted_to_member_id != null && openMember(p.converted_to_member_id))}
                    style={{ cursor: "pointer" }}
                  >
                    {canBulkSms && (
                      <td style={{ ...TD, paddingRight: 0 }} onClick={(e) => e.stopPropagation()}>
                        {selectable(p) && (
                          <input
                            type="checkbox"
                            aria-label={`Select ${p.full_name}`}
                            checked={selected.has(p.id)}
                            onChange={() => toggleSelected(p)}
                            style={{ accentColor: "var(--c-ffffff)", cursor: "pointer" }}
                          />
                        )}
                      </td>
                    )}
                    <td style={TD}>
                      <Clip style={{ color: UI.text, fontWeight: 600, fontSize: 13.5 }}>{p.full_name}</Clip>
                      <Clip style={{ fontSize: 11.5, color: UI.faint }} title={[p.email, p.notes].filter(Boolean).join(" · ")}>
                        {p.notes || p.email || (p.objective ? `Goal: ${p.objective}` : "—")}
                      </Clip>
                    </td>
                    <td style={{ ...TD, fontFamily: "monospace", fontSize: 12.5, whiteSpace: "nowrap" }}>{p.phone_number}</td>
                    <td style={TD}>
                      {plan ? (
                        <span style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0 }}>
                          <span style={{ width: 8, height: 8, borderRadius: "50%", background: plan.color || UI.faint, flexShrink: 0 }} />
                          <Clip>{plan.name}</Clip>
                        </span>
                      ) : (
                        <span style={{ color: UI.faint }}>Not decided</span>
                      )}
                    </td>
                    <td style={TD}>
                      <Badge color={p.source === "local" ? UI.violet : UI.blue}>{p.source === "local" ? "Desk" : "Website"}</Badge>
                    </td>
                    <td style={{ ...TD, whiteSpace: "nowrap", color: UI.muted }} title={formatDate(p.registered_at, calendar)}>
                      {ago(p.registered_at, calendar)}
                    </td>
                    <td style={TD}>
                      <Badge tone={st.tone}>{st.label}</Badge>
                      {(p.sms_count ?? 0) > 0 && p.last_sms_at && (
                        <div
                          style={{ fontSize: 11, color: UI.faint, marginTop: 4, whiteSpace: "nowrap" }}
                          title={`${p.sms_count} SMS sent; last on ${formatDate(p.last_sms_at, calendar)}`}
                        >
                          Texted {p.sms_count}× · {ago(p.last_sms_at, calendar).toLowerCase()}
                        </div>
                      )}
                    </td>
                    <td style={{ ...TD, textAlign: "right" }}>
                      <div style={{ display: "inline-flex", gap: 6, alignItems: "center" }}>
                        {canConvert ? (
                          <button
                            type="button"
                            className="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              setConverting(p);
                            }}
                            style={{ fontSize: 12, padding: "5px 12px" }}
                          >
                            Convert
                          </button>
                        ) : (
                          p.converted_to_member_id != null && (
                            <button
                              type="button"
                              className="button ghost"
                              onClick={(e) => {
                                e.stopPropagation();
                                openMember(p.converted_to_member_id!);
                              }}
                              style={{ fontSize: 12, padding: "5px 12px" }}
                            >
                              Open member
                            </button>
                          )
                        )}
                        <RowMenu
                          p={p}
                          onEdit={() => setEditing(p)}
                          onStatus={(s) => setProspectStatus(p, s)}
                          onDelete={() => setToDelete(p)}
                          onSms={canSms ? () => setSmsTargets([toTarget(p)]) : undefined}
                        />
                      </div>
                    </td>
                  </tr>
                );
              })
            )}
          </tbody>
        </TableCard>
        {counts && (
          <div style={{ marginTop: 4 }}>
            <Pager page={page} pageSize={PAGE_SIZE} total={counts.matching} onPage={setPage} />
          </div>
        )}
      </div>

      {(adding || editing) && (
        <ProspectModal
          prospect={editing}
          services={services}
          onClose={() => {
            setAdding(false);
            setEditing(null);
          }}
          onSaved={(saved, then) => {
            const wasAdding = adding;
            setAdding(false);
            setEditing(null);
            fetchList();
            if (then === "convert") {
              setConverting(saved);
            } else {
              setFeedback({ type: "success", text: wasAdding ? `${saved.full_name} added to the waiting list.` : `${saved.full_name} updated.` });
            }
          }}
        />
      )}

      {converting && (
        <MemberModal
          open={true}
          onClose={() => setConverting(null)}
          potentialCustomer={converting}
          onSaved={(m: MemberDto) => {
            const name = converting.full_name;
            setConverting(null);
            setFeedback({ type: "success", text: `${name} is now a member.`, memberId: m.id });
            fetchList();
          }}
        />
      )}

      {smsTargets && smsTargets.length > 0 && (
        <ProspectSmsModal
          targets={smsTargets}
          onClose={() => setSmsTargets(null)}
          onSent={(r) => {
            setSmsTargets(null);
            if (r.sent > 0) setSelected(new Map());
            setFeedback({ type: r.failed === 0 ? "success" : "error", text: prospectBatchSummary(r) });
            fetchList();
          }}
        />
      )}

      {toDelete && (
        <ConfirmModal
          open={true}
          title="Delete Prospect"
          message={`Delete ${toDelete.full_name}? ${
            toDelete.source === "cloud" && toDelete.status === "pending" ? "Prospects from the website may come back on the next sync; “Mark not interested” keeps them out of the list instead." : "This cannot be undone."
          }`}
          onConfirm={handleDeleteConfirm}
          onClose={() => setToDelete(null)}
          confirmLabel="Delete"
          danger
        />
      )}
    </Page>
  );
}

/** The applied filters as removable chips, so it is always clear what narrows the list. */
function ActiveProspectFilters({
  filter,
  services,
  onChange,
  customLabel,
}: {
  filter: ProspectFilter;
  services: ServiceDto[];
  onChange: (f: ProspectFilter) => void;
  customLabel?: string;
}) {
  const chips: { key: string; label: string; remove: () => void }[] = [];
  if (filter.range !== "all") {
    const range = customLabel ?? RANGE_PRESETS.find((p) => p.id === filter.range)?.label ?? filter.range;
    chips.push({
      key: "range",
      label: `${filter.date_field === "joined" ? "Joined" : "Added"}: ${range}`,
      remove: () => onChange({ ...filter, range: "all", custom_from: "", custom_to: "" }),
    });
  }
  for (const id of filter.service_ids) {
    chips.push({
      key: `plan:${id}`,
      label: services.find((s) => s.id === id)?.name ?? `Plan #${id}`,
      remove: () => onChange({ ...filter, service_ids: filter.service_ids.filter((x) => x !== id) }),
    });
  }
  if (filter.source) {
    chips.push({
      key: "source",
      label: filter.source === "cloud" ? "From the website" : "Added at the desk",
      remove: () => onChange({ ...filter, source: "" }),
    });
  }
  return (
    <div style={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 6 }}>
      {chips.map((c) => (
        <span
          key={c.key}
          style={{
            display: "inline-flex",
            alignItems: "center",
            gap: 6,
            fontSize: 12,
            fontWeight: 600,
            padding: "4px 6px 4px 11px",
            borderRadius: 999,
            border: "1px solid var(--c-2e2e36)",
            color: "var(--c-e2e8f0)",
          }}
        >
          {c.label}
          <button
            type="button"
            onClick={c.remove}
            aria-label={`Remove ${c.label}`}
            style={{ background: "none", border: "none", color: "var(--c-94a3b8)", cursor: "pointer", fontSize: 12, padding: "0 4px" }}
          >
            ✕
          </button>
        </span>
      ))}
      <button
        type="button"
        onClick={() => onChange(EMPTY_PROSPECT_FILTER)}
        style={{ background: "none", border: "none", color: "var(--c-94a3b8)", fontSize: 12, cursor: "pointer", textDecoration: "underline" }}
      >
        Clear all
      </button>
    </div>
  );
}

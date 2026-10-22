import { useEffect, useState } from "react";
import { potentialCustomerCounts, type LeadFilter, type ServiceDto } from "../api/tauri";
import { RANGE_PRESETS, invalidCustomDate, resolveRange, type RangePreset } from "../utils/dateRange";

/** The prospects page's filters, as the dialog edits them. */
export interface ProspectFilter {
  date_field: "added" | "joined";
  range: RangePreset;
  custom_from: string;
  custom_to: string;
  service_ids: number[];
  source: "" | "local" | "cloud";
}

export const EMPTY_PROSPECT_FILTER: ProspectFilter = {
  date_field: "added",
  range: "all",
  custom_from: "",
  custom_to: "",
  service_ids: [],
  source: "",
};

/** How many filters are on, for the badge on the Filters button. */
export function prospectFilterCount(f: ProspectFilter): number {
  return (f.range !== "all" ? 1 : 0) + f.service_ids.length + (f.source ? 1 : 0);
}

/** The filter as the backend takes it, with the date range worked out. */
export function toLeadFilter(f: ProspectFilter, calendar: "gc" | "et"): LeadFilter {
  const r = resolveRange(f.range, calendar, { from: f.custom_from, to: f.custom_to });
  return {
    date_field: f.date_field,
    from: r.from,
    to: r.to,
    service_ids: f.service_ids.length ? f.service_ids : undefined,
    source: f.source || undefined,
  };
}

function Chip({ on, label, onClick }: { on: boolean; label: string; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      style={{
        fontSize: 12.5,
        fontWeight: 600,
        padding: "5px 11px",
        borderRadius: 999,
        cursor: "pointer",
        border: `1px solid ${on ? "var(--c-e2e8f0)" : "var(--c-2e2e36)"}`,
        background: on ? "var(--c-e2e8f0)" : "transparent",
        color: on ? "var(--c-09090b)" : "var(--c-cbd5e1)",
        transition: "all 120ms ease",
      }}
    >
      {label}
    </button>
  );
}

function Section({ title, hint, children }: { title: string; hint?: string; children: React.ReactNode }) {
  return (
    <div style={{ display: "grid", gap: 8 }}>
      <div>
        <div style={{ fontSize: 12, fontWeight: 700, color: "var(--c-ffffff)", textTransform: "uppercase", letterSpacing: "0.05em" }}>
          {title}
        </div>
        {hint && <div style={{ fontSize: 11.5, color: "var(--c-64748b)", marginTop: 2 }}>{hint}</div>}
      </div>
      <div style={{ display: "flex", flexWrap: "wrap", gap: 6, alignItems: "center" }}>{children}</div>
    </div>
  );
}

/**
 * The prospects page's single Filters dialog: when they were added or joined, the
 * plan they asked about, and where they came from. The footer counts the matches
 * before the filter is applied, like the members page.
 */
export default function ProspectFilterModal({
  initial,
  services,
  calendar,
  base,
  onApply,
  onClose,
}: {
  initial: ProspectFilter;
  services: ServiceDto[];
  calendar: "gc" | "et";
  /** The page's search and status tab, so the preview matches what applying shows. */
  base: Pick<LeadFilter, "status" | "search">;
  onApply: (f: ProspectFilter) => void;
  onClose: () => void;
}) {
  const [draft, setDraft] = useState<ProspectFilter>(initial);
  const [preview, setPreview] = useState<number | null>(null);
  const set = (patch: Partial<ProspectFilter>) => setDraft((d) => ({ ...d, ...patch }));
  const badDates =
    draft.range === "custom" &&
    (invalidCustomDate(draft.custom_from, calendar) || invalidCustomDate(draft.custom_to, calendar));

  // Live count, debounced so typing a date or clicking chips is one query.
  useEffect(() => {
    let cancelled = false;
    setPreview(null);
    const t = window.setTimeout(async () => {
      try {
        const c = await potentialCustomerCounts({ ...base, ...toLeadFilter(draft, calendar) });
        if (!cancelled) setPreview(c.matching);
      } catch {
        /* the preview is a nicety */
      }
    }, 250);
    return () => {
      cancelled = true;
      window.clearTimeout(t);
    };
  }, [draft, calendar, base.status, base.search]);

  const placeholder = calendar === "et" ? "yyyy-MM-dd (ET)" : "yyyy-MM-dd";
  const dateBox = (value: string, onChange: (v: string) => void, label: string) => (
    <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--c-94a3b8)" }}>
      {label}
      <input
        className="input"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        placeholder={placeholder}
        style={{
          width: 140,
          fontSize: 12.5,
          padding: "6px 9px",
          borderColor: invalidCustomDate(value, calendar) ? "var(--c-f87171)" : undefined,
        }}
      />
    </label>
  );

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal"
        onClick={(e) => e.stopPropagation()}
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 14,
          padding: 0,
          maxWidth: 620,
          width: "100%",
          maxHeight: "88vh",
          display: "flex",
          flexDirection: "column",
          overflow: "hidden",
          boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.7 * var(--shade-k)))",
        }}
      >
        <div style={{ padding: "20px 24px 12px", display: "flex", alignItems: "flex-start", gap: 12 }}>
          <div style={{ flex: 1 }}>
            <h3 style={{ margin: 0, fontSize: 16.5, fontWeight: 700, color: "var(--c-ffffff)" }}>Filter prospects</h3>
            <p style={{ margin: "4px 0 0", fontSize: 12.5, color: "var(--c-94a3b8)" }}>
              Pick any combination. Within a group it matches any; across groups it narrows.
            </p>
          </div>
          {prospectFilterCount(draft) > 0 && (
            <button
              type="button"
              onClick={() => setDraft(EMPTY_PROSPECT_FILTER)}
              style={{ background: "none", border: "none", color: "var(--c-94a3b8)", fontSize: 12.5, cursor: "pointer", textDecoration: "underline" }}
            >
              Clear all
            </button>
          )}
        </div>

        <div style={{ padding: "4px 24px 16px", overflowY: "auto", display: "grid", gap: 20 }}>
          <Section title="Date" hint="When they were added as a prospect, or when they joined as a member.">
            <Chip on={draft.date_field === "added"} label="Added" onClick={() => set({ date_field: "added" })} />
            <Chip on={draft.date_field === "joined"} label="Joined" onClick={() => set({ date_field: "joined" })} />
          </Section>

          <Section title="Date range">
            {RANGE_PRESETS.map((p) => (
              <Chip key={p.id} on={draft.range === p.id} label={p.label} onClick={() => set({ range: p.id })} />
            ))}
          </Section>

          {draft.range === "custom" && (
            <div style={{ display: "grid", gap: 6, marginTop: -10 }}>
              <div style={{ display: "flex", flexWrap: "wrap", gap: 12 }}>
                {dateBox(draft.custom_from, (v) => set({ custom_from: v }), "From")}
                {dateBox(draft.custom_to, (v) => set({ custom_to: v }), "To")}
              </div>
              <div style={{ fontSize: 11.5, color: badDates ? "var(--c-f87171)" : "var(--c-64748b)" }}>
                {badDates
                  ? calendar === "et"
                    ? "Enter Ethiopian dates as yyyy-MM-dd."
                    : "Enter dates as yyyy-MM-dd."
                  : "Leave one empty for an open range."}
              </div>
            </div>
          )}

          {services.length > 0 && (
            <Section title="Interested in">
              {services.map((s) => (
                <Chip
                  key={s.id}
                  on={draft.service_ids.includes(s.id)}
                  label={s.name}
                  onClick={() =>
                    set({
                      service_ids: draft.service_ids.includes(s.id)
                        ? draft.service_ids.filter((x) => x !== s.id)
                        : [...draft.service_ids, s.id],
                    })
                  }
                />
              ))}
            </Section>
          )}

          <Section title="Source">
            <Chip on={draft.source === "cloud"} label="Website" onClick={() => set({ source: draft.source === "cloud" ? "" : "cloud" })} />
            <Chip on={draft.source === "local"} label="Added at the desk" onClick={() => set({ source: draft.source === "local" ? "" : "local" })} />
          </Section>
        </div>

        <div
          style={{
            padding: "14px 24px 18px",
            borderTop: "1px solid var(--c-1f1f26)",
            display: "flex",
            alignItems: "center",
            gap: 10,
          }}
        >
          <span style={{ fontSize: 12.5, color: "var(--c-94a3b8)", flex: 1 }}>
            {preview == null ? "Counting…" : `${preview} prospect${preview === 1 ? "" : "s"} match`}
          </span>
          <button type="button" className="button ghost" onClick={onClose} style={{ fontSize: 13 }}>
            Cancel
          </button>
          <button
            type="button"
            className="button"
            onClick={() => onApply(draft)}
            disabled={preview === 0 || badDates}
            style={{ fontSize: 13, fontWeight: 600 }}
          >
            {preview == null ? "Apply" : `Show ${preview} prospect${preview === 1 ? "" : "s"}`}
          </button>
        </div>
      </div>
    </div>
  );
}

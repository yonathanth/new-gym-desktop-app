import { useEffect, useMemo, useState } from "react";
import { useAuth } from "../AuthContext";
import {
  additionalServiceList,
  memberList,
  staffTrainers,
  type AdditionalServiceDto,
  type MemberFilter,
  type MemberListParams,
  type PersonRefDto,
  type ServiceDto,
} from "../api/tauri";

/** Display names for everything a filter can hold, so the page can label its chips. */
export type FilterLabels = Record<string, string>;

const MEMBER_STATUSES = [
  { key: "active", label: "Active", color: "var(--c-4ade80)" },
  { key: "inactive", label: "Inactive", color: "var(--c-f87171)" },
  { key: "frozen", label: "Frozen", color: "var(--c-93c5fd)" },
  { key: "pending", label: "Pending", color: "var(--c-fbbf24)" },
];

const ADDON_STATUSES = [
  { key: "active", label: "Active", color: "var(--c-4ade80)" },
  { key: "expired", label: "Expired", color: "var(--c-f87171)" },
  { key: "frozen", label: "Frozen", color: "var(--c-93c5fd)" },
  { key: "canceled", label: "Canceled", color: "var(--c-64748b)" },
];

export function filterCount(f: MemberFilter): number {
  return (
    (f.service_ids?.length ?? 0) +
    (f.addon_ids?.length ?? 0) +
    (f.variant_ids?.length ?? 0) +
    (f.trainer_ids?.length ?? 0) +
    (f.member_statuses?.length ?? 0) +
    (f.addon_statuses?.length ?? 0)
  );
}

function toggle<T>(list: T[] | undefined, v: T): T[] {
  const l = list ?? [];
  return l.includes(v) ? l.filter((x) => x !== v) : [...l, v];
}

function Chip({
  on,
  label,
  dot,
  onClick,
  small,
}: {
  on: boolean;
  label: string;
  dot?: string;
  onClick: () => void;
  small?: boolean;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      style={{
        display: "inline-flex",
        alignItems: "center",
        gap: 6,
        fontSize: small ? 11.5 : 12.5,
        fontWeight: 600,
        padding: small ? "3px 9px" : "5px 11px",
        borderRadius: 999,
        cursor: "pointer",
        border: `1px solid ${on ? "var(--c-e2e8f0)" : "var(--c-2e2e36)"}`,
        background: on ? "var(--c-e2e8f0)" : "transparent",
        color: on ? "var(--c-09090b)" : "var(--c-cbd5e1)",
        transition: "all 120ms ease",
      }}
    >
      {dot && <span style={{ width: 7, height: 7, borderRadius: "50%", background: dot }} />}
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
      <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>{children}</div>
    </div>
  );
}

/**
 * The members page's single "Filters" dialog.
 *
 * Plans, add-ons (and their variants), trainers and statuses in one place. Within a
 * group, picks mean "any of these"; across groups they narrow ("Boxing, expired,
 * with Abel"). The footer shows how many members the choice matches before it is
 * applied, so nobody applies a filter that turns out to be empty.
 */
export default function MemberFilterModal({
  initial,
  services,
  baseParams,
  onApply,
  onClose,
}: {
  initial: MemberFilter;
  services: ServiceDto[];
  /** The page's search and status tab, so the preview count matches what applying shows. */
  baseParams: Pick<MemberListParams, "search" | "status_filter">;
  onApply: (filter: MemberFilter, labels: FilterLabels) => void;
  onClose: () => void;
}) {
  // Member totals are a business figure; without the permission only "none match" shows.
  const canStats = useAuth().can("members.stats.view");
  const [draft, setDraft] = useState<MemberFilter>(initial);
  const [addons, setAddons] = useState<AdditionalServiceDto[]>([]);
  const [trainers, setTrainers] = useState<PersonRefDto[]>([]);
  const [preview, setPreview] = useState<number | null>(null);

  useEffect(() => {
    additionalServiceList().then(setAddons).catch(() => {});
    staffTrainers().then(setTrainers).catch(() => {});
  }, []);

  // Live count, debounced so clicking through chips is one query, not one per click.
  useEffect(() => {
    let cancelled = false;
    setPreview(null);
    const t = window.setTimeout(async () => {
      try {
        const res = await memberList({ ...baseParams, filter: draft, limit: 1, offset: 0 });
        if (!cancelled) setPreview(res.total);
      } catch {
        /* the preview is a nicety */
      }
    }, 250);
    return () => {
      cancelled = true;
      window.clearTimeout(t);
    };
  }, [draft, baseParams.search, baseParams.status_filter]);

  const labels = useMemo(() => {
    const l: FilterLabels = {};
    for (const s of services) l[`service:${s.id}`] = s.name;
    for (const a of addons) {
      l[`addon:${a.id}`] = a.name;
      for (const v of a.variants ?? []) l[`variant:${v.id}`] = `${a.name} · ${v.name}`;
    }
    for (const t of trainers) l[`trainer:${t.id}`] = t.full_name;
    return l;
  }, [services, addons, trainers]);

  const count = filterCount(draft);
  const set = (patch: Partial<MemberFilter>) => setDraft((d) => ({ ...d, ...patch }));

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
            <h3 style={{ margin: 0, fontSize: 16.5, fontWeight: 700, color: "var(--c-ffffff)" }}>Filter members</h3>
            <p style={{ margin: "4px 0 0", fontSize: 12.5, color: "var(--c-94a3b8)" }}>
              Pick any combination. Within a group it matches any; across groups it narrows.
            </p>
          </div>
          {count > 0 && (
            <button
              type="button"
              onClick={() => setDraft({})}
              style={{ background: "none", border: "none", color: "var(--c-94a3b8)", fontSize: 12.5, cursor: "pointer", textDecoration: "underline" }}
            >
              Clear all
            </button>
          )}
        </div>

        <div style={{ padding: "4px 24px 16px", overflowY: "auto", display: "grid", gap: 20 }}>
          <Section title="Membership plan">
            {services.map((s) => (
              <Chip
                key={s.id}
                on={draft.service_ids?.includes(s.id) ?? false}
                label={s.name}
                onClick={() => set({ service_ids: toggle(draft.service_ids, s.id) })}
              />
            ))}
          </Section>

          <Section title="Membership status">
            {MEMBER_STATUSES.map((st) => (
              <Chip
                key={st.key}
                on={draft.member_statuses?.includes(st.key) ?? false}
                label={st.label}
                dot={st.color}
                onClick={() => set({ member_statuses: toggle(draft.member_statuses, st.key) })}
              />
            ))}
          </Section>

          {addons.length > 0 && (
            <Section
              title="Add-ons"
              hint="Pick an add-on for any of its options, or a specific option under it."
            >
              <div style={{ display: "grid", gap: 8, width: "100%" }}>
                {addons.map((a) => {
                  const variants = a.variants ?? [];
                  const addonOn = draft.addon_ids?.includes(a.id) ?? false;
                  return (
                    <div key={a.id} style={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 6 }}>
                      <Chip
                        on={addonOn}
                        label={a.name}
                        dot={a.color ?? "var(--c-38bdf8)"}
                        onClick={() => set({ addon_ids: toggle(draft.addon_ids, a.id) })}
                      />
                      {/* Specific options only make sense when there is more than one. */}
                      {variants.length > 1 &&
                        !addonOn &&
                        variants.map((v) => (
                          <Chip
                            key={v.id}
                            small
                            on={draft.variant_ids?.includes(v.id) ?? false}
                            label={v.name}
                            onClick={() => set({ variant_ids: toggle(draft.variant_ids, v.id) })}
                          />
                        ))}
                    </div>
                  );
                })}
              </div>
            </Section>
          )}

          <Section
            title="Add-on status"
            hint="With add-ons picked: those add-ons in this state. Alone: any add-on in this state."
          >
            {ADDON_STATUSES.map((st) => (
              <Chip
                key={st.key}
                on={draft.addon_statuses?.includes(st.key) ?? false}
                label={st.label}
                dot={st.color}
                onClick={() => set({ addon_statuses: toggle(draft.addon_statuses, st.key) })}
              />
            ))}
          </Section>

          {trainers.length > 0 && (
            <Section title="Trainer" hint="The member's own trainer, or the trainer on any of their add-ons.">
              {trainers.map((t) => (
                <Chip
                  key={t.id}
                  on={draft.trainer_ids?.includes(t.id) ?? false}
                  label={t.full_name}
                  onClick={() => set({ trainer_ids: toggle(draft.trainer_ids, t.id) })}
                />
              ))}
            </Section>
          )}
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
            {!canStats
              ? preview === 0 && "No members match"
              : preview == null
                ? "Counting…"
                : `${preview} member${preview === 1 ? "" : "s"} match`}
          </span>
          <button type="button" className="button ghost" onClick={onClose} style={{ fontSize: 13 }}>
            Cancel
          </button>
          <button
            type="button"
            className="button"
            onClick={() => onApply(draft, labels)}
            disabled={preview === 0}
            style={{ fontSize: 13, fontWeight: 600 }}
          >
            {preview == null || !canStats ? "Apply" : `Show ${preview} member${preview === 1 ? "" : "s"}`}
          </button>
        </div>
      </div>
    </div>
  );
}

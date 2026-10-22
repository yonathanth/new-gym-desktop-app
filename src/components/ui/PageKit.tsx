import type { CSSProperties, ReactNode } from "react";

/*
 * The building blocks of the Services page, shared so every screen reads the same:
 * a segmented tab bar with the page's main action beside it, summary cards,
 * a toolbar card for search and filters, and tables inside a card.
 */

export const UI = {
  bg: "var(--c-09090b)",
  surface: "var(--c-141417)",
  surfaceDeep: "var(--c-0e0e11)",
  surfaceRaised: "var(--c-18181c)",
  border: "var(--c-27272e)",
  rowBorder: "var(--c-222228)",
  text: "var(--c-ffffff)",
  text2: "var(--c-e2e8f0)",
  text3: "var(--c-cbd5e1)",
  muted: "var(--c-94a3b8)",
  faint: "var(--c-64748b)",
  green: "var(--c-4ade80)",
  blue: "var(--c-38bdf8)",
  amber: "var(--c-fbbf24)",
  red: "var(--c-f87171)",
  violet: "var(--c-a78bfa)",
};

/** Tone colours for badges and accents: one meaning each, used the same everywhere. */
export const TONE: Record<string, string> = {
  neutral: UI.muted,
  good: UI.green,
  info: UI.blue,
  warn: UI.amber,
  bad: UI.red,
  accent: UI.violet,
};
export type Tone = keyof typeof TONE;

export const CARD: CSSProperties = {
  background: UI.surface,
  border: `1px solid ${UI.border}`,
  borderRadius: 10,
};

/** Page shell with the Services page's padding and spacing. */
export function Page({ children, gap = 20 }: { children: ReactNode; gap?: number }) {
  return (
    <div
      style={{
        padding: "24px 32px",
        display: "flex",
        flexDirection: "column",
        gap,
        width: "100%",
        maxWidth: "100%",
        minWidth: 0,
        boxSizing: "border-box",
      }}
    >
      {children}
    </div>
  );
}

/** Tabs on the left, the page's actions on the right, a rule underneath. */
export function PageHeader({ left, right }: { left: ReactNode; right?: ReactNode }) {
  return (
    <div
      style={{
        display: "flex",
        justifyContent: "space-between",
        alignItems: "center",
        flexWrap: "wrap",
        gap: 16,
        borderBottom: `1px solid ${UI.border}`,
        paddingBottom: 16,
      }}
    >
      <div style={{ minWidth: 0, maxWidth: "100%" }}>{left}</div>
      {right && <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>{right}</div>}
    </div>
  );
}

/** A page title for screens without tabs. */
export function PageTitle({ title, sub }: { title: string; sub?: ReactNode }) {
  return (
    <div style={{ minWidth: 0 }}>
      <h2 style={{ margin: 0, fontSize: 18, fontWeight: 700, color: UI.text }}>{title}</h2>
      {sub && <div style={{ margin: "3px 0 0", fontSize: 12.5, color: UI.muted }}>{sub}</div>}
    </div>
  );
}

export function SegTabs<T extends string | number>({
  tabs,
  value,
  onChange,
  size = "md",
}: {
  tabs: Array<{ id: T; label: ReactNode; count?: number }>;
  value: T;
  onChange: (id: T) => void;
  size?: "sm" | "md";
}) {
  return (
    <div
      role="tablist"
      style={{
        display: "flex",
        gap: 4,
        background: UI.surface,
        padding: 4,
        borderRadius: 8,
        border: `1px solid ${UI.border}`,
        overflowX: "auto",
        maxWidth: "100%",
      }}
    >
      {tabs.map((t) => {
        const on = t.id === value;
        return (
          <button
            key={t.id}
            type="button"
            role="tab"
            aria-selected={on}
            onClick={() => onChange(t.id)}
            style={{
              background: on ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
              border: on ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
              color: on ? UI.text : UI.muted,
              borderRadius: 6,
              padding: size === "sm" ? "5px 12px" : "7px 16px",
              fontSize: size === "sm" ? 12.5 : 13,
              fontWeight: on ? 600 : 500,
              cursor: "pointer",
              display: "flex",
              alignItems: "center",
              gap: 8,
              whiteSpace: "nowrap",
              flexShrink: 0,
              transition: "all 120ms ease",
            }}
          >
            {t.label}
            {t.count != null && (
              <span
                style={{
                  fontSize: 11,
                  fontWeight: 600,
                  padding: "0 6px",
                  borderRadius: 999,
                  background: on ? "rgba(var(--rgb-ov), 0.14)" : "rgba(var(--rgb-slate), 0.12)",
                  color: on ? UI.text : UI.muted,
                  fontVariantNumeric: "tabular-nums",
                }}
              >
                {t.count}
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}

/** Summary number; clickable ones act as a filter and show when they are on. */
export function SummaryCard({
  label,
  value,
  active,
  sub,
  onClick,
}: {
  label: string;
  value: ReactNode;
  active?: boolean;
  sub?: ReactNode;
  onClick?: () => void;
}) {
  return (
    <div
      onClick={onClick}
      role={onClick ? "button" : undefined}
      style={{
        cursor: onClick ? "pointer" : "default",
        background: active ? "rgba(var(--rgb-ov), 0.08)" : UI.surface,
        borderRadius: 10,
        padding: "14px 18px",
        minHeight: 72,
        minWidth: 0,
        border: active ? "1px solid var(--c-ffffff)" : `1px solid ${UI.border}`,
        boxShadow: active ? "0 2px 12px rgba(var(--rgb-ov), 0.08)" : "none",
        transition: "all 140ms ease",
        boxSizing: "border-box",
        display: "grid",
        gap: 4,
        alignContent: "center",
      }}
    >
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, minWidth: 0 }}>
        <span
          style={{
            fontSize: 13,
            fontWeight: 500,
            color: active ? UI.text : UI.muted,
            overflow: "hidden",
            textOverflow: "ellipsis",
            whiteSpace: "nowrap",
          }}
        >
          {label}
        </span>
        <div style={{ fontSize: 20, fontWeight: 700, color: UI.text, fontFamily: "monospace", whiteSpace: "nowrap" }}>{value}</div>
      </div>
      {sub && <div style={{ fontSize: 11.5, color: UI.faint, minWidth: 0 }}>{sub}</div>}
    </div>
  );
}

/** Grid of summary cards that wraps instead of squashing. */
export function CardGrid({ children, min = 170 }: { children: ReactNode; min?: number }) {
  return (
    <div style={{ display: "grid", gridTemplateColumns: `repeat(auto-fit, minmax(${min}px, 1fr))`, gap: 14, width: "100%" }}>
      {children}
    </div>
  );
}

/** Search and filters, in a card, wrapping on narrow windows. */
export function Toolbar({ children }: { children: ReactNode }) {
  return (
    <div
      style={{
        ...CARD,
        padding: "12px 16px",
        display: "flex",
        alignItems: "center",
        flexWrap: "wrap",
        gap: 12,
        boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.2 * var(--shade-k)))",
      }}
    >
      {children}
    </div>
  );
}

export function SearchInput({
  value,
  onChange,
  placeholder,
  maxWidth = 380,
}: {
  value: string;
  onChange: (v: string) => void;
  placeholder: string;
  maxWidth?: number;
}) {
  return (
    <div style={{ position: "relative", minWidth: 200, flex: 1, maxWidth }}>
      <div style={{ position: "absolute", left: 12, top: "50%", transform: "translateY(-50%)", color: UI.faint, display: "flex" }}>
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
          <circle cx="11" cy="11" r="8" />
          <line x1="21" y1="21" x2="16.65" y2="16.65" />
        </svg>
      </div>
      <input
        type="text"
        placeholder={placeholder}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        className="input"
        style={{ width: "100%", paddingLeft: 34, paddingRight: value ? 30 : 12, fontSize: 13 }}
      />
      {value && (
        <button
          type="button"
          onClick={() => onChange("")}
          aria-label="Clear search"
          style={{
            position: "absolute",
            right: 8,
            top: "50%",
            transform: "translateY(-50%)",
            background: "none",
            border: "none",
            color: UI.faint,
            cursor: "pointer",
            fontSize: 13,
            padding: 2,
          }}
        >
          ✕
        </button>
      )}
    </div>
  );
}

/** Small rounded chip filter. */
export function Chip({
  on,
  label,
  count,
  color,
  onClick,
}: {
  on: boolean;
  label: ReactNode;
  count?: number;
  color?: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      style={{
        fontSize: 12,
        fontWeight: 600,
        padding: "5px 11px",
        borderRadius: 999,
        cursor: "pointer",
        border: `1px solid ${on ? "rgba(var(--rgb-ov), 0.5)" : UI.border}`,
        background: on ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
        color: on ? UI.text : UI.text3,
        whiteSpace: "nowrap",
        display: "inline-flex",
        alignItems: "center",
        gap: 6,
      }}
    >
      {color && <span style={{ width: 7, height: 7, borderRadius: "50%", background: color, flexShrink: 0 }} />}
      {label}
      {count != null && <span style={{ opacity: 0.55, fontVariantNumeric: "tabular-nums" }}>{count}</span>}
    </button>
  );
}

export function Badge({ tone = "neutral", color, children }: { tone?: Tone; color?: string; children: ReactNode }) {
  const c = color ?? TONE[tone];
  return (
    <span
      style={{
        fontSize: 11,
        fontWeight: 600,
        padding: "2px 8px",
        borderRadius: 999,
        color: c,
        background: `color-mix(in srgb, ${c} var(--badge-bg-mix, 10%), transparent)`,
        border: `1px solid color-mix(in srgb, ${c} var(--badge-border-mix, 25%), transparent)`,
        whiteSpace: "nowrap",
        display: "inline-flex",
        alignItems: "center",
        gap: 5,
        textTransform: "capitalize",
      }}
    >
      {children}
    </span>
  );
}

/** Table in a card, scrolling sideways inside the card rather than the page. */
export function TableCard({ children, minWidth = 640, fixed }: { children: ReactNode; minWidth?: number; fixed?: boolean }) {
  return (
    <div style={{ ...CARD, overflow: "hidden", boxShadow: "0 8px 24px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))" }}>
      <div style={{ overflowX: "auto", width: "100%" }}>
        <table style={{ width: "100%", minWidth, borderCollapse: "collapse", textAlign: "left", tableLayout: fixed ? "fixed" : "auto" }}>{children}</table>
      </div>
    </div>
  );
}

export const TH: CSSProperties = {
  padding: "12px 14px",
  background: UI.surfaceDeep,
  borderBottom: `1px solid ${UI.border}`,
  color: UI.muted,
  fontSize: 12,
  fontWeight: 600,
  textTransform: "uppercase",
  letterSpacing: "0.05em",
  whiteSpace: "nowrap",
};

export const TD: CSSProperties = {
  padding: "12px 14px",
  borderBottom: `1px solid ${UI.rowBorder}`,
  fontSize: 13,
  color: UI.text3,
  verticalAlign: "middle",
};

/** Text that never pushes its column wider: one line, ellipsis, full text on hover. */
export function Clip({ children, title, style }: { children: ReactNode; title?: string; style?: CSSProperties }) {
  return (
    <span
      title={title ?? (typeof children === "string" ? children : undefined)}
      style={{ display: "block", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", minWidth: 0, ...style }}
    >
      {children}
    </span>
  );
}

export function EmptyState({ title, sub, action }: { title: string; sub?: ReactNode; action?: ReactNode }) {
  return (
    <div style={{ padding: "40px 16px", textAlign: "center", display: "grid", gap: 6, justifyItems: "center" }}>
      <div style={{ fontSize: 14, fontWeight: 600, color: UI.text2 }}>{title}</div>
      {sub && <div style={{ fontSize: 12.5, color: UI.muted, maxWidth: 420 }}>{sub}</div>}
      {action && <div style={{ marginTop: 8 }}>{action}</div>}
    </div>
  );
}

export function ErrorBanner({ children }: { children: ReactNode }) {
  return (
    <div
      style={{
        background: "rgba(239, 68, 68, 0.1)",
        border: "1px solid rgba(239, 68, 68, 0.3)",
        color: UI.red,
        padding: "10px 14px",
        borderRadius: 8,
        fontSize: 13,
      }}
    >
      {children}
    </div>
  );
}

/** "Showing 21–40 of 132" with previous / next. Pages are 1-based. */
export function Pager({
  page,
  pageSize,
  total,
  onPage,
}: {
  page: number;
  pageSize: number;
  total: number;
  onPage: (p: number) => void;
}) {
  const last = Math.max(1, Math.ceil(total / pageSize));
  if (total <= pageSize) return null;
  const from = (page - 1) * pageSize + 1;
  const to = Math.min(total, page * pageSize);
  return (
    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, flexWrap: "wrap", padding: "10px 14px" }}>
      <span style={{ fontSize: 12, color: UI.muted }}>
        Showing <strong style={{ color: UI.text3 }}>{from}–{to}</strong> of {total.toLocaleString()}
      </span>
      <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
        <button type="button" className="button ghost" disabled={page <= 1} onClick={() => onPage(page - 1)} style={{ fontSize: 12, padding: "5px 12px" }}>
          ‹ Previous
        </button>
        <span style={{ fontSize: 12, color: UI.muted, fontVariantNumeric: "tabular-nums", padding: "0 4px" }}>
          {page} / {last}
        </span>
        <button type="button" className="button ghost" disabled={page >= last} onClick={() => onPage(page + 1)} style={{ fontSize: 12, padding: "5px 12px" }}>
          Next ›
        </button>
      </div>
    </div>
  );
}

/** A section heading inside a tab. */
export function SectionTitle({ title, sub, right }: { title: string; sub?: ReactNode; right?: ReactNode }) {
  return (
    <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
      <div style={{ display: "flex", alignItems: "baseline", gap: 10, flex: 1, minWidth: 0, flexWrap: "wrap" }}>
        <h3 style={{ margin: 0, fontSize: 14.5, fontWeight: 700, color: UI.text }}>{title}</h3>
        {sub && <span style={{ fontSize: 12, color: UI.faint }}>{sub}</span>}
      </div>
      {right}
    </div>
  );
}

/** Centered modal shell: header, scrolling body, footer. */
export function ModalShell({
  title,
  sub,
  onClose,
  children,
  footer,
  width = 520,
}: {
  title: ReactNode;
  sub?: ReactNode;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  width?: number;
}) {
  return (
    <div className="modal-backdrop" onClick={onClose} style={{ padding: 16 }}>
      <div
        onClick={(e) => e.stopPropagation()}
        style={{
          background: UI.surface,
          border: `1px solid ${UI.border}`,
          borderRadius: 12,
          width: "100%",
          maxWidth: width,
          maxHeight: "90vh",
          display: "flex",
          flexDirection: "column",
          overflow: "hidden",
          boxShadow: "0 20px 50px rgba(var(--rgb-shade), calc(0.7 * var(--shade-k)))",
        }}
      >
        <div
          style={{
            padding: "16px 20px",
            borderBottom: `1px solid ${UI.border}`,
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            gap: 12,
          }}
        >
          <div style={{ minWidth: 0 }}>
            <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: UI.text }}>{title}</h3>
            {sub && <div style={{ fontSize: 12, color: UI.muted, marginTop: 2 }}>{sub}</div>}
          </div>
          <button type="button" className="button ghost" onClick={onClose} style={{ padding: "4px 8px", fontSize: 13, color: UI.muted }}>
            ✕
          </button>
        </div>
        <div style={{ overflowY: "auto", padding: "18px 20px", display: "flex", flexDirection: "column", gap: 14, minHeight: 0 }}>
          {children}
        </div>
        {footer && (
          <div
            style={{
              display: "flex",
              justifyContent: "flex-end",
              gap: 10,
              padding: "12px 20px",
              borderTop: `1px solid ${UI.border}`,
              flexWrap: "wrap",
            }}
          >
            {footer}
          </div>
        )}
      </div>
    </div>
  );
}

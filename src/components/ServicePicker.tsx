import { useEffect, useMemo, useRef, useState } from "react";

/** What the picker needs from a plan. */
export interface PickableService {
  id: number;
  name: string;
  price: number | string;
  period?: number | null;
}

const FIELD: React.CSSProperties = {
  background: "var(--c-0c0c0e)",
  borderColor: "var(--c-27272e)",
};

function formatPlanPrice(price: number | string): string {
  return `${Number(price).toLocaleString()} ETB`;
}

/** The default line for a plan: "Name · 30 days · 2,500 ETB". */
function defaultDetail(s: PickableService): string {
  return [s.period ? `${s.period} days` : null, formatPlanPrice(s.price)].filter(Boolean).join(" · ");
}

/**
 * Whether `query` matches a plan by name, or by price however it is typed
 * ("2500", "2,500" or "2500 etb" all find a 2,500 ETB plan).
 */
function servicePickerMatches(s: PickableService, query: string): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  if (s.name.toLowerCase().includes(q)) return true;
  const digits = q.replace(/[^0-9.]/g, "");
  if (!digits) return false;
  const price = Number(s.price);
  return String(price).includes(digits) || price.toFixed(2).includes(digits);
}

/**
 * A plan picker searchable by name or price, listing each plan with its price.
 * Use it in place of a plain <select> of services.
 */
export default function ServicePicker<T extends PickableService>({
  services,
  value,
  onChange,
  placeholder = "Search plans by name or price",
  emptyLabel,
  disabled = false,
  isDisabled,
  detail = defaultDetail,
  badge,
  style,
}: {
  services: T[];
  value: number | null | "";
  onChange: (id: number | null) => void;
  placeholder?: string;
  /** When set, offers a "none" choice with this label. */
  emptyLabel?: string;
  disabled?: boolean;
  /** Plans shown but not choosable (e.g. sponsored ones the account may not give out). */
  isDisabled?: (s: T) => boolean;
  /** The line under a plan's name; period and price by default. */
  detail?: (s: T) => string;
  /** A short tag after the name, e.g. "★ Sponsored". */
  badge?: (s: T) => string | null | undefined;
  style?: React.CSSProperties;
}) {
  const selected = services.find((s) => s.id === value) ?? null;
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const boxRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const matches = useMemo(() => services.filter((s) => servicePickerMatches(s, query)), [services, query]);
  // The "none" row, when offered, comes first.
  const rows: (T | null)[] = useMemo(
    () => (emptyLabel && !query.trim() ? [null, ...matches] : matches),
    [emptyLabel, matches, query]
  );

  // Close on a click anywhere else.
  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (boxRef.current && !boxRef.current.contains(e.target as Node)) close();
    };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [open]);

  // Keep the highlighted row in view while moving with the keyboard.
  useEffect(() => {
    if (!open) return;
    const el = listRef.current?.children[active] as HTMLElement | undefined;
    el?.scrollIntoView({ block: "nearest" });
  }, [active, open]);

  function openList() {
    if (disabled) return;
    setOpen(true);
    setQuery("");
    const i = rows.findIndex((r) => (r ? r.id : null) === (selected ? selected.id : null));
    setActive(i >= 0 ? i : 0);
  }

  function close() {
    setOpen(false);
    setQuery("");
  }

  function choose(row: T | null) {
    if (row && isDisabled?.(row)) return;
    onChange(row ? row.id : null);
    close();
    inputRef.current?.blur();
  }

  function onKeyDown(e: React.KeyboardEvent<HTMLInputElement>) {
    if (!open) {
      if (e.key === "ArrowDown" || e.key === "Enter") {
        e.preventDefault();
        openList();
      }
      return;
    }
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActive((i) => Math.min(rows.length - 1, i + 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive((i) => Math.max(0, i - 1));
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (rows[active] !== undefined) choose(rows[active]);
    } else if (e.key === "Escape") {
      e.preventDefault();
      close();
    }
  }

  const closedText = selected
    ? `${selected.name} · ${formatPlanPrice(selected.price)}${badge?.(selected) ? ` · ${badge(selected)}` : ""}`
    : "";

  return (
    <div ref={boxRef} style={{ position: "relative", ...style }}>
      <input
        ref={inputRef}
        className="input"
        disabled={disabled}
        value={open ? query : closedText}
        placeholder={open ? placeholder : emptyLabel ?? "Select a plan"}
        onFocus={openList}
        onClick={() => !open && openList()}
        onChange={(e) => {
          setQuery(e.target.value);
          setActive(0);
          if (!open) setOpen(true);
        }}
        onKeyDown={onKeyDown}
        role="combobox"
        aria-expanded={open}
        autoComplete="off"
        spellCheck={false}
        style={{ width: "100%", paddingRight: 28, ...FIELD }}
      />
      <span
        aria-hidden
        style={{
          position: "absolute",
          right: 10,
          top: "50%",
          transform: "translateY(-50%)",
          pointerEvents: "none",
          fontSize: 10,
          color: "var(--c-94a3b8)",
        }}
      >
        ▼
      </span>
      {open && (
        <div
          ref={listRef}
          role="listbox"
          style={{
            position: "absolute",
            zIndex: 50,
            left: 0,
            right: 0,
            top: "calc(100% + 4px)",
            maxHeight: 260,
            overflowY: "auto",
            background: "var(--c-141417)",
            border: "1px solid var(--c-27272e)",
            borderRadius: 8,
            boxShadow: "0 12px 28px rgba(var(--rgb-shade), calc(0.5 * var(--shade-k)))",
          }}
        >
          {rows.length === 0 && (
            <div style={{ padding: "10px 12px", fontSize: 12.5, color: "var(--c-94a3b8)" }}>
              No plan matches "{query.trim()}"
            </div>
          )}
          {rows.map((row, i) => {
            const off = row ? !!isDisabled?.(row) : false;
            const isSel = (row ? row.id : null) === (selected ? selected.id : null);
            const tag = row ? badge?.(row) : null;
            return (
              <div
                key={row ? row.id : "none"}
                role="option"
                aria-selected={isSel}
                aria-disabled={off}
                onMouseDown={(e) => e.preventDefault()}
                onMouseEnter={() => setActive(i)}
                onClick={() => choose(row)}
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 10,
                  padding: "8px 12px",
                  cursor: off ? "not-allowed" : "pointer",
                  opacity: off ? 0.45 : 1,
                  background: i === active ? "var(--c-1f1f26)" : "transparent",
                  borderLeft: `3px solid ${isSel ? "var(--c-4ade80)" : "transparent"}`,
                }}
              >
                {row ? (
                  <>
                    <div style={{ flex: 1, minWidth: 0 }}>
                      <div style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>
                        {row.name}
                        {tag ? <span style={{ fontWeight: 500, color: "var(--c-fbbf24)" }}> · {tag}</span> : null}
                      </div>
                      <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)" }}>{detail(row)}</div>
                    </div>
                    <div style={{ fontSize: 13, fontWeight: 700, color: "var(--c-e2e8f0)", whiteSpace: "nowrap" }}>
                      {formatPlanPrice(row.price)}
                    </div>
                  </>
                ) : (
                  <div style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>{emptyLabel}</div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

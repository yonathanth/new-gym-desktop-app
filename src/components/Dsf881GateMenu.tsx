import { useEffect, useRef, useState } from "react";
import { dsf881TerminalsList, dsf881Unlock, type Dsf881Terminal } from "../api/tauri";

/**
 * The "open a specific door" menu beside the gate button. The button itself opens
 * the default terminal; this lists every DS-F881 so staff can open any of them.
 */
export default function Dsf881GateMenu({ onResult }: { onResult: (message: string) => void }) {
  const [open, setOpen] = useState(false);
  const [terminals, setTerminals] = useState<Dsf881Terminal[]>([]);
  const [opening, setOpening] = useState<number | null>(null);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    dsf881TerminalsList()
      .then(setTerminals)
      .catch(() => setTerminals([]));
    const close = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false);
    };
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [open]);

  const openDoor = async (t: Dsf881Terminal) => {
    setOpening(t.id);
    try {
      onResult(`Opened ${await dsf881Unlock(t.id)}`);
      setOpen(false);
    } catch (e: unknown) {
      const msg =
        e && typeof e === "object" && "message" in e
          ? String((e as { message?: unknown }).message)
          : typeof e === "string"
          ? e
          : "Could not open the door";
      onResult(msg);
    } finally {
      setOpening(null);
    }
  };

  return (
    <div ref={ref} style={{ position: "relative", marginRight: 4 }}>
      <button
        type="button"
        title="Open a specific door"
        aria-label="Choose a door to open"
        onClick={() => setOpen((v) => !v)}
        style={{
          height: 34,
          width: 30,
          borderRadius: 8,
          border: "1px solid rgba(var(--rgb-silver), 0.28)",
          background: open ? "rgba(var(--rgb-silver), 0.16)" : "rgba(var(--rgb-silver), 0.07)",
          color: "var(--color-silver)",
          cursor: "pointer",
          fontSize: 11,
        }}
      >
        ▾
      </button>
      {open && (
        <div
          role="menu"
          style={{
            position: "absolute",
            right: 0,
            top: 40,
            zIndex: 50,
            minWidth: 220,
            background: "var(--c-141417)",
            border: "1px solid var(--c-27272e)",
            borderRadius: 8,
            padding: 6,
            boxShadow: "0 8px 24px rgba(var(--rgb-shade), calc(0.35 * var(--shade-k)))",
            display: "grid",
            gap: 2,
          }}
        >
          {terminals.length === 0 && (
            <div style={{ fontSize: 12, color: "var(--c-94a3b8)", padding: "6px 8px" }}>No terminals</div>
          )}
          {terminals.map((t) => (
            <button
              key={t.id}
              role="menuitem"
              type="button"
              disabled={opening !== null}
              onClick={() => openDoor(t)}
              style={{
                display: "flex",
                alignItems: "center",
                gap: 8,
                padding: "7px 10px",
                borderRadius: 6,
                border: "none",
                background: "transparent",
                color: "var(--c-e2e8f0)",
                fontSize: 13,
                textAlign: "left",
                cursor: opening !== null ? "progress" : "pointer",
              }}
              onMouseEnter={(e) => (e.currentTarget.style.background = "var(--c-0c0c0e)")}
              onMouseLeave={(e) => (e.currentTarget.style.background = "transparent")}
            >
              <span
                style={{
                  width: 7,
                  height: 7,
                  borderRadius: "50%",
                  background: t.connected ? "var(--c-22c55e)" : "var(--c-6b7280)",
                  flexShrink: 0,
                }}
              />
              <span style={{ flex: 1 }}>{t.name}</span>
              <span style={{ fontSize: 11, color: "var(--c-94a3b8)" }}>
                {opening === t.id ? "Opening..." : t.is_enroll_default ? "default" : ""}
              </span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

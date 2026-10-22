import { useEffect, useState } from "react";
import { catalogUsage } from "../api/tauri";

type Kind = "membership" | "addon" | "drop_in";

const WHAT: Record<Kind, { item: string; record: (n: number) => string }> = {
  membership: { item: "membership plan", record: (n) => (n === 1 ? "member is on" : "members are on") },
  addon: { item: "add-on", record: (n) => (n === 1 ? "subscription uses" : "subscriptions use") },
  drop_in: { item: "drop-in service", record: (n) => (n === 1 ? "drop-in was recorded for" : "drop-ins were recorded for") },
};

/**
 * Delete confirmation for a plan, add-on or drop-in service that checks first.
 *
 * Anything with history cannot be deleted (the payments and reports depend on it),
 * so instead of offering a Delete that is bound to fail, the dialog says how much
 * uses it and offers to mark it inactive, which stops it being sold and keeps the
 * history.
 */
export default function CatalogDeleteModal({
  kind,
  id,
  name,
  isActive,
  onClose,
  onDelete,
  onDeactivate,
}: {
  kind: Kind;
  id: number;
  name: string;
  isActive: boolean;
  onClose: () => void;
  /** Deletes the item; throws on failure. */
  onDelete: () => Promise<void>;
  /** Marks the item inactive; throws on failure. */
  onDeactivate: () => Promise<void>;
}) {
  const [usage, setUsage] = useState<{ total: number; active: number } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    catalogUsage(kind, id)
      .then((u) => !cancelled && setUsage(u))
      // If the count cannot be read, fall back to a plain delete; the server still
      // refuses anything in use.
      .catch(() => !cancelled && setUsage({ total: 0, active: 0 }));
    return () => {
      cancelled = true;
    };
  }, [kind, id]);

  const act = async (fn: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await fn();
      onClose();
    } catch (e) {
      setError(String((e as { message?: string })?.message ?? e));
      setBusy(false);
    }
  };

  const inUse = (usage?.total ?? 0) > 0;
  const w = WHAT[kind];

  return (
    <div className="modal-backdrop" onClick={busy ? undefined : onClose}>
      <div
        className="modal"
        onClick={(e) => e.stopPropagation()}
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 14,
          padding: "22px 24px",
          maxWidth: 420,
          width: "100%",
          boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.7 * var(--shade-k)))",
          display: "grid",
          gap: 12,
        }}
      >
        <h3 style={{ margin: 0, fontSize: 16.5, fontWeight: 700, color: "var(--c-ffffff)" }}>
          {usage === null ? "Checking…" : inUse ? `Can't delete ${name}` : `Delete ${name}?`}
        </h3>

        {usage !== null && (
          <p style={{ margin: 0, fontSize: 13, color: "var(--c-94a3b8)", lineHeight: 1.6 }}>
            {inUse ? (
              <>
                <strong style={{ color: "var(--c-e2e8f0)" }}>{usage.total}</strong> {w.record(usage.total)} this {w.item}
                {kind !== "drop_in" && usage.active > 0 && (
                  <>
                    {" "}
                    (<strong style={{ color: "var(--c-e2e8f0)" }}>{usage.active}</strong> still active)
                  </>
                )}
                . Deleting it would break their history and payment records.{" "}
                {isActive
                  ? "Mark it inactive instead: it stops being offered, and everything recorded stays."
                  : "It is already inactive, so it is no longer offered."}
              </>
            ) : (
              <>Nothing uses this {w.item} yet, so it can be deleted. This can't be undone.</>
            )}
          </p>
        )}

        {error && <div style={{ fontSize: 12.5, color: "var(--c-fca5a5)" }}>{error}</div>}

        <div style={{ display: "flex", justifyContent: "flex-end", gap: 8, marginTop: 4 }}>
          <button type="button" className="button ghost" onClick={onClose} disabled={busy} style={{ fontSize: 13 }}>
            {inUse && !isActive ? "Close" : "Cancel"}
          </button>
          {usage !== null &&
            (inUse ? (
              isActive && (
                <button
                  type="button"
                  className="button"
                  disabled={busy}
                  onClick={() => act(onDeactivate)}
                  style={{ fontSize: 13, fontWeight: 600 }}
                >
                  {busy ? "Saving…" : "Mark inactive"}
                </button>
              )
            ) : (
              <button
                type="button"
                className="button"
                disabled={busy}
                onClick={() => act(onDelete)}
                style={{ fontSize: 13, fontWeight: 600, background: "var(--c-ef4444)", borderColor: "var(--c-ef4444)", color: "var(--c-ffffff)" }}
              >
                {busy ? "Deleting…" : "Delete"}
              </button>
            ))}
        </div>
      </div>
    </div>
  );
}

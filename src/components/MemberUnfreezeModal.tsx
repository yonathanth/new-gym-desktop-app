import { useEffect, useState } from "react";
import {
  unfreezeMember,
  memberSubscriptionList,
  memberSubscriptionUnfreeze,
  type MemberAdditionalSubscriptionDto,
} from "../api/tauri";
import { EarlyUnfreezeNote } from "./FreezeAdvisory";

interface Props {
  open: boolean;
  onClose: () => void;
  member: { id: number; full_name: string } | null;
  onUnfrozen: (summary: { addonsUnfrozen: number }) => void;
}

/**
 * Unfreezes a member's membership and, optionally, the add-on subscriptions that
 * are frozen alongside it. Mirrors the "also freeze add-ons" option on freezing.
 */
export default function MemberUnfreezeModal({ open, onClose, member, onUnfrozen }: Props) {
  const [frozenAddons, setFrozenAddons] = useState<MemberAdditionalSubscriptionDto[]>([]);
  const [unfreezeAddons, setUnfreezeAddons] = useState(true);
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [loadingAddons, setLoadingAddons] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const memberId = member?.id ?? null;

  useEffect(() => {
    if (!open || memberId == null) return;
    setError(null);
    setUnfreezeAddons(true);
    setLoadingAddons(true);
    memberSubscriptionList(memberId)
      .then((subs) => {
        const frozen = (Array.isArray(subs) ? subs : []).filter((s) => s.status === "frozen");
        setFrozenAddons(frozen);
        setSelected(new Set(frozen.map((s) => s.id)));
      })
      .catch(() => {
        setFrozenAddons([]);
        setSelected(new Set());
      })
      .finally(() => setLoadingAddons(false));
  }, [open, memberId]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !saving) onClose();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [open, saving, onClose]);

  if (!open || !member) return null;

  const toUnfreeze = unfreezeAddons ? frozenAddons.filter((s) => selected.has(s.id)) : [];

  const toggleOne = (id: number) =>
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const handleConfirm = async () => {
    setSaving(true);
    setError(null);
    try {
      try {
        await unfreezeMember(member.id, { extend_subscription: true });
      } catch (e: any) {
        const msg = e?.message || (typeof e === "string" ? e : "");
        // Already active: still let the add-ons be unfrozen.
        if (!msg.includes("Only frozen members can be unfrozen")) throw e;
      }
      if (toUnfreeze.length > 0) {
        await Promise.all(toUnfreeze.map((s) => memberSubscriptionUnfreeze(s.id)));
      }
      onUnfrozen({ addonsUnfrozen: toUnfreeze.length });
      onClose();
    } catch (e: any) {
      setError(e?.message || (typeof e === "string" ? e : "Failed to unfreeze member"));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={() => !saving && onClose()} style={{ zIndex: 9999, padding: 16 }}>
      <div
        onClick={(e) => e.stopPropagation()}
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 12,
          width: "100%",
          maxWidth: 460,
          maxHeight: "90vh",
          display: "flex",
          flexDirection: "column",
          overflow: "hidden",
          boxShadow: "0 20px 40px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
        }}
      >
        <div
          style={{
            padding: "16px 20px",
            borderBottom: "1px solid var(--c-27272e)",
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
          }}
        >
          <div style={{ minWidth: 0 }}>
            <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>Unfreeze Member</h3>
            <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
              {member.full_name} (#{member.id})
            </span>
          </div>
          <button
            type="button"
            className="button ghost"
            onClick={onClose}
            disabled={saving}
            style={{ padding: "4px 8px", fontSize: 13, color: "var(--c-94a3b8)" }}
          >
            ✕
          </button>
        </div>

        <div style={{ overflowY: "auto", padding: "18px 20px", display: "flex", flexDirection: "column", gap: 14 }}>
          {error && (
            <div
              style={{
                background: "rgba(239, 68, 68, 0.1)",
                border: "1px solid rgba(239, 68, 68, 0.3)",
                color: "var(--c-f87171)",
                padding: "8px 12px",
                borderRadius: 6,
                fontSize: 12.5,
              }}
            >
              {error}
            </div>
          )}

          <p style={{ margin: 0, color: "var(--c-cbd5e1)", fontSize: 13, lineHeight: 1.5 }}>
            The membership will be extended by the days it spent frozen.
          </p>

          {/* Advisory: the plan's minimum freeze, and each add-on's own. */}
          <EarlyUnfreezeNote memberId={member.id} label={toUnfreeze.length > 0 ? "Membership" : undefined} />
          {toUnfreeze.map((s) => (
            <EarlyUnfreezeNote key={s.id} memberId={member.id} subscriptionId={s.id} label={s.service_name} />
          ))}

          {loadingAddons ? (
            <div style={{ fontSize: 12, color: "var(--c-64748b)" }}>Checking add-on subscriptions…</div>
          ) : frozenAddons.length > 0 ? (
            <div style={{ padding: "12px 14px", background: "var(--c-181820)", border: "1px solid var(--c-27272e)", borderRadius: 8 }}>
              <label style={{ display: "flex", alignItems: "flex-start", gap: 10, cursor: "pointer" }}>
                <input
                  type="checkbox"
                  checked={unfreezeAddons}
                  onChange={(e) => setUnfreezeAddons(e.target.checked)}
                  style={{ width: 16, height: 16, accentColor: "var(--c-ffffff)", marginTop: 2, cursor: "pointer" }}
                />
                <div>
                  <div style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>
                    Also unfreeze frozen add-on subscriptions ({frozenAddons.length})
                  </div>
                  <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 2 }}>
                    Each add-on is extended by its own frozen days.
                  </div>
                </div>
              </label>
              {unfreezeAddons && frozenAddons.length > 1 && (
                <div style={{ display: "grid", gap: 6, marginTop: 10, paddingLeft: 26 }}>
                  {frozenAddons.map((s) => (
                    <label key={s.id} style={{ display: "flex", alignItems: "center", gap: 8, cursor: "pointer", fontSize: 12.5, color: "var(--c-e2e8f0)" }}>
                      <input
                        type="checkbox"
                        checked={selected.has(s.id)}
                        onChange={() => toggleOne(s.id)}
                        style={{ width: 14, height: 14, accentColor: "var(--c-ffffff)", cursor: "pointer" }}
                      />
                      <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                        {s.service_name}
                      </span>
                    </label>
                  ))}
                </div>
              )}
              {unfreezeAddons && frozenAddons.length === 1 && (
                <div style={{ fontSize: 12, color: "var(--c-cbd5e1)", marginTop: 8, paddingLeft: 26 }}>
                  {frozenAddons[0].service_name}
                </div>
              )}
            </div>
          ) : (
            <div style={{ fontSize: 12, color: "var(--c-64748b)" }}>No frozen add-on subscriptions.</div>
          )}
        </div>

        <div
          style={{
            display: "flex",
            justifyContent: "flex-end",
            gap: 10,
            padding: "12px 20px",
            borderTop: "1px solid var(--c-27272e)",
          }}
        >
          <button type="button" className="button ghost" onClick={onClose} disabled={saving} style={{ padding: "8px 16px" }}>
            Cancel
          </button>
          <button
            type="button"
            className="button"
            onClick={handleConfirm}
            disabled={saving || loadingAddons}
            style={{ padding: "8px 20px", fontWeight: 700 }}
          >
            {saving
              ? "Unfreezing..."
              : toUnfreeze.length > 0
              ? `Unfreeze Member & ${toUnfreeze.length} Add-on${toUnfreeze.length === 1 ? "" : "s"}`
              : "Unfreeze Member"}
          </button>
        </div>
      </div>
    </div>
  );
}

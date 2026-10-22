import { useEffect, useState } from "react";
import {
  staffRoleCreate,
  staffRoleDelete,
  staffRoleList,
  staffRoleUpdate,
  type StaffRoleDto,
} from "../api/tauri";
import { invalidateTrainerCache } from "./TrainerSelect";

/**
 * The role list the staff form offers. Renaming a role moves everyone holding it;
 * a role in use cannot be deleted. "Trainer role" decides who appears wherever a
 * trainer is picked.
 */
export default function StaffRolesModal({ onClose }: { onClose: () => void }) {
  const [roles, setRoles] = useState<StaffRoleDto[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [editing, setEditing] = useState<number | null>(null);
  const [draftName, setDraftName] = useState("");
  const [newName, setNewName] = useState("");
  const [newIsTrainer, setNewIsTrainer] = useState(false);

  const load = async () => {
    try {
      setRoles(await staffRoleList());
    } catch (e) {
      setError(String((e as { message?: string })?.message ?? e));
    }
  };

  useEffect(() => {
    load();
  }, []);

  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await fn();
      invalidateTrainerCache();
      await load();
    } catch (e) {
      setError(String((e as { message?: string })?.message ?? e));
    } finally {
      setBusy(false);
    }
  };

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
          maxWidth: 480,
          width: "100%",
          maxHeight: "85vh",
          display: "flex",
          flexDirection: "column",
          overflow: "hidden",
          boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.7 * var(--shade-k)))",
        }}
      >
        <div style={{ padding: "20px 24px 12px" }}>
          <h3 style={{ margin: 0, fontSize: 16.5, fontWeight: 700, color: "var(--c-ffffff)" }}>Roles &amp; positions</h3>
          <p style={{ margin: "4px 0 0", fontSize: 12.5, color: "var(--c-94a3b8)", lineHeight: 1.5 }}>
            What the staff form offers. Trainer roles decide who can be assigned as a trainer.
          </p>
        </div>

        {error && <div style={{ padding: "0 24px 8px", fontSize: 12.5, color: "var(--c-fca5a5)" }}>{error}</div>}

        <div style={{ padding: "0 24px", overflowY: "auto", display: "grid", gap: 6 }}>
          {roles.map((r) => (
            <div
              key={r.id}
              style={{
                display: "flex",
                alignItems: "center",
                gap: 10,
                padding: "8px 10px",
                borderRadius: 10,
                background: "var(--c-0c0c0e)",
                border: "1px solid var(--c-27272e)",
              }}
            >
              {editing === r.id ? (
                <input
                  className="input"
                  autoFocus
                  value={draftName}
                  onChange={(e) => setDraftName(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") run(() => staffRoleUpdate(r.id, draftName, r.is_trainer)).then(() => setEditing(null));
                    if (e.key === "Escape") setEditing(null);
                  }}
                  style={{ flex: 1, fontSize: 13, padding: "5px 8px" }}
                />
              ) : (
                <div style={{ flex: 1, minWidth: 0, display: "grid" }}>
                  <span style={{ fontSize: 13.5, fontWeight: 600, color: "var(--c-ffffff)" }}>{r.name}</span>
                  <span style={{ fontSize: 11, color: "var(--c-64748b)" }}>
                    {r.staff_count === 0 ? "No one yet" : `${r.staff_count} staff`}
                  </span>
                </div>
              )}

              <button
                type="button"
                disabled={busy}
                onClick={() => run(() => staffRoleUpdate(r.id, r.name, !r.is_trainer))}
                title="Holders of a trainer role can be assigned as trainers"
                style={{
                  fontSize: 11,
                  fontWeight: 600,
                  padding: "3px 9px",
                  borderRadius: 999,
                  cursor: "pointer",
                  border: `1px solid ${r.is_trainer ? "var(--c-e2e8f0)" : "var(--c-2e2e36)"}`,
                  background: r.is_trainer ? "var(--c-e2e8f0)" : "transparent",
                  color: r.is_trainer ? "var(--c-09090b)" : "var(--c-94a3b8)",
                }}
              >
                Trainer
              </button>

              {editing === r.id ? (
                <button
                  type="button"
                  className="button"
                  disabled={busy}
                  onClick={() => run(() => staffRoleUpdate(r.id, draftName, r.is_trainer)).then(() => setEditing(null))}
                  style={{ fontSize: 11.5, padding: "4px 10px" }}
                >
                  Save
                </button>
              ) : (
                <button
                  type="button"
                  className="button ghost"
                  disabled={busy}
                  onClick={() => {
                    setEditing(r.id);
                    setDraftName(r.name);
                  }}
                  style={{ fontSize: 11.5, padding: "4px 10px" }}
                >
                  Rename
                </button>
              )}
              <button
                type="button"
                disabled={busy || r.staff_count > 0}
                onClick={() => run(() => staffRoleDelete(r.id))}
                title={r.staff_count > 0 ? "Move its staff to another role first" : "Delete role"}
                style={{
                  width: 26,
                  height: 26,
                  borderRadius: "50%",
                  border: "none",
                  background: "transparent",
                  color: r.staff_count > 0 ? "var(--c-334155)" : "var(--c-94a3b8)",
                  cursor: r.staff_count > 0 ? "not-allowed" : "pointer",
                  fontSize: 15,
                }}
              >
                ×
              </button>
            </div>
          ))}
        </div>

        {/* Add a role */}
        <div style={{ padding: "14px 24px", borderTop: "1px solid var(--c-1f1f26)", marginTop: 12, display: "flex", gap: 8, alignItems: "center" }}>
          <input
            className="input"
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            placeholder="New role, e.g. Yoga Instructor"
            style={{ flex: 1, fontSize: 13 }}
            onKeyDown={(e) => {
              if (e.key === "Enter" && newName.trim()) {
                run(() => staffRoleCreate(newName, newIsTrainer)).then(() => {
                  setNewName("");
                  setNewIsTrainer(false);
                });
              }
            }}
          />
          <label style={{ display: "flex", alignItems: "center", gap: 5, fontSize: 12, color: "var(--c-cbd5e1)", cursor: "pointer" }}>
            <input type="checkbox" checked={newIsTrainer} onChange={(e) => setNewIsTrainer(e.target.checked)} />
            Trainer
          </label>
          <button
            type="button"
            className="button"
            disabled={busy || !newName.trim()}
            onClick={() =>
              run(() => staffRoleCreate(newName, newIsTrainer)).then(() => {
                setNewName("");
                setNewIsTrainer(false);
              })
            }
            style={{ fontSize: 12.5 }}
          >
            Add
          </button>
        </div>

        <div style={{ padding: "0 24px 18px", display: "flex", justifyContent: "flex-end" }}>
          <button type="button" className="button ghost" onClick={onClose} style={{ fontSize: 13 }}>
            Done
          </button>
        </div>
      </div>
    </div>
  );
}

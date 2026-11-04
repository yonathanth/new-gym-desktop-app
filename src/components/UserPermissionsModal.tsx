import { Fragment, useEffect, useMemo, useState } from "react";
import {
  userPermissionsGet,
  userPermissionsSet,
  type UserDto,
  type UserPermissionRow,
} from "../api/tauri";

type Choice = "default" | "grant" | "deny";

const ACTION_LABEL: Record<string, string> = {
  view: "View",
  create: "Create",
  edit: "Edit",
  delete: "Delete",
  approve: "Approve",
  manage: "Manage",
};

/**
 * One person's permissions: their role's defaults, and the admin's exceptions.
 * "Role default" follows the role (and any later change to it); "Allow" and "Deny"
 * pin the answer for this person only. Takes effect the next time they sign in.
 */
export default function UserPermissionsModal({
  user,
  onClose,
  onSaved,
}: {
  user: UserDto;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [rows, setRows] = useState<UserPermissionRow[]>([]);
  const [choices, setChoices] = useState<Record<string, Choice>>({});
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = (data: { rows: UserPermissionRow[] }) => {
    setRows(data.rows);
    setChoices(Object.fromEntries(data.rows.map((r) => [r.key, (r.override ?? "default") as Choice])));
  };

  useEffect(() => {
    setLoading(true);
    userPermissionsGet(user.id)
      .then(load)
      .catch((e) => setError(String(e?.message ?? e)))
      .finally(() => setLoading(false));
  }, [user.id]);

  const areas = useMemo(() => {
    const out: { area: string; rows: UserPermissionRow[] }[] = [];
    for (const r of rows) {
      const group = out.find((g) => g.area === r.area);
      if (group) group.rows.push(r);
      else out.push({ area: r.area, rows: [r] });
    }
    return out;
  }, [rows]);

  const effective = (r: UserPermissionRow) => {
    if (r.admin_only) return false;
    const c = choices[r.key];
    return c === "grant" ? true : c === "deny" ? false : r.role_default;
  };

  const changed = rows.filter((r) => !r.admin_only && (choices[r.key] ?? "default") !== (r.override ?? "default"));

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      const changes: Record<string, "grant" | "deny" | null> = {};
      for (const r of changed) {
        const c = choices[r.key];
        changes[r.key] = c === "default" ? null : c;
      }
      load(await userPermissionsSet(user.id, changes));
      onSaved();
      onClose();
    } catch (e: any) {
      setError(String(e?.message ?? e));
    } finally {
      setSaving(false);
    }
  };

  const resetAll = () => {
    setChoices(Object.fromEntries(rows.map((r) => [r.key, "default" as Choice])));
  };

  return (
    <div className="modal-backdrop" onClick={() => !saving && onClose()}>
      <div
        className="modal"
        onClick={(e) => e.stopPropagation()}
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 12,
          padding: 24,
          maxWidth: 760,
          width: "100%",
          maxHeight: "85vh",
          display: "flex",
          flexDirection: "column",
          boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.8 * var(--shade-k)))",
        }}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 6 }}>
          <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
            Permissions for {user.username}
          </h3>
          <button className="button ghost" onClick={onClose} disabled={saving} style={{ fontSize: 12, padding: "4px 10px" }}>
            Close
          </button>
        </div>
        <p style={{ margin: "0 0 14px", fontSize: 12, color: "var(--c-94a3b8)" }}>
          "Role default" follows the {user.role} role. Allow or Deny overrides it for this person only. Changes apply
          the next time they sign in.
        </p>

        {error && (
          <div style={{ marginBottom: 12, fontSize: 13, color: "var(--c-f87171)" }}>{error}</div>
        )}

        <div style={{ overflowY: "auto", flex: 1, border: "1px solid var(--c-1f1f26)", borderRadius: 8 }}>
          {loading ? (
            <div style={{ padding: 20, fontSize: 13, color: "var(--c-94a3b8)" }}>Loading…</div>
          ) : (
            <table style={{ width: "100%", borderCollapse: "collapse", fontSize: 13 }}>
              <thead>
                <tr style={{ textAlign: "left", color: "var(--c-94a3b8)", fontSize: 11, textTransform: "uppercase" }}>
                  <th style={{ padding: "8px 12px" }}>Permission</th>
                  <th style={{ padding: "8px 12px" }}>Type</th>
                  <th style={{ padding: "8px 12px" }}>Role default</th>
                  <th style={{ padding: "8px 12px" }}>Setting</th>
                  <th style={{ padding: "8px 12px" }}>Result</th>
                </tr>
              </thead>
              <tbody>
                {areas.map((g) => (
                  <Fragment key={g.area}>
                    <tr>
                      <td
                        colSpan={5}
                        style={{ padding: "10px 12px 4px", fontWeight: 700, color: "var(--c-ffffff)", background: "rgba(var(--rgb-ov), 0.04)" }}
                      >
                        {g.area}
                      </td>
                    </tr>
                    {g.rows.map((r) => (
                      <tr key={r.key} style={{ borderTop: "1px solid var(--c-1f1f26)" }}>
                        <td style={{ padding: "8px 12px", color: "var(--c-cbd5e1)" }}>{r.label}</td>
                        <td style={{ padding: "8px 12px", color: "var(--c-94a3b8)" }}>{ACTION_LABEL[r.action] ?? r.action}</td>
                        <td style={{ padding: "8px 12px", color: "var(--c-94a3b8)" }}>
                          {r.admin_only ? "—" : r.role_default ? "Yes" : "No"}
                        </td>
                        <td style={{ padding: "8px 12px" }}>
                          {r.admin_only ? (
                            <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>Admins only</span>
                          ) : (
                            <select
                              className="select"
                              value={choices[r.key] ?? "default"}
                              disabled={saving}
                              onChange={(e) => setChoices((c) => ({ ...c, [r.key]: e.target.value as Choice }))}
                              style={{ width: "auto", fontSize: 12, padding: "4px 8px" }}
                            >
                              <option value="default">Role default</option>
                              <option value="grant">Allow</option>
                              <option value="deny">Deny</option>
                            </select>
                          )}
                        </td>
                        <td
                          style={{
                            padding: "8px 12px",
                            fontWeight: 600,
                            color: effective(r) ? "var(--c-4ade80)" : "var(--c-f87171)",
                          }}
                        >
                          {effective(r) ? "Allowed" : "Not allowed"}
                        </td>
                      </tr>
                    ))}
                  </Fragment>
                ))}
              </tbody>
            </table>
          )}
        </div>

        <div style={{ display: "flex", justifyContent: "space-between", gap: 8, marginTop: 16 }}>
          <button className="button ghost" onClick={resetAll} disabled={saving || loading} style={{ fontSize: 13 }}>
            Reset to role defaults
          </button>
          <div style={{ display: "flex", gap: 8 }}>
            <button className="button ghost" onClick={onClose} disabled={saving} style={{ fontSize: 13 }}>
              Cancel
            </button>
            <button className="button" onClick={save} disabled={saving || loading || changed.length === 0} style={{ fontSize: 13 }}>
              {saving ? "Saving…" : `Save${changed.length ? ` (${changed.length})` : ""}`}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

import { useCallback, useEffect, useState } from "react";
import { useAuth } from "../AuthContext";
import {
  userList,
  userCreate,
  userUpdate,
  userDelete,
  userUpdateSelf,
  isDefaultAccount,
  isDefaultAdmin,
  type UserDto,
} from "../api/tauri";

/** How each role is named and coloured wherever it is shown to a person. */
const ROLE_LABEL: Record<string, string> = {
  admin: "Manager",
  supervisor: "Supervisor",
  staff: "Staff",
  root: "Developer",
};

const ROLE_COLOUR: Record<string, string> = {
  admin: "var(--c-4ade80)",
  supervisor: "var(--c-fbbf24)",
  staff: "var(--c-38bdf8)",
  root: "var(--c-f87171)",
};

export default function AccountModal({
  open,
  onClose,
}: {
  open: boolean;
  onClose: () => void;
}) {
  const { currentUser, isManager, can, setCurrentUser, logout } = useAuth();
  const canManageStaff = can("users.manage");

  // Self account state
  const [selfUsername, setSelfUsername] = useState<string>("");
  const [selfOldPin, setSelfOldPin] = useState<string>("");
  const [selfPin, setSelfPin] = useState<string>("");
  const [selfSaving, setSelfSaving] = useState<boolean>(false);

  // Admin user management state
  const [users, setUsers] = useState<UserDto[]>([]);
  const [loadingUsers, setLoadingUsers] = useState<boolean>(false);
  const [showAddUserModal, setShowAddUserModal] = useState<boolean>(false);
  const [editingUser, setEditingUser] = useState<UserDto | null>(null);
  const [formUsername, setFormUsername] = useState<string>("");
  const [formRole, setFormRole] = useState<"admin" | "supervisor" | "staff">("staff");
  const [formPin, setFormPin] = useState<string>("");
  const [formSaving, setFormSaving] = useState<boolean>(false);

  const [error, setError] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);

  const showToastMsg = (msg: string) => {
    setToast(msg);
    setTimeout(() => setToast(null), 3500);
  };

  const fetchUsers = useCallback(async () => {
    if (!canManageStaff) return;
    setLoadingUsers(true);
    try {
      const list = await userList();
      setUsers(list);
    } catch (e: any) {
      setError(e?.message || "Failed to load users");
    } finally {
      setLoadingUsers(false);
    }
  }, [canManageStaff, isManager]);

  useEffect(() => {
    if (open) {
      if (currentUser) {
        setSelfUsername(currentUser.username);
        setSelfOldPin("");
        setSelfPin("");
      }
      if (canManageStaff) {
        fetchUsers();
      }
      setError(null);
    }
  }, [open, currentUser, canManageStaff, fetchUsers]);

  if (!open) return null;

  const handleSelfSave = async () => {
    if (!currentUser) return;
    if (!selfUsername.trim()) {
      setError("Username cannot be empty");
      return;
    }
    if (selfPin.trim()) {
      if (selfPin.trim().length !== 4) {
        setError("New PIN must be exactly 4 digits");
        return;
      }
      if (!selfOldPin.trim() || selfOldPin.trim().length !== 4) {
        setError("Please enter your current 4-digit PIN to set a new PIN");
        return;
      }
    }

    setError(null);
    setSelfSaving(true);
    try {
      const updated = await userUpdateSelf(currentUser.id, {
        username: selfUsername.trim(),
        old_pin: selfOldPin.trim() || undefined,
        pin: selfPin.trim() || undefined,
      });
      setCurrentUser(updated);
      setSelfOldPin("");
      setSelfPin("");
      showToastMsg("Credentials updated successfully");
      if (isManager) {
        await fetchUsers();
      }
    } catch (e: any) {
      setError(e?.message || "Failed to update profile");
    } finally {
      setSelfSaving(false);
    }
  };

  const handleLockApp = () => {
    logout();
    onClose();
    window.dispatchEvent(new CustomEvent("app:lock"));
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
          padding: 24,
          maxWidth: canManageStaff ? 720 : 460,
          width: "100%",
          maxHeight: "90vh",
          overflowY: "auto",
          boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.8 * var(--shade-k)))",
          boxSizing: "border-box",
        }}
      >
        {/* Header */}
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            marginBottom: 20,
            paddingBottom: 14,
            borderBottom: "1px solid var(--c-27272e)",
          }}
        >
          <div>
            <h3 style={{ margin: 0, fontSize: 18, fontWeight: 700, color: "var(--c-ffffff)" }}>
              {canManageStaff ? "Account & User Management" : "My Account Profile"}
            </h3>
            <p style={{ margin: "4px 0 0", fontSize: 12.5, color: "var(--c-94a3b8)" }}>
              Logged in as <strong style={{ color: "var(--c-ffffff)" }}>{currentUser?.username}</strong> (
              <span style={{ color: ROLE_COLOUR[currentUser?.role ?? "staff"] ?? "var(--c-38bdf8)", textTransform: "capitalize" }}>
                {ROLE_LABEL[currentUser?.role ?? "staff"] ?? "Staff"}
              </span>
              )
            </p>
          </div>

          <button
            onClick={onClose}
            style={{
              background: "none",
              border: "none",
              color: "var(--c-94a3b8)",
              cursor: "pointer",
              fontSize: 16,
              padding: "4px 8px",
            }}
          >
            ✕
          </button>
        </div>

        {/* Notifications */}
        {toast && (
          <div
            style={{
              background: "rgba(34, 197, 94, 0.12)",
              border: "1px solid rgba(34, 197, 94, 0.3)",
              borderRadius: 6,
              padding: "8px 12px",
              color: "var(--c-4ade80)",
              fontSize: 13,
              marginBottom: 16,
            }}
          >
            {toast}
          </div>
        )}

        {error && (
          <div
            style={{
              background: "rgba(239, 68, 68, 0.12)",
              border: "1px solid rgba(239, 68, 68, 0.3)",
              borderRadius: 6,
              padding: "8px 12px",
              color: "var(--c-f87171)",
              fontSize: 13,
              marginBottom: 16,
            }}
          >
            {error}
          </div>
        )}

        {/* Self Profile Section */}
        <div
          style={{
            background: "var(--c-0c0c0e)",
            border: "1px solid var(--c-27272e)",
            borderRadius: 8,
            padding: 16,
            marginBottom: canManageStaff ? 20 : 16,
          }}
        >
          <div style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)", marginBottom: 12 }}>
            Update My Login Credentials
          </div>

          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 12 }}>
            <div>
              <label className="label" style={{ marginTop: 0, marginBottom: 4 }}>Username</label>
              <input
                className="input"
                value={selfUsername}
                onChange={(e) => setSelfUsername(e.target.value)}
                style={{ background: "var(--c-141417)", borderColor: "var(--c-27272e)", fontSize: 13 }}
              />
            </div>
            <div>
              <label className="label" style={{ marginTop: 0, marginBottom: 4 }}>Current PIN</label>
              <input
                className="input"
                type="password"
                placeholder="Current PIN"
                value={selfOldPin}
                onChange={(e) => setSelfOldPin(e.target.value.replace(/\D/g, "").slice(0, 4))}
                maxLength={4}
                style={{
                  background: "var(--c-141417)",
                  borderColor: "var(--c-27272e)",
                  letterSpacing: "0.2em",
                  textAlign: "center",
                  fontSize: 14,
                }}
              />
            </div>
            <div>
              <label className="label" style={{ marginTop: 0, marginBottom: 4 }}>New 4-Digit PIN</label>
              <input
                className="input"
                type="password"
                placeholder="New PIN (optional)"
                value={selfPin}
                onChange={(e) => setSelfPin(e.target.value.replace(/\D/g, "").slice(0, 4))}
                maxLength={4}
                style={{
                  background: "var(--c-141417)",
                  borderColor: "var(--c-27272e)",
                  letterSpacing: "0.2em",
                  textAlign: "center",
                  fontSize: 14,
                }}
              />
            </div>
          </div>

          <div style={{ display: "flex", justifyContent: "flex-end", marginTop: 12 }}>
            <button
              className="button"
              disabled={selfSaving}
              onClick={handleSelfSave}
              style={{ fontSize: 12.5, padding: "6px 14px" }}
            >
              {selfSaving ? "Saving..." : "Save My Profile"}
            </button>
          </div>
        </div>

        {/* Manager and supervisor view: the accounts they may manage. */}
        {canManageStaff && (
          <div
            style={{
              background: "var(--c-0c0c0e)",
              border: "1px solid var(--c-27272e)",
              borderRadius: 8,
              padding: 16,
              marginBottom: 16,
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 12 }}>
              <span style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>
                All System Users ({users.length})
              </span>
              <button
                className="button ghost"
                onClick={() => {
                  setEditingUser(null);
                  setFormUsername("");
                  setFormRole("staff");
                  setFormPin("");
                  setError(null);
                  setShowAddUserModal(true);
                }}
                style={{ fontSize: 12, padding: "4px 10px" }}
              >
                + Add User
              </button>
            </div>

            {loadingUsers ? (
              <div style={{ textAlign: "center", padding: "20px 0", color: "var(--c-94a3b8)", fontSize: 12 }}>
                Loading users...
              </div>
            ) : (
              <div style={{ overflowX: "auto" }}>
                <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left", fontSize: 12.5 }}>
                  <thead>
                    <tr style={{ borderBottom: "1px solid var(--c-27272e)", color: "var(--c-94a3b8)" }}>
                      <th style={{ padding: "8px 10px", fontWeight: 600 }}>Username</th>
                      <th style={{ padding: "8px 10px", fontWeight: 600 }}>Role</th>
                      <th style={{ padding: "8px 10px", fontWeight: 600, textAlign: "right" }}>Action</th>
                    </tr>
                  </thead>
                  <tbody>
                    {users.map((u) => {
                      const isUserAdmin = u.role === "admin";
                      return (
                        <tr key={u.id} style={{ borderBottom: "1px solid var(--c-1f1f26)" }}>
                          <td style={{ padding: "10px", color: "var(--c-ffffff)", fontWeight: 600 }}>
                            {u.username}
                            {currentUser?.id === u.id && (
                              <span style={{ marginLeft: 6, fontSize: 11, color: "var(--c-94a3b8)", fontWeight: 400 }}>
                                (You)
                              </span>
                            )}
                          </td>
                          <td style={{ padding: "10px" }}>
                            <span
                              style={{
                                display: "inline-block",
                                padding: "2px 8px",
                                borderRadius: 4,
                                fontSize: 11,
                                fontWeight: 700,
                                textTransform: "uppercase",
                                background: isUserAdmin ? "rgba(var(--rgb-green), 0.15)" : "rgba(var(--rgb-sky), 0.15)",
                                color: isUserAdmin ? "var(--c-4ade80)" : "var(--c-38bdf8)",
                                border: `1px solid ${isUserAdmin ? "rgba(var(--rgb-green), 0.3)" : "rgba(var(--rgb-sky), 0.3)"}`,
                              }}
                            >
                              {isUserAdmin ? "Manager" : "Staff"}
                            </span>
                          </td>
                          <td style={{ padding: "10px", textAlign: "right" }}>
                            <div style={{ display: "inline-flex", gap: 6 }}>
                              <button
                                className="button ghost"
                                onClick={() => {
                                  setEditingUser(u);
                                  setFormUsername(u.username);
                                  setFormRole(u.role as "admin" | "supervisor" | "staff");
                                  setFormPin("");
                                  setError(null);
                                  setShowAddUserModal(true);
                                }}
                                style={{ padding: "3px 8px", fontSize: 11.5 }}
                              >
                                Edit / PIN
                              </button>
                              {!isDefaultAdmin(u.username) && (
                              <button
                                className="button ghost"
                                onClick={async () => {
                                  if (confirm(`Delete user '${u.username}'?`)) {
                                    try {
                                      await userDelete(u.id);
                                      showToastMsg(`User '${u.username}' deleted`);
                                      await fetchUsers();
                                    } catch (e: any) {
                                      setError(e?.message || "Failed to delete user");
                                    }
                                  }
                                }}
                                style={{ padding: "3px 8px", fontSize: 11.5, color: "var(--c-f87171)", borderColor: "rgba(var(--rgb-red), 0.3)" }}
                              >
                                Delete
                              </button>
                              )}
                            </div>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            )}
          </div>
        )}

        {/* Bottom Actions: Lock & Close */}
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginTop: 20 }}>
          <button
            className="button ghost"
            onClick={handleLockApp}
            style={{
              padding: "7px 14px",
              fontSize: 12.5,
              display: "flex",
              alignItems: "center",
              gap: 6,
              color: "var(--c-f87171)",
              borderColor: "rgba(var(--rgb-red), 0.4)",
            }}
          >
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <rect x="3" y="11" width="18" height="11" rx="2" ry="2" />
              <path d="M7 11V7a5 5 0 0 1 10 0v4" />
            </svg>
            Lock / Switch User
          </button>

          <button
            className="button"
            onClick={onClose}
            style={{ padding: "7px 18px", fontSize: 13 }}
          >
            Close
          </button>
        </div>

        {/* Inner Add / Edit User Modal for Manager */}
        {showAddUserModal && (
          <div className="modal-backdrop" onClick={() => !formSaving && setShowAddUserModal(false)}>
            <div
              className="modal"
              onClick={(e) => e.stopPropagation()}
              style={{
                background: "var(--c-141417)",
                border: "1px solid var(--c-27272e)",
                borderRadius: 12,
                padding: 22,
                maxWidth: 400,
                width: "100%",
                boxShadow: "0 20px 50px rgba(var(--rgb-shade), calc(0.9 * var(--shade-k)))",
              }}
            >
              <h4 style={{ margin: "0 0 14px 0", fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
                {editingUser ? `Edit '${editingUser.username}'` : "Add New System User"}
              </h4>

              <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                <div>
                  <label className="label" style={{ marginTop: 0 }}>Username</label>
                  <input
                    className="input"
                    placeholder="e.g. shalops-st"
                    value={formUsername}
                    disabled={!!editingUser && isDefaultAccount(editingUser.username)}
                    onChange={(e) => setFormUsername(e.target.value)}
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  />
                </div>

                <div>
                  <label className="label" style={{ marginTop: 0 }}>Role Permission</label>
                  <select
                    className="select"
                    value={formRole}
                    disabled={!!editingUser && isDefaultAccount(editingUser.username)}
                    onChange={(e) => setFormRole(e.target.value as "admin" | "supervisor" | "staff")}
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  >
                    <option value="admin">Manager (Full Access)</option>
                    <option value="staff">Staff (Limited Access)</option>
                    <option value="supervisor">Supervisor (Staff &amp; Accounts)</option>
                  </select>
                </div>

                <div>
                  <label className="label" style={{ marginTop: 0 }}>
                    {editingUser ? "New 4-Digit PIN (Optional)" : "4-Digit PIN"}
                  </label>
                  <input
                    className="input"
                    type="password"
                    placeholder={editingUser ? "Leave blank to keep" : "••••"}
                    value={formPin}
                    onChange={(e) => setFormPin(e.target.value.replace(/\D/g, "").slice(0, 4))}
                    maxLength={4}
                    style={{
                      background: "var(--c-0c0c0e)",
                      borderColor: "var(--c-27272e)",
                      letterSpacing: "0.2em",
                      textAlign: "center",
                      fontSize: 16,
                    }}
                  />
                </div>

                <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
                  <button
                    className="button ghost"
                    disabled={formSaving}
                    onClick={() => setShowAddUserModal(false)}
                  >
                    Cancel
                  </button>
                  <button
                    className="button"
                    disabled={formSaving}
                    onClick={async () => {
                      if (!formUsername.trim()) {
                        setError("Username is required");
                        return;
                      }
                      if (!editingUser && (!formPin.trim() || formPin.trim().length !== 4)) {
                        setError("4-digit PIN is required");
                        return;
                      }
                      if (editingUser && formPin.trim() && formPin.trim().length !== 4) {
                        setError("PIN must be exactly 4 digits");
                        return;
                      }

                      setError(null);
                      setFormSaving(true);
                      try {
                        if (editingUser) {
                          await userUpdate(editingUser.id, {
                            username: formUsername.trim(),
                            role: formRole,
                            pin: formPin.trim() || undefined,
                          });
                          showToastMsg(`User '${formUsername}' updated`);
                        } else {
                          await userCreate({
                            username: formUsername.trim(),
                            role: formRole,
                            pin: formPin.trim(),
                          });
                          showToastMsg(`User '${formUsername}' created`);
                        }
                        setShowAddUserModal(false);
                        await fetchUsers();
                      } catch (e: any) {
                        setError(e?.message || "Failed to save user");
                      } finally {
                        setFormSaving(false);
                      }
                    }}
                  >
                    {formSaving ? "Saving..." : editingUser ? "Save User" : "Create User"}
                  </button>
                </div>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}

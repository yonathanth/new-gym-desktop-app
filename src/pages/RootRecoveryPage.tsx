import { useEffect, useState } from "react";
import {
  userListAllRoot,
  userUpdateRoot,
  licenseStatus,
  licenseRootSet,
  type UserDto,
  type LicenseStatusDto,
} from "../api/tauri";
import { useAuth } from "../AuthContext";

export default function RootRecoveryPage({ onExit }: { onExit: () => void }) {
  const { logout } = useAuth();
  const [users, setUsers] = useState<UserDto[]>([]);
  const [loadingUsers, setLoadingUsers] = useState<boolean>(true);
  const [editingUser, setEditingUser] = useState<UserDto | null>(null);
  const [editUsername, setEditUsername] = useState<string>("");
  const [editPin, setEditPin] = useState<string>("");
  const [showEditPin, setShowEditPin] = useState<boolean>(false);
  const [savingUser, setSavingUser] = useState<boolean>(false);

  // Licensing state
  const [licenseInfo, setLicenseInfo] = useState<LicenseStatusDto | null>(null);
  const [loadingLicense, setLoadingLicense] = useState<boolean>(true);
  const [licenseMode, setLicenseMode] = useState<"unlimited" | "periodic">("unlimited");
  const [licenseExpDate, setLicenseExpDate] = useState<string>("");
  const [savingLicense, setSavingLicense] = useState<boolean>(false);
  const [copiedCode, setCopiedCode] = useState<boolean>(false);
  const [showLockConfirmModal, setShowLockConfirmModal] = useState<boolean>(false);

  const [error, setError] = useState<string | null>(null);
  const [successMsg, setSuccessMsg] = useState<string | null>(null);

  const fetchUsers = async () => {
    setLoadingUsers(true);
    try {
      const list = await userListAllRoot();
      setUsers(list);
    } catch (e: any) {
      setError(e?.message || "Failed to load accounts");
    } finally {
      setLoadingUsers(false);
    }
  };

  const fetchLicense = async () => {
    setLoadingLicense(true);
    try {
      const st = await licenseStatus();
      setLicenseInfo(st);
      if (st.mode === "periodic") {
        setLicenseMode("periodic");
        if (st.expires_at) {
          setLicenseExpDate(new Date(st.expires_at).toISOString().split("T")[0]);
        }
      } else {
        setLicenseMode("unlimited");
        const d = new Date();
        d.setMonth(d.getMonth() + 1);
        setLicenseExpDate(d.toISOString().split("T")[0]);
      }
    } catch (e: any) {
      console.error("Failed to load license status:", e);
    } finally {
      setLoadingLicense(false);
    }
  };

  useEffect(() => {
    fetchUsers();
    fetchLicense();
  }, []);

  const handleSaveUser = async () => {
    if (!editingUser) return;
    if (!editUsername.trim()) {
      setError("Username cannot be empty");
      return;
    }
    if (editPin.trim() && editPin.trim().length !== 4) {
      setError("PIN must be exactly 4 digits");
      return;
    }

    setError(null);
    setSavingUser(true);
    try {
      await userUpdateRoot(
        editingUser.id,
        editUsername.trim(),
        editPin.trim() || undefined
      );
      setSuccessMsg(`Credentials for '${editUsername.trim()}' updated successfully`);
      setEditingUser(null);
      setEditPin("");
      await fetchUsers();
      setTimeout(() => setSuccessMsg(null), 4000);
    } catch (e: any) {
      setError(e?.message || "Failed to update user");
    } finally {
      setSavingUser(false);
    }
  };

  const handleApplyLicense = async (licensed: boolean) => {
    setError(null);
    setSavingLicense(true);
    try {
      let isoExp: string | undefined = undefined;
      if (licensed && licenseMode === "periodic") {
        if (!licenseExpDate) {
          setError("Please select an expiration date for periodic license");
          setSavingLicense(false);
          return;
        }
        isoExp = new Date(`${licenseExpDate}T23:59:59Z`).toISOString();
      }

      const updated = await licenseRootSet({
        licensed,
        mode: licenseMode,
        expires_at: isoExp || null,
      });
      setLicenseInfo(updated);
      setShowLockConfirmModal(false);
      setSuccessMsg(
        licensed
          ? `License updated successfully (${licenseMode === "unlimited" ? "Unlimited Lifetime" : `Periodic until ${licenseExpDate}`})`
          : "Application locked immediately. Exiting will direct to License Activation."
      );
      setTimeout(() => setSuccessMsg(null), 4500);
    } catch (e: any) {
      setError(e?.message || "Failed to update license");
    } finally {
      setSavingLicense(false);
    }
  };

  const copyInstallationCode = () => {
    if (!licenseInfo?.installation_code) return;
    try {
      const el = document.createElement("textarea");
      el.value = licenseInfo.installation_code;
      el.setAttribute("readonly", "");
      el.style.position = "fixed";
      el.style.left = "-9999px";
      el.style.top = "-9999px";
      document.body.appendChild(el);
      el.select();
      el.setSelectionRange(0, 99999);
      document.execCommand("copy");
      document.body.removeChild(el);
    } catch (e) {
      console.warn("execCommand copy error:", e);
    }

    if (navigator?.clipboard?.writeText) {
      navigator.clipboard.writeText(licenseInfo.installation_code).catch(() => {});
    }

    setCopiedCode(true);
    setTimeout(() => setCopiedCode(false), 2500);
  };

  const handleExit = () => {
    logout();
    onExit();
  };

  return (
    <div
      style={{
        position: "fixed",
        inset: 0,
        overflowY: "auto",
        overflowX: "hidden",
        background: "var(--c-09090b)",
        color: "var(--c-ffffff)",
        userSelect: "none",
        boxSizing: "border-box",
      }}
    >
      <style>{`
        ::-webkit-scrollbar {
          width: 8px;
        }
        ::-webkit-scrollbar-track {
          background: #09090b;
        }
        ::-webkit-scrollbar-thumb {
          background: #27272e;
          border-radius: 4px;
        }
        ::-webkit-scrollbar-thumb:hover {
          background: #3f3f46;
        }
      `}</style>

      <div style={{ maxWidth: 860, width: "100%", margin: "0 auto", padding: "40px 20px 80px" }}>
        {/* Top Header Bar */}
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            marginBottom: 24,
            paddingBottom: 16,
            borderBottom: "1px solid var(--c-27272e)",
          }}
        >
          <div>
            <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
              <div
                style={{
                  width: 32,
                  height: 32,
                  borderRadius: 8,
                  background: "rgba(var(--rgb-amber), 0.12)",
                  border: "1px solid rgba(var(--rgb-amber), 0.25)",
                  display: "grid",
                  placeItems: "center",
                  color: "var(--c-fbbf24)",
                }}
              >
                <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                  <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z" />
                </svg>
              </div>
              <h2 style={{ margin: 0, fontSize: 20, fontWeight: 700, letterSpacing: "-0.02em" }}>
                Developer Root Console
              </h2>
            </div>
            <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)" }}>
              Direct developer controls for credential recovery and license authorization.
            </p>
          </div>

          <button
            className="button ghost"
            onClick={handleExit}
            style={{
              padding: "7px 18px",
              fontSize: 13,
              color: "var(--c-f87171)",
              borderColor: "rgba(var(--rgb-red), 0.35)",
            }}
          >
            Exit
          </button>
        </div>

        {/* Success Alert */}
        {successMsg && (
          <div
            style={{
              background: "rgba(34, 197, 94, 0.12)",
              border: "1px solid rgba(34, 197, 94, 0.3)",
              borderRadius: 8,
              padding: "10px 14px",
              color: "var(--c-4ade80)",
              fontSize: 13,
              marginBottom: 18,
            }}
          >
            {successMsg}
          </div>
        )}

        {/* Error Alert */}
        {error && (
          <div
            style={{
              background: "rgba(239, 68, 68, 0.12)",
              border: "1px solid rgba(239, 68, 68, 0.3)",
              borderRadius: 8,
              padding: "10px 14px",
              color: "var(--c-f87171)",
              fontSize: 13,
              marginBottom: 18,
            }}
          >
            {error}
          </div>
        )}

        <div style={{ display: "flex", flexDirection: "column", gap: 24 }}>
          {/* Card 1: Licensing Management */}
          <div
            style={{
              background: "var(--c-141417)",
              borderRadius: 12,
              padding: "22px 24px",
              border: "1px solid var(--c-27272e)",
              boxShadow: "0 16px 48px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 16 }}>
              <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
                  License & Access Control
                </h3>
                {licenseInfo && (
                  <span
                    style={{
                      fontSize: 11.5,
                      fontWeight: 700,
                      padding: "2px 8px",
                      borderRadius: 4,
                      textTransform: "uppercase",
                      letterSpacing: "0.04em",
                      background: licenseInfo.licensed ? "rgba(34, 197, 94, 0.15)" : "rgba(239, 68, 68, 0.15)",
                      color: licenseInfo.licensed ? "var(--c-4ade80)" : "var(--c-f87171)",
                      border: `1px solid ${licenseInfo.licensed ? "rgba(34, 197, 94, 0.3)" : "rgba(239, 68, 68, 0.3)"}`,
                    }}
                  >
                    {licenseInfo.licensed ? "Licensed / Active" : "Unlicensed / Locked"}
                  </span>
                )}
              </div>

              {licenseInfo?.installation_code && (
                <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                  <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>Device:</span>
                  <code style={{ fontSize: 12, color: "var(--c-cbd5e1)", background: "var(--c-0c0c0e)", padding: "3px 7px", borderRadius: 4, border: "1px solid var(--c-27272e)" }}>
                    {licenseInfo.installation_code}
                  </code>
                  <button
                    type="button"
                    onClick={copyInstallationCode}
                    style={{
                      background: "none",
                      border: "none",
                      color: copiedCode ? "var(--c-4ade80)" : "var(--c-38bdf8)",
                      fontSize: 12,
                      cursor: "pointer",
                      fontWeight: 600,
                      padding: 0,
                    }}
                  >
                    {copiedCode ? "Copied" : "Copy"}
                  </button>
                </div>
              )}
            </div>

            {loadingLicense ? (
              <div style={{ textAlign: "center", padding: "20px 0", color: "var(--c-94a3b8)", fontSize: 13 }}>
                Loading license status...
              </div>
            ) : (
              <div style={{ background: "var(--c-0c0c0e)", borderRadius: 8, border: "1px solid var(--c-27272e)", padding: 18 }}>
                <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(240px, 1fr))", gap: 16, alignItems: "center" }}>
                  {/* License Mode Selection */}
                  <div>
                    <label className="label" style={{ marginTop: 0, marginBottom: 6, fontSize: 12.5 }}>
                      License Type
                    </label>
                    <div style={{ position: "relative" }}>
                      <select
                        className="select"
                        value={licenseMode}
                        onChange={(e) => setLicenseMode(e.target.value as "unlimited" | "periodic")}
                        style={{
                          background: "var(--c-141417)",
                          borderColor: "var(--c-27272e)",
                          height: 40,
                          fontSize: 13,
                          padding: "8px 36px 8px 12px",
                          appearance: "none",
                          WebkitAppearance: "none",
                          width: "100%",
                        }}
                      >
                        <option value="unlimited">Unlimited (Lifetime Access)</option>
                        <option value="periodic">Periodic (Limited Expiration)</option>
                      </select>
                      <div style={{ position: "absolute", right: 10, top: "50%", transform: "translateY(-50%)", pointerEvents: "none", color: "var(--c-94a3b8)" }}>
                        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2"><polyline points="6 9 12 15 18 9" /></svg>
                      </div>
                    </div>
                  </div>

                  {/* Expiration Date (if Periodic) */}
                  {licenseMode === "periodic" ? (
                    <div>
                      <label className="label" style={{ marginTop: 0, marginBottom: 6, fontSize: 12.5 }}>
                        Expiration End Date
                      </label>
                      <input
                        className="input"
                        type="date"
                        value={licenseExpDate}
                        onChange={(e) => setLicenseExpDate(e.target.value)}
                        style={{ background: "var(--c-141417)", borderColor: "var(--c-27272e)", height: 40, fontSize: 13 }}
                      />
                    </div>
                  ) : (
                    <div>
                      <label className="label" style={{ marginTop: 0, marginBottom: 6, fontSize: 12.5 }}>
                        Access Duration
                      </label>
                      <div style={{ height: 40, display: "flex", alignItems: "center", fontSize: 13, color: "var(--c-94a3b8)" }}>
                        Permanent &middot; Never expires
                      </div>
                    </div>
                  )}
                </div>

                {/* Actions */}
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginTop: 18, paddingTop: 14, borderTop: "1px solid var(--c-1f1f26)" }}>
                  <button
                    className="button"
                    disabled={savingLicense}
                    onClick={() => setShowLockConfirmModal(true)}
                    style={{
                      background: "rgba(239, 68, 68, 0.15)",
                      borderColor: "rgba(239, 68, 68, 0.4)",
                      color: "var(--c-f87171)",
                      fontSize: 12.5,
                      padding: "8px 14px",
                    }}
                  >
                    Lock App Right Away
                  </button>

                  <button
                    className="button"
                    disabled={savingLicense}
                    onClick={() => handleApplyLicense(true)}
                    style={{ fontSize: 13, padding: "8px 18px" }}
                  >
                    {savingLicense ? "Saving..." : "Set License"}
                  </button>
                </div>
              </div>
            )}
          </div>

          {/* Card 2: User Account Credentials */}
          <div
            style={{
              background: "var(--c-141417)",
              borderRadius: 12,
              padding: "22px 24px",
              border: "1px solid var(--c-27272e)",
              boxShadow: "0 16px 48px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 16 }}>
              <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
                All System Accounts
              </h3>
              <span style={{ fontSize: 12.5, color: "var(--c-94a3b8)" }}>
                Total Accounts: {users.length}
              </span>
            </div>

            {loadingUsers ? (
              <div style={{ textAlign: "center", padding: "30px 0", color: "var(--c-94a3b8)", fontSize: 13 }}>
                Loading system accounts...
              </div>
            ) : (
              <div style={{ background: "var(--c-0c0c0e)", borderRadius: 8, border: "1px solid var(--c-27272e)", overflow: "hidden" }}>
                <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left", fontSize: 13 }}>
                  <thead>
                    <tr style={{ background: "var(--c-18181b)", color: "var(--c-94a3b8)", borderBottom: "1px solid var(--c-27272e)" }}>
                      <th style={{ padding: "10px 14px", fontWeight: 600 }}>ID</th>
                      <th style={{ padding: "10px 14px", fontWeight: 600 }}>Username</th>
                      <th style={{ padding: "10px 14px", fontWeight: 600 }}>Role</th>
                      <th style={{ padding: "10px 14px", fontWeight: 600 }}>Last Updated</th>
                      <th style={{ padding: "10px 14px", fontWeight: 600, textAlign: "right" }}>Action</th>
                    </tr>
                  </thead>
                  <tbody>
                    {users.map((u) => {
                      const isRoot = u.role === "root";
                      const isAdmin = u.role === "admin";
                      return (
                        <tr key={u.id} style={{ borderBottom: "1px solid var(--c-1f1f26)" }}>
                          <td style={{ padding: "12px 14px", color: "var(--c-64748b)", fontFamily: "monospace" }}>
                            #{u.id}
                          </td>
                          <td style={{ padding: "12px 14px", color: "var(--c-ffffff)", fontWeight: 600 }}>
                            {u.username}
                          </td>
                          <td style={{ padding: "12px 14px", color: "var(--c-cbd5e1)", fontSize: 13 }}>
                            {isRoot ? "Developer Root" : isAdmin ? "Manager" : "Staff"}
                          </td>
                          <td style={{ padding: "12px 14px", color: "var(--c-94a3b8)", fontSize: 12 }}>
                            {u.updated_at ? new Date(u.updated_at).toLocaleString() : "-"}
                          </td>
                          <td style={{ padding: "12px 14px", textAlign: "right" }}>
                            <button
                              className="button ghost"
                              onClick={() => {
                                setEditingUser(u);
                                setEditUsername(u.username);
                                setEditPin("");
                                setShowEditPin(false);
                                setError(null);
                              }}
                              style={{ padding: "5px 12px", fontSize: 12 }}
                            >
                              Reset Credentials
                            </button>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Lock App Confirmation Modal */}
      {showLockConfirmModal && (
        <div className="modal-backdrop" onClick={() => !savingLicense && setShowLockConfirmModal(false)}>
          <div
            className="modal"
            onClick={(e) => e.stopPropagation()}
            style={{
              background: "var(--c-141417)",
              border: "1px solid var(--c-27272e)",
              borderRadius: 14,
              padding: "24px 22px",
              maxWidth: 400,
              width: "100%",
              boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.85 * var(--shade-k)))",
              textAlign: "center",
            }}
          >
            <div
              style={{
                width: 44,
                height: 44,
                borderRadius: "50%",
                background: "rgba(239, 68, 68, 0.15)",
                border: "1px solid rgba(239, 68, 68, 0.3)",
                display: "grid",
                placeItems: "center",
                margin: "0 auto 14px",
                color: "var(--c-f87171)",
              }}
            >
              <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <rect x="3" y="11" width="18" height="11" rx="2" ry="2" />
                <path d="M7 11V7a5 5 0 0 1 10 0v4" />
              </svg>
            </div>

            <h3 style={{ margin: "0 0 8px", fontSize: 17, fontWeight: 700, color: "var(--c-ffffff)" }}>
              Lock System & Invalidate License?
            </h3>
            <p style={{ margin: "0 0 20px", fontSize: 13, color: "var(--c-94a3b8)", lineHeight: 1.5 }}>
              Are you sure you want to lock the application? The entire system will become <strong style={{ color: "var(--c-ffffff)" }}>unlicensed</strong> immediately and will require license token activation.
            </p>

            <div style={{ display: "flex", gap: 10 }}>
              <button
                className="button ghost"
                onClick={() => setShowLockConfirmModal(false)}
                disabled={savingLicense}
                style={{ flex: 1, fontSize: 13 }}
              >
                Cancel
              </button>
              <button
                className="button"
                disabled={savingLicense}
                onClick={() => handleApplyLicense(false)}
                style={{ flex: 1, fontSize: 13, background: "var(--c-dc2626)", borderColor: "var(--c-dc2626)" }}
              >
                {savingLicense ? "Locking..." : "Lock Application Now"}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Edit / Reset Credentials Modal */}
      {editingUser && (
        <div className="modal-backdrop" onClick={() => !savingUser && setEditingUser(null)}>
          <div
            className="modal"
            onClick={(e) => e.stopPropagation()}
            style={{
              background: "var(--c-141417)",
              border: "1px solid var(--c-27272e)",
              borderRadius: 12,
              padding: 24,
              maxWidth: 400,
              width: "100%",
              boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.8 * var(--shade-k)))",
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 16 }}>
              <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
                {editingUser.role === "root"
                  ? "Edit Developer Root Account"
                  : `Reset Credentials for '${editingUser.username}'`}
              </h3>
              <button
                onClick={() => setEditingUser(null)}
                disabled={savingUser}
                style={{ background: "none", border: "none", color: "var(--c-94a3b8)", cursor: "pointer", fontSize: 16 }}
              >
                ✕
              </button>
            </div>

            <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
              <div>
                <label className="label" style={{ marginTop: 0, marginBottom: 5 }}>Username</label>
                <input
                  className="input"
                  value={editUsername}
                  onChange={(e) => setEditUsername(e.target.value)}
                  style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                />
              </div>

              <div>
                <label className="label" style={{ marginTop: 0, marginBottom: 5 }}>
                  New 4-Digit PIN (leave blank to keep current)
                </label>
                <div style={{ position: "relative" }}>
                  <input
                    className="input"
                    type={showEditPin ? "text" : "password"}
                    placeholder="••••"
                    value={editPin}
                    onChange={(e) => setEditPin(e.target.value.replace(/\D/g, "").slice(0, 4))}
                    maxLength={4}
                    style={{
                      background: "var(--c-0c0c0e)",
                      borderColor: "var(--c-27272e)",
                      letterSpacing: "0.25em",
                      textAlign: "center",
                      fontSize: 16,
                      paddingRight: 36,
                    }}
                  />
                  <button
                    type="button"
                    onClick={() => setShowEditPin((s) => !s)}
                    style={{
                      position: "absolute",
                      right: 8,
                      top: "50%",
                      transform: "translateY(-50%)",
                      background: "none",
                      border: "none",
                      color: "var(--c-94a3b8)",
                      cursor: "pointer",
                      padding: 4,
                      display: "flex",
                    }}
                  >
                    {showEditPin ? (
                      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                        <path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19m-6.72-1.07a3 3 0 1 1-4.24-4.24" />
                        <line x1="1" y1="1" x2="23" y2="23" />
                      </svg>
                    ) : (
                      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                        <path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z" />
                        <circle cx="12" cy="12" r="3" />
                      </svg>
                    )}
                  </button>
                </div>
              </div>

              <div style={{ display: "flex", gap: 10, justifyContent: "flex-end", marginTop: 8 }}>
                <button
                  className="button ghost"
                  onClick={() => setEditingUser(null)}
                  disabled={savingUser}
                  style={{ fontSize: 13 }}
                >
                  Cancel
                </button>
                <button
                  className="button"
                  disabled={savingUser}
                  onClick={handleSaveUser}
                  style={{ fontSize: 13 }}
                >
                  {savingUser ? "Saving..." : "Save Credentials"}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

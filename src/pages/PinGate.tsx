import { useEffect, useRef, useState } from "react";
import { userLoginAccounts, type LoginAccount } from "../api/tauri";
import ThemeToggle from "../components/ThemeToggle";
import { useAuth } from "../AuthContext";

export default function PinGate({ onUnlocked }: { onUnlocked: () => void }) {
  const { login } = useAuth();
  const [users, setUsers] = useState<LoginAccount[]>([]);
  const [selectedUsername, setSelectedUsername] = useState<string>("shalops-st");
  const [customUsername, setCustomUsername] = useState<string>("");
  const [defaultAccount, setDefaultAccount] = useState<string | null>(null);
  const [isDropdownOpen, setIsDropdownOpen] = useState<boolean>(false);
  const dropdownRef = useRef<HTMLDivElement>(null);

  const [pin, setPin] = useState<string>("");
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [authenticating, setAuthenticating] = useState<boolean>(false);
  const [showForgotModal, setShowForgotModal] = useState<boolean>(false);

  useEffect(() => {
    (async () => {
      try {
        const savedDefault = localStorage.getItem("default_login_account");
        if (savedDefault) {
          setDefaultAccount(savedDefault);
        }

        const list = await userLoginAccounts();
        setUsers(list);
        if (list.length > 0) {
          if (savedDefault && list.some((u) => u.username === savedDefault)) {
            setSelectedUsername(savedDefault);
          } else {
            const defaultStaff = list.find((u) => u.username === "shalops-st");
            setSelectedUsername(defaultStaff ? defaultStaff.username : list[0].username);
          }
        } else {
          setSelectedUsername(savedDefault || "shalops-st");
        }
      } catch (e) {
        console.error("Failed to load user accounts for login gate", e);
      } finally {
        setLoading(false);
      }
    })();
  }, []);

  useEffect(() => {
    function handleClickOutside(event: MouseEvent) {
      if (dropdownRef.current && !dropdownRef.current.contains(event.target as Node)) {
        setIsDropdownOpen(false);
      }
    }
    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, []);

  async function handleLogin() {
    const targetUsername =
      selectedUsername === "__custom__" ? customUsername.trim() : selectedUsername;

    if (!targetUsername) {
      setError("Please select or enter a username");
      return;
    }
    if (!pin.trim() || pin.trim().length !== 4) {
      setError("Please enter your 4-digit PIN");
      return;
    }

    setError(null);
    setAuthenticating(true);
    try {
      await login(targetUsername, pin.trim());
      onUnlocked();
    } catch (e: any) {
      console.error("Authentication failed", e);
      setError(e?.message || "Invalid username or PIN");
    } finally {
      setAuthenticating(false);
    }
  }

  if (loading) {
    return (
      <div
        style={{
          position: "fixed",
          inset: 0,
          background: "var(--c-09090b)",
          display: "grid",
          placeItems: "center",
          color: "var(--c-ffffff)",
        }}
      >
        <div style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>Initializing secure gate...</div>
      </div>
    );
  }

  return (
    <div
      style={{
        position: "fixed",
        inset: 0,
        background: "var(--c-09090b)",
        display: "grid",
        placeItems: "center",
        zIndex: 9999,
        padding: 20,
        userSelect: "none",
      }}
    >
      {/* Light / dark switch, available before signing in. */}
      <ThemeToggle style={{ position: "fixed", top: 16, right: 16 }} />

      <div style={{ width: "100%", maxWidth: 440 }}>
        {/* Main Login Card */}
        <div
          style={{
            background: "var(--c-141417)",
            borderRadius: 14,
            padding: "36px 32px 30px",
            border: "1px solid var(--c-27272e)",
            boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.8 * var(--shade-k)))",
          }}
        >
          {/* Header */}
          <div style={{ textAlign: "center", marginBottom: 26 }}>
            <h2 style={{ color: "var(--c-ffffff)", fontSize: 23, fontWeight: 700, margin: 0, letterSpacing: "-0.01em" }}>
              Sign In
            </h2>
            <p style={{ color: "var(--c-94a3b8)", fontSize: 13, margin: "6px 0 0 0" }}>
              Enter your 4-digit PIN to continue
            </p>
          </div>

          <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            {/* Custom Account Selector Popover */}
            <div>
              <div ref={dropdownRef} style={{ position: "relative", width: "100%" }}>
                <div
                  role="button"
                  aria-label="Account"
                  aria-expanded={isDropdownOpen}
                  onClick={() => setIsDropdownOpen((prev) => !prev)}
                  style={{
                    background: "var(--c-0c0c0e)",
                    border: `1px solid ${isDropdownOpen ? "var(--c-38bdf8)" : "var(--c-27272e)"}`,
                    borderRadius: 8,
                    padding: "11px 14px",
                    height: 44,
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    cursor: "pointer",
                    boxSizing: "border-box",
                    transition: "border-color 0.15s ease",
                  }}
                >
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    <span style={{ fontSize: 14, color: "var(--c-ffffff)", fontWeight: 600 }}>
                      {selectedUsername === "__custom__"
                        ? (customUsername.trim() || "Other account...")
                        : selectedUsername}
                    </span>
                    {defaultAccount && defaultAccount === (selectedUsername === "__custom__" ? customUsername.trim() : selectedUsername) && (
                      <span
                        style={{
                          fontSize: 11,
                          color: "var(--c-38bdf8)",
                          background: "rgba(var(--rgb-sky), 0.12)",
                          padding: "1px 6px",
                          borderRadius: 4,
                          fontWeight: 600,
                        }}
                      >
                        Default
                      </span>
                    )}
                  </div>

                  <div
                    style={{
                      color: "var(--c-94a3b8)",
                      display: "flex",
                      alignItems: "center",
                      transform: isDropdownOpen ? "rotate(180deg)" : "rotate(0deg)",
                      transition: "transform 0.2s ease",
                    }}
                  >
                    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                      <polyline points="6 9 12 15 18 9" />
                    </svg>
                  </div>
                </div>

                {/* Dropdown Options List */}
                {isDropdownOpen && (
                  <div
                    style={{
                      position: "absolute",
                      top: "calc(100% + 6px)",
                      left: 0,
                      right: 0,
                      background: "var(--c-141417)",
                      border: "1px solid var(--c-27272e)",
                      borderRadius: 10,
                      padding: "6px 0",
                      boxShadow: "0 16px 40px rgba(var(--rgb-shade), calc(0.85 * var(--shade-k)))",
                      zIndex: 100,
                      maxHeight: 240,
                      overflowY: "auto",
                    }}
                  >
                    {users.map((u) => {
                      const isUserDefault = defaultAccount === u.username;
                      const isSelected = selectedUsername === u.username;
                      return (
                        <div
                          key={u.id}
                          onClick={() => {
                            setSelectedUsername(u.username);
                            setIsDropdownOpen(false);
                            setError(null);
                          }}
                          style={{
                            display: "flex",
                            justifyContent: "space-between",
                            alignItems: "center",
                            padding: "9px 14px",
                            cursor: "pointer",
                            background: isSelected ? "rgba(var(--rgb-ov), 0.05)" : "transparent",
                            transition: "background 0.12s",
                          }}
                          onMouseEnter={(e) => {
                            if (!isSelected) e.currentTarget.style.background = "rgba(var(--rgb-ov), 0.03)";
                          }}
                          onMouseLeave={(e) => {
                            if (!isSelected) e.currentTarget.style.background = "transparent";
                          }}
                        >
                          <span style={{ fontSize: 13.5, color: isSelected ? "var(--c-ffffff)" : "var(--c-cbd5e1)", fontWeight: isSelected ? 600 : 500 }}>
                            {u.username}
                          </span>

                          {/* Subtle Checkmark for Default marking */}
                          <button
                            type="button"
                            title={isUserDefault ? "Default account (Click to unset)" : "Set as default account"}
                            onClick={(e) => {
                              e.stopPropagation();
                              if (isUserDefault) {
                                localStorage.removeItem("default_login_account");
                                setDefaultAccount(null);
                              } else {
                                localStorage.setItem("default_login_account", u.username);
                                setDefaultAccount(u.username);
                              }
                            }}
                            style={{
                              background: isUserDefault ? "rgba(var(--rgb-sky), 0.15)" : "transparent",
                              border: isUserDefault ? "1px solid rgba(var(--rgb-sky), 0.35)" : "1px solid transparent",
                              borderRadius: 6,
                              width: 26,
                              height: 26,
                              display: "grid",
                              placeItems: "center",
                              cursor: "pointer",
                              color: isUserDefault ? "var(--c-38bdf8)" : "var(--c-475569)",
                              transition: "all 0.15s ease",
                              padding: 0,
                            }}
                            onMouseEnter={(e) => {
                              if (!isUserDefault) {
                                e.currentTarget.style.color = "var(--c-94a3b8)";
                                e.currentTarget.style.borderColor = "var(--c-3f3f46)";
                              }
                            }}
                            onMouseLeave={(e) => {
                              if (!isUserDefault) {
                                e.currentTarget.style.color = "var(--c-475569)";
                                e.currentTarget.style.borderColor = "transparent";
                              }
                            }}
                          >
                            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={isUserDefault ? "2.5" : "2"} strokeLinecap="round" strokeLinejoin="round">
                              <polyline points="20 6 9 17 4 12" />
                            </svg>
                          </button>
                        </div>
                      );
                    })}

                    <div style={{ height: 1, background: "var(--c-1f1f26)", margin: "4px 0" }} />

                    <div
                      onClick={() => {
                        setSelectedUsername("__custom__");
                        setIsDropdownOpen(false);
                        setError(null);
                      }}
                      style={{
                        padding: "9px 14px",
                        cursor: "pointer",
                        fontSize: 13,
                        color: selectedUsername === "__custom__" ? "var(--c-38bdf8)" : "var(--c-94a3b8)",
                        display: "flex",
                        alignItems: "center",
                        gap: 8,
                      }}
                      onMouseEnter={(e) => (e.currentTarget.style.background = "rgba(var(--rgb-ov), 0.03)")}
                      onMouseLeave={(e) => (e.currentTarget.style.background = "transparent")}
                    >
                      <span>Other account...</span>
                    </div>
                  </div>
                )}
              </div>

              {selectedUsername === "__custom__" && (
                <input
                  className="input"
                  placeholder="Enter username"
                  value={customUsername}
                  onChange={(e) => setCustomUsername(e.target.value)}
                  style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", marginTop: 8, height: 44 }}
                  autoFocus
                />
              )}
            </div>

            {/* 4-Digit PIN Input */}
            <div>
              <input
                className="input"
                type="password"
                aria-label="4-digit PIN"
                inputMode="numeric"
                placeholder="••••"
                value={pin}
                onChange={(e) => setPin(e.target.value.replace(/\D/g, "").slice(0, 4))}
                maxLength={4}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && pin.length === 4) {
                    handleLogin();
                  }
                }}
                style={{
                  background: "var(--c-0c0c0e)",
                  borderColor: "var(--c-27272e)",
                  textAlign: "center",
                  fontSize: 22,
                  letterSpacing: "0.4em",
                  fontWeight: 700,
                  height: 44,
                }}
                autoFocus={selectedUsername !== "__custom__"}
              />
            </div>

            {/* Error Box */}
            {error && (
              <div
                style={{
                  background: "rgba(239, 68, 68, 0.12)",
                  border: "1px solid rgba(239, 68, 68, 0.3)",
                  borderRadius: 6,
                  padding: "8px 12px",
                  color: "var(--c-f87171)",
                  fontSize: 12.5,
                  textAlign: "center",
                }}
              >
                {error}
              </div>
            )}

            {/* Unlock Button */}
            <button
              className="button"
              onClick={handleLogin}
              disabled={authenticating || pin.length < 4}
              style={{
                width: "100%",
                padding: "11px 0",
                fontSize: 14,
                fontWeight: 600,
                marginTop: 6,
              }}
            >
              {authenticating ? "Verifying..." : "Unlock"}
            </button>

            {/* Forgot PIN Link Button */}
            <div style={{ textAlign: "center", marginTop: 4 }}>
              <button
                type="button"
                onClick={() => setShowForgotModal(true)}
                style={{
                  background: "none",
                  border: "none",
                  color: "var(--c-94a3b8)",
                  fontSize: 12.5,
                  cursor: "pointer",
                  padding: "4px 8px",
                  textDecoration: "underline",
                  textUnderlineOffset: 3,
                }}
                onMouseEnter={(e) => (e.currentTarget.style.color = "var(--c-ffffff)")}
                onMouseLeave={(e) => (e.currentTarget.style.color = "var(--c-94a3b8)")}
              >
                Forgot your PIN?
              </button>
            </div>
          </div>
        </div>
      </div>

      {/* Forgot PIN Helpline Modal */}
      {showForgotModal && (
        <div className="modal-backdrop" onClick={() => setShowForgotModal(false)}>
          <div
            className="modal"
            onClick={(e) => e.stopPropagation()}
            style={{
              background: "var(--c-141417)",
              border: "1px solid var(--c-27272e)",
              borderRadius: 14,
              padding: "26px 24px",
              maxWidth: 380,
              width: "100%",
              boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.9 * var(--shade-k)))",
              textAlign: "center",
            }}
          >
            <div
              style={{
                width: 42,
                height: 42,
                borderRadius: "50%",
                background: "rgba(var(--rgb-sky), 0.15)",
                border: "1px solid rgba(var(--rgb-sky), 0.3)",
                display: "grid",
                placeItems: "center",
                margin: "0 auto 16px",
                color: "var(--c-38bdf8)",
              }}
            >
              <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <circle cx="12" cy="12" r="10" />
                <path d="M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3" />
                <line x1="12" y1="17" x2="12.01" y2="17" />
              </svg>
            </div>

            <h3 style={{ margin: "0 0 8px", color: "var(--c-ffffff)", fontSize: 17, fontWeight: 700 }}>
              Forgot PIN?
            </h3>
            <p style={{ margin: "0 0 18px", color: "var(--c-94a3b8)", fontSize: 13, lineHeight: 1.5 }}>
              Please contact your gym manager to reset your credentials, or call our support helpline for technical assistance:
            </p>

            <div
              style={{
                background: "var(--c-0c0c0e)",
                border: "1px solid var(--c-27272e)",
                borderRadius: 8,
                padding: "12px 16px",
                marginBottom: 20,
              }}
            >
              <div style={{ fontSize: 11.5, textTransform: "uppercase", letterSpacing: "0.06em", color: "var(--c-64748b)", fontWeight: 700, marginBottom: 4 }}>
                Shalops Support Helpline
              </div>
              <div style={{ fontSize: 14, fontWeight: 700, color: "var(--c-cbd5e1)", fontFamily: "monospace", letterSpacing: "0.05em" }}>
                0993971420 &middot; 0909205909
              </div>
            </div>

            <button
              className="button"
              onClick={() => setShowForgotModal(false)}
              style={{ width: "100%", padding: "9px 0", fontSize: 13 }}
            >
              Close
            </button>
          </div>
        </div>
      )}

      {/* Prominent Fixed Bottom Footer */}
      <div
        style={{
          position: "fixed",
          bottom: 24,
          left: 0,
          right: 0,
          textAlign: "center",
          display: "flex",
          flexDirection: "column",
          alignItems: "center",
          gap: 4,
          pointerEvents: "none",
        }}
      >
        <span style={{ fontWeight: 700, color: "var(--c-e2e8f0)", fontSize: 13, letterSpacing: "0.12em" }}>
          SHALOPS DIGITALS
        </span>
        <span style={{ fontFamily: "monospace", color: "var(--c-94a3b8)", fontSize: 12.5, letterSpacing: "0.04em" }}>
          0993971420 &middot; 0909205909
        </span>
      </div>
    </div>
  );
}

import { useEffect, useState } from "react";
import { licenseStatus, licenseApply } from "../api/tauri";
import { invoke } from "@tauri-apps/api/core";

export default function LicenseGate({
  onLicensed,
}: {
  onLicensed: () => void;
}) {
  const [installationCode, setInstallationCode] = useState<string>("");
  const [token, setToken] = useState<string>("");
  const [gymName, setGymName] = useState<string>("");
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [activating, setActivating] = useState<boolean>(false);
  const [isFirstInstall, setIsFirstInstall] = useState<boolean>(false);
  const [showHelpModal, setShowHelpModal] = useState<boolean>(false);
  const [copiedCode, setCopiedCode] = useState<boolean>(false);

  useEffect(() => {
    (async () => {
      setLoading(true);
      try {
        const st = await licenseStatus();
        setInstallationCode(st.installation_code);

        // Check if this is first installation (no gym name set)
        if (!st.gym_name) {
          setIsFirstInstall(true);
        } else if (st.licensed) {
          onLicensed();
        }
      } catch (e: any) {
        setError(e?.message || "Failed to fetch license status");
      } finally {
        setLoading(false);
      }
    })();
  }, [onLicensed]);

  async function handleActivate() {
    if (!token.trim()) {
      setError("Please paste your license token");
      return;
    }
    if (isFirstInstall && !gymName.trim()) {
      setError("Please enter your gym name");
      return;
    }

    setError(null);
    setActivating(true);
    try {
      await licenseApply({ token: token.trim() });

      // If this is first installation, save the gym name
      if (isFirstInstall && gymName.trim()) {
        try {
          await invoke("api_settings_update_gym_name", {
            input: { gym_name: gymName.trim() },
          });
        } catch (e: any) {
          console.warn("Failed to save gym name:", e);
        }
      }

      onLicensed();
    } catch (e: any) {
      setError(e?.message || "Activation failed. Please check your token or device code.");
    } finally {
      setActivating(false);
    }
  }

  const copyDeviceCode = () => {
    if (!installationCode) return;
    try {
      const el = document.createElement("textarea");
      el.value = installationCode;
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
      navigator.clipboard.writeText(installationCode).catch(() => {});
    }

    setCopiedCode(true);
    setTimeout(() => setCopiedCode(false), 2500);
  };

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
        <div style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>Checking licensing status...</div>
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
      <div style={{ width: "100%", maxWidth: 440 }}>
        {/* Main License Card */}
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
          <div style={{ textAlign: "center", marginBottom: 24 }}>
            <h2 style={{ color: "var(--c-ffffff)", fontSize: 23, fontWeight: 700, margin: 0, letterSpacing: "-0.01em" }}>
              {isFirstInstall ? "Welcome to Shalops" : "Activate License"}
            </h2>
            <p style={{ color: "var(--c-94a3b8)", fontSize: 13, margin: "6px 0 0 0" }}>
              {isFirstInstall
                ? "Enter your gym name and license token to get started"
                : "Enter your license token to unlock system access"}
            </p>
          </div>

          <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
            {/* Gym Name (First Install) */}
            {isFirstInstall && (
              <div>
                <label className="label" style={{ marginTop: 0, marginBottom: 6, fontSize: 12.5 }}>
                  Gym Name
                </label>
                <input
                  className="input"
                  placeholder="e.g. Powerhouse Fitness"
                  value={gymName}
                  onChange={(e) => setGymName(e.target.value)}
                  style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", height: 42 }}
                  autoFocus
                />
              </div>
            )}

            {/* Device / Installation Code Box */}
            <div>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 6 }}>
                <label className="label" style={{ margin: 0, fontSize: 12.5 }}>
                  Device Installation Code
                </label>
                <button
                  type="button"
                  onClick={copyDeviceCode}
                  style={{
                    background: "none",
                    border: "none",
                    color: copiedCode ? "var(--c-4ade80)" : "var(--c-38bdf8)",
                    fontSize: 11.5,
                    cursor: "pointer",
                    padding: 0,
                    fontWeight: 600,
                  }}
                >
                  {copiedCode ? "Copied!" : "Copy Code"}
                </button>
              </div>
              <div
                style={{
                  background: "var(--c-0c0c0e)",
                  border: "1px solid var(--c-27272e)",
                  borderRadius: 8,
                  padding: "10px 14px",
                  fontFamily: "monospace",
                  fontSize: 14,
                  fontWeight: 700,
                  color: "var(--c-e2e8f0)",
                  letterSpacing: "0.06em",
                  textAlign: "center",
                  userSelect: "all",
                }}
              >
                {installationCode || "—"}
              </div>
            </div>

            {/* License Token Input */}
            <div>
              <label className="label" style={{ marginTop: 0, marginBottom: 6, fontSize: 12.5 }}>
                License Token
              </label>
              <textarea
                className="input"
                placeholder="Paste license token here..."
                value={token}
                onChange={(e) => setToken(e.target.value)}
                rows={3}
                style={{
                  background: "var(--c-0c0c0e)",
                  borderColor: "var(--c-27272e)",
                  fontFamily: "monospace",
                  fontSize: 12,
                  resize: "none",
                  padding: "10px 12px",
                  lineHeight: 1.4,
                  width: "100%",
                  boxSizing: "border-box",
                }}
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

            {/* Activate Button */}
            <button
              className="button"
              onClick={handleActivate}
              disabled={activating || !token.trim() || (isFirstInstall && !gymName.trim())}
              style={{
                width: "100%",
                padding: "11px 0",
                fontSize: 14,
                fontWeight: 600,
                marginTop: 4,
              }}
            >
              {activating ? "Activating..." : "Activate License"}
            </button>

            {/* Need Help Button */}
            <div style={{ textAlign: "center", marginTop: 4 }}>
              <button
                type="button"
                onClick={() => setShowHelpModal(true)}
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
                Need help or a license token?
              </button>
            </div>
          </div>
        </div>
      </div>

      {/* License Support Helpline Modal */}
      {showHelpModal && (
        <div className="modal-backdrop" onClick={() => setShowHelpModal(false)}>
          <div
            className="modal"
            onClick={(e) => e.stopPropagation()}
            style={{
              background: "var(--c-141417)",
              border: "1px solid var(--c-27272e)",
              borderRadius: 14,
              padding: "26px 24px",
              maxWidth: 400,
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
                <rect x="3" y="11" width="18" height="11" rx="2" ry="2" />
                <path d="M7 11V7a5 5 0 0 1 10 0v4" />
              </svg>
            </div>

            <h3 style={{ margin: "0 0 8px", color: "var(--c-ffffff)", fontSize: 17, fontWeight: 700 }}>
              Licensing & Support
            </h3>
            <p style={{ margin: "0 0 18px", color: "var(--c-94a3b8)", fontSize: 13, lineHeight: 1.5 }}>
              To acquire or renew a license token for this machine, please provide your <strong style={{ color: "var(--c-ffffff)" }}>Installation Code</strong> to our team:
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
              onClick={() => setShowHelpModal(false)}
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

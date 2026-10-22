export default function AccessRestrictedModal({
  open,
  title = "Manager Access Required",
  message = "Access to this feature is restricted to Manager accounts. Please contact an administrator if you require access.",
  onClose,
}: {
  open: boolean;
  title?: string;
  message?: string;
  onClose: () => void;
}) {
  if (!open) return null;

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal"
        onClick={(e) => e.stopPropagation()}
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 12,
          padding: 24,
          maxWidth: 440,
          boxShadow: "0 20px 50px rgba(var(--rgb-shade), calc(0.8 * var(--shade-k)))",
          textAlign: "center",
          display: "flex",
          flexDirection: "column",
          alignItems: "center",
        }}
      >
        {/* Shield / Lock Icon */}
        <div
          style={{
            width: 48,
            height: 48,
            borderRadius: "50%",
            background: "rgba(239, 68, 68, 0.12)",
            border: "1px solid rgba(239, 68, 68, 0.3)",
            display: "grid",
            placeItems: "center",
            color: "var(--c-f87171)",
            marginBottom: 16,
          }}
        >
          <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
            <rect x="3" y="11" width="18" height="11" rx="2" ry="2" />
            <path d="M7 11V7a5 5 0 0 1 10 0v4" />
          </svg>
        </div>

        <h3 style={{ margin: "0 0 8px 0", fontSize: 17, fontWeight: 700, color: "var(--c-ffffff)" }}>
          {title}
        </h3>

        <p style={{ margin: "0 0 20px 0", color: "var(--c-94a3b8)", fontSize: 13.5, lineHeight: 1.5 }}>
          {message}
        </p>

        <button
          className="button"
          onClick={onClose}
          style={{ width: "100%", padding: "9px 0", fontSize: 13.5, fontWeight: 600 }}
        >
          Understood
        </button>
      </div>
    </div>
  );
}

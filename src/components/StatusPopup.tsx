import { useEffect, useState } from "react";

interface StatusPopupData {
  title: string;
  message: string;
  member_id: number;
  member_name: string;
  old_status: string;
  new_status: string;
}

interface StatusPopupProps {
  data: StatusPopupData | null;
  onClose: () => void;
}

export default function StatusPopup({ data, onClose }: StatusPopupProps) {
  const [isVisible, setIsVisible] = useState(false);

  useEffect(() => {
    if (data) {
      setIsVisible(true);
      const timer = setTimeout(() => {
        setIsVisible(false);
        setTimeout(onClose, 300);
      }, 7000);
      return () => clearTimeout(timer);
    }
  }, [data, onClose]);

  if (!data) return null;

  const getStatusColor = (status: string) => {
    switch (status) {
      case "active":
        return "var(--c-4ade80)";
      case "inactive":
        return "var(--c-f87171)";
      case "frozen":
        return "var(--c-38bdf8)";
      case "pending":
        return "var(--c-fbbf24)";
      default:
        return "var(--c-94a3b8)";
    }
  };

  return (
    <div
      style={{
        position: "fixed",
        top: 0,
        left: 0,
        right: 0,
        zIndex: 9999,
        display: "flex",
        justifyContent: "center",
        padding: "16px",
        pointerEvents: "none",
      }}
    >
      <div
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: "10px",
          padding: "16px 20px",
          maxWidth: "480px",
          width: "100%",
          boxShadow: "0 16px 40px rgba(var(--rgb-shade), calc(0.7 * var(--shade-k)))",
          transform: isVisible ? "translateY(0)" : "translateY(-100%)",
          transition: "transform 0.25s cubic-bezier(0.16, 1, 0.3, 1)",
          pointerEvents: "auto",
        }}
      >
        <div style={{ display: "flex", alignItems: "flex-start", gap: "14px" }}>
          {/* Bell Icon */}
          <div
            style={{
              width: 32,
              height: 32,
              borderRadius: 6,
              background: "rgba(var(--rgb-ov), 0.08)",
              border: "1px solid rgba(var(--rgb-ov), 0.15)",
              display: "grid",
              placeItems: "center",
              flexShrink: 0,
              color: "var(--c-ffffff)",
            }}
          >
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <path d="M18 8A6 6 0 0 0 6 8c0 7-3 9-3 9h18s-3-2-3-9" />
              <path d="M13.73 21a2 2 0 0 1-3.46 0" />
            </svg>
          </div>

          <div style={{ flex: 1 }}>
            <div style={{ fontWeight: 600, fontSize: "14px", color: "var(--c-ffffff)", marginBottom: "4px" }}>
              {data.title}
            </div>
            <div style={{ fontSize: "13px", color: "var(--c-94a3b8)", marginBottom: "8px", lineHeight: "1.4" }}>
              {data.message}
            </div>
            <div style={{ display: "flex", alignItems: "center", gap: "8px", fontSize: "12px" }}>
              <span style={{ color: "var(--c-94a3b8)" }}>Member:</span>
              <span style={{ color: "var(--c-ffffff)", fontWeight: 600 }}>
                {data.member_name} <span style={{ fontFamily: "monospace", color: "var(--c-cbd5e1)" }}>(#{data.member_id})</span>
              </span>
            </div>
            <div style={{ display: "flex", alignItems: "center", gap: "8px", marginTop: "6px", fontSize: "12px" }}>
              <span style={{ color: "var(--c-94a3b8)" }}>Status Change:</span>
              <span style={{ color: getStatusColor(data.old_status), fontWeight: 600, textTransform: "capitalize" }}>
                {data.old_status}
              </span>
              <span style={{ color: "var(--c-64748b)" }}>→</span>
              <span style={{ color: getStatusColor(data.new_status), fontWeight: 600, textTransform: "capitalize" }}>
                {data.new_status}
              </span>
            </div>
          </div>

          <button
            onClick={() => {
              setIsVisible(false);
              setTimeout(onClose, 300);
            }}
            style={{
              background: "none",
              border: "none",
              color: "var(--c-94a3b8)",
              cursor: "pointer",
              fontSize: "14px",
              padding: "4px",
              borderRadius: "4px",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            ✕
          </button>
        </div>
      </div>
    </div>
  );
}

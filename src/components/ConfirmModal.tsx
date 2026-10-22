import { useEffect } from "react";

export default function ConfirmModal({
  open,
  title,
  message,
  confirmLabel = "Confirm",
  cancelLabel = "Cancel",
  danger,
  onConfirm,
  onClose,
}: {
  open: boolean;
  title?: string;
  message?: string;
  confirmLabel?: string;
  cancelLabel?: string;
  danger?: boolean;
  onConfirm?: () => void;
  onClose?: () => void;
}) {
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") onClose?.();
    }
    if (open) document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [open, onClose]);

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
          maxWidth: 420,
          boxShadow: "0 16px 40px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
        }}
      >
        {title ? (
          <h3 style={{ margin: "0 0 10px", fontSize: 17, fontWeight: 700, color: "var(--c-ffffff)" }}>
            {title}
          </h3>
        ) : null}
        {message ? (
          <p style={{ margin: "0 0 20px", color: "var(--c-94a3b8)", fontSize: 13.5, lineHeight: 1.5 }}>
            {message}
          </p>
        ) : null}
        <div style={{ display: "flex", justifyContent: "flex-end", gap: 10 }}>
          <button
            className="button ghost"
            onClick={onClose}
            style={{ fontSize: 13, padding: "8px 16px" }}
          >
            {cancelLabel}
          </button>
          <button
            className={danger ? "button danger" : "button"}
            onClick={() => {
              onConfirm?.();
              onClose?.();
            }}
            style={{ fontSize: 13, padding: "8px 16px" }}
          >
            {confirmLabel}
          </button>
        </div>
      </div>
    </div>
  );
}

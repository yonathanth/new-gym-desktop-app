import { useEffect, useState } from "react";

interface ListItem {
  id: number;
  name: string;
  description?: string | null;
  is_active: boolean;
}

interface Props<T extends ListItem> {
  title: string;
  description?: string;
  items: T[];
  onLoad: () => Promise<void>;
  onCreate: (name: string, description?: string) => Promise<void>;
  onUpdate: (id: number, name: string, description?: string, isActive?: boolean) => Promise<void>;
  onDelete: (id: number) => Promise<void>;
  onDeleteRequest?: (id: number) => void;
}

function getErrorMessage(e: any, fallback: string): string {
  if (!e) return fallback;
  if (typeof e === "string") return e;
  if (typeof e.message === "string" && e.message) return e.message;
  if (typeof e.error === "string" && e.error) return e.error;
  return fallback;
}

export default function FinancialSettingsSection<T extends ListItem>({
  title,
  description,
  items,
  onLoad,
  onCreate,
  onUpdate,
  onDelete,
  onDeleteRequest,
}: Props<T>) {
  // Modal state for Add / Edit
  const [showItemModal, setShowItemModal] = useState(false);
  const [editingItem, setEditingItem] = useState<T | null>(null);
  const [formName, setFormName] = useState("");
  const [formDescription, setFormDescription] = useState("");
  const [formIsActive, setFormIsActive] = useState(true);
  const [modalSaving, setModalSaving] = useState(false);
  const [modalError, setModalError] = useState<string | null>(null);

  // In-app Delete confirmation modal state
  const [deletingItem, setDeletingItem] = useState<T | null>(null);
  const [deleteSaving, setDeleteSaving] = useState(false);
  const [deleteError, setDeleteError] = useState<string | null>(null);

  useEffect(() => {
    onLoad();
  }, [onLoad]);

  const singularTitle = title.endsWith("ies")
    ? title.slice(0, -3) + "y"
    : title.endsWith("s")
    ? title.slice(0, -1)
    : title;

  const openAddModal = () => {
    setEditingItem(null);
    setFormName("");
    setFormDescription("");
    setFormIsActive(true);
    setModalError(null);
    setShowItemModal(true);
  };

  const openEditModal = (item: T) => {
    setEditingItem(item);
    setFormName(item.name);
    setFormDescription(item.description || "");
    setFormIsActive(item.is_active);
    setModalError(null);
    setShowItemModal(true);
  };

  const handleSaveModal = async () => {
    if (!formName.trim()) {
      setModalError("Name is required");
      return;
    }

    setModalSaving(true);
    setModalError(null);
    try {
      if (editingItem) {
        await onUpdate(
          editingItem.id,
          formName.trim(),
          formDescription.trim() || undefined,
          formIsActive
        );
      } else {
        await onCreate(formName.trim(), formDescription.trim() || undefined);
      }
      setShowItemModal(false);
      await onLoad();
    } catch (e: any) {
      console.error("Financial item save failed:", e);
      setModalError(getErrorMessage(e, `Failed to ${editingItem ? "update" : "create"} ${singularTitle.toLowerCase()}`));
    } finally {
      setModalSaving(false);
    }
  };

  const handleDeleteConfirm = async () => {
    if (!deletingItem) return;
    if (onDeleteRequest) {
      onDeleteRequest(deletingItem.id);
      setDeletingItem(null);
      return;
    }

    setDeleteSaving(true);
    setDeleteError(null);
    try {
      await onDelete(deletingItem.id);
      setDeletingItem(null);
      await onLoad();
    } catch (e: any) {
      console.error("Financial item delete failed:", e);
      setDeleteError(getErrorMessage(e, `Failed to delete ${singularTitle.toLowerCase()}. It may be in use by existing records.`));
    } finally {
      setDeleteSaving(false);
    }
  };

  const activeItems = items.filter((i) => i.is_active);
  const inactiveItems = items.filter((i) => !i.is_active);

  return (
    <div
      style={{
        background: "var(--c-141417)",
        borderRadius: 10,
        padding: "20px 24px",
        border: "1px solid var(--c-27272e)",
        boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
        width: "100%",
        maxWidth: "100%",
        minWidth: 0,
        boxSizing: "border-box",
      }}
    >
      {/* Header bar */}
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          marginBottom: 18,
          gap: 12,
          flexWrap: "wrap",
          width: "100%",
        }}
      >
        <div style={{ minWidth: 0, flex: 1 }}>
          <h4 style={{ margin: 0, fontSize: 16, fontWeight: 600, color: "var(--c-ffffff)" }}>{title}</h4>
          {description && (
            <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)", lineHeight: 1.4 }}>
              {description}
            </p>
          )}
        </div>
        <button
          className="button"
          style={{
            padding: "7px 16px",
            fontSize: 13,
            flexShrink: 0,
          }}
          onClick={openAddModal}
        >
          + Add New
        </button>
      </div>

      {/* Active Items List */}
      <div style={{ display: "grid", gap: 10 }}>
        {activeItems.map((item) => (
          <div
            key={item.id}
            style={{
              padding: "14px 18px",
              background: "var(--c-0c0c0e)",
              borderRadius: 8,
              border: "1px solid var(--c-27272e)",
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              gap: 12,
            }}
          >
            <div style={{ minWidth: 0 }}>
              <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                <span style={{ fontWeight: 600, fontSize: 14, color: "var(--c-ffffff)" }}>{item.name}</span>
                <span
                  style={{
                    background: "rgba(var(--rgb-ov), 0.08)",
                    color: "var(--c-ffffff)",
                    border: "1px solid rgba(var(--rgb-ov), 0.2)",
                    padding: "2px 8px",
                    borderRadius: 4,
                    fontSize: 11,
                    fontWeight: 600,
                  }}
                >
                  Active
                </span>
              </div>
              {item.description && (
                <div style={{ fontSize: 13, color: "var(--c-94a3b8)", marginTop: 4 }}>
                  {item.description}
                </div>
              )}
            </div>
            <div style={{ display: "flex", gap: 8, flexShrink: 0 }}>
              <button
                className="button ghost"
                onClick={() => openEditModal(item)}
                style={{ fontSize: 12, padding: "6px 14px" }}
              >
                Edit
              </button>
              <button
                className="button ghost"
                onClick={() => {
                  setDeletingItem(item);
                  setDeleteError(null);
                }}
                style={{ fontSize: 12, padding: "6px 14px", color: "var(--c-f87171)", borderColor: "rgba(var(--rgb-red), 0.35)" }}
              >
                Delete
              </button>
            </div>
          </div>
        ))}
      </div>

      {/* Inactive items accordion */}
      {inactiveItems.length > 0 && (
        <details style={{ marginTop: 16, background: "rgba(var(--rgb-shade), calc(0.3 * var(--shade-k)))", borderRadius: 8, padding: "10px 14px", border: "1px solid var(--c-27272e)" }}>
          <summary
            style={{
              cursor: "pointer",
              color: "var(--c-94a3b8)",
              fontSize: 13,
              fontWeight: 500,
              userSelect: "none",
            }}
          >
            {inactiveItems.length} Inactive {title} (Archived)
          </summary>
          <div style={{ display: "grid", gap: 8, marginTop: 12 }}>
            {inactiveItems.map((item) => (
              <div
                key={item.id}
                style={{
                  padding: "12px 16px",
                  background: "var(--c-0c0c0e)",
                  borderRadius: 6,
                  border: "1px solid var(--c-222228)",
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                  opacity: 0.85,
                }}
              >
                <div>
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    <span style={{ fontWeight: 600, fontSize: 13, color: "var(--c-e2e8f0)" }}>{item.name}</span>
                    <span
                      style={{
                        background: "rgba(var(--rgb-slate), 0.15)",
                        color: "var(--c-94a3b8)",
                        padding: "2px 6px",
                        borderRadius: 4,
                        fontSize: 11,
                      }}
                    >
                      Inactive
                    </span>
                  </div>
                  {item.description && (
                    <div style={{ fontSize: 12, color: "var(--c-94a3b8)", marginTop: 3 }}>
                      {item.description}
                    </div>
                  )}
                </div>
                <div style={{ display: "flex", gap: 8 }}>
                  <button
                    className="button ghost"
                    onClick={() => openEditModal(item)}
                    style={{ fontSize: 12, padding: "5px 12px" }}
                  >
                    Edit / Activate
                  </button>
                  <button
                    className="button ghost"
                    onClick={() => {
                      setDeletingItem(item);
                      setDeleteError(null);
                    }}
                    style={{ fontSize: 12, padding: "5px 12px", color: "var(--c-f87171)", borderColor: "rgba(var(--rgb-red), 0.35)" }}
                  >
                    Delete
                  </button>
                </div>
              </div>
            ))}
          </div>
        </details>
      )}

      {/* Empty State */}
      {items.length === 0 && (
        <div
          style={{
            padding: 28,
            textAlign: "center",
            color: "var(--c-94a3b8)",
            fontSize: 13,
            background: "var(--c-0c0c0e)",
            borderRadius: 8,
            border: "1px dashed var(--c-27272e)",
          }}
        >
          No {title.toLowerCase()} configured yet. Click <strong>&quot;+ Add New&quot;</strong> to create one.
        </div>
      )}

      {/* Add / Edit Modal */}
      {showItemModal && (
        <div
          className="modal-backdrop"
          onClick={() => !modalSaving && setShowItemModal(false)}
        >
          <div
            className="modal"
            onClick={(e) => e.stopPropagation()}
            style={{
              background: "var(--c-141417)",
              border: "1px solid var(--c-27272e)",
              borderRadius: 12,
              padding: 24,
              maxWidth: 440,
              width: "100%",
              boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.85 * var(--shade-k)))",
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 16 }}>
              <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
                {editingItem ? `Edit ${singularTitle}` : `Add ${singularTitle}`}
              </h3>
              <button
                type="button"
                onClick={() => setShowItemModal(false)}
                disabled={modalSaving}
                style={{ background: "none", border: "none", color: "var(--c-94a3b8)", cursor: "pointer", fontSize: 16 }}
              >
                ✕
              </button>
            </div>

            {modalError && (
              <div
                style={{
                  background: "rgba(239, 68, 68, 0.12)",
                  border: "1px solid rgba(239, 68, 68, 0.3)",
                  borderRadius: 6,
                  padding: "8px 12px",
                  color: "var(--c-f87171)",
                  fontSize: 12.5,
                  marginBottom: 14,
                }}
              >
                {modalError}
              </div>
            )}

            <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
              <div>
                <label className="label" style={{ marginTop: 0, marginBottom: 5 }}>
                  Name *
                </label>
                <input
                  className="input"
                  value={formName}
                  onChange={(e) => {
                    setFormName(e.target.value);
                    setModalError(null);
                  }}
                  placeholder={`e.g. ${singularTitle === "Payment Method" ? "CBE Birr, Telebirr, Cash" : "Equipment, Maintenance, Membership"}`}
                  style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", height: 42 }}
                  autoFocus
                />
              </div>

              <div>
                <label className="label" style={{ marginTop: 0, marginBottom: 5 }}>
                  Description (Optional)
                </label>
                <input
                  className="input"
                  value={formDescription}
                  onChange={(e) => setFormDescription(e.target.value)}
                  placeholder="Brief description or account reference"
                  style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", height: 42 }}
                />
              </div>

              {editingItem && (
                <label style={{ display: "flex", alignItems: "center", gap: 10, cursor: "pointer", marginTop: 4 }}>
                  <input
                    type="checkbox"
                    checked={formIsActive}
                    onChange={(e) => setFormIsActive(e.target.checked)}
                    style={{ width: 16, height: 16, cursor: "pointer", accentColor: "var(--c-ffffff)" }}
                  />
                  <span style={{ fontSize: 13, color: "var(--c-e2e8f0)" }}>
                    Active (Available for selection in transactions)
                  </span>
                </label>
              )}

              <div style={{ display: "flex", gap: 10, justifyContent: "flex-end", marginTop: 10 }}>
                <button
                  type="button"
                  className="button ghost"
                  onClick={() => setShowItemModal(false)}
                  disabled={modalSaving}
                  style={{ fontSize: 13 }}
                >
                  Cancel
                </button>
                <button
                  type="button"
                  className="button"
                  onClick={handleSaveModal}
                  disabled={modalSaving || !formName.trim()}
                  style={{ fontSize: 13, padding: "8px 20px" }}
                >
                  {modalSaving ? "Saving..." : editingItem ? `Update ${singularTitle}` : `Save ${singularTitle}`}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* In-App Delete Confirmation Modal */}
      {deletingItem && (
        <div
          className="modal-backdrop"
          onClick={() => !deleteSaving && setDeletingItem(null)}
        >
          <div
            className="modal"
            onClick={(e) => e.stopPropagation()}
            style={{
              background: "var(--c-141417)",
              border: "1px solid var(--c-27272e)",
              borderRadius: 12,
              padding: "24px 22px",
              maxWidth: 380,
              width: "100%",
              boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.85 * var(--shade-k)))",
              textAlign: "center",
            }}
          >
            <div
              style={{
                width: 42,
                height: 42,
                borderRadius: "50%",
                background: "rgba(239, 68, 68, 0.15)",
                border: "1px solid rgba(239, 68, 68, 0.3)",
                display: "grid",
                placeItems: "center",
                margin: "0 auto 14px",
                color: "var(--c-f87171)",
              }}
            >
              <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <path d="M3 6h18" />
                <path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6" />
                <path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2" />
              </svg>
            </div>

            <h3 style={{ margin: "0 0 8px", fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
              Delete {singularTitle}
            </h3>
            <p style={{ margin: "0 0 16px", fontSize: 13, color: "var(--c-94a3b8)", lineHeight: 1.5 }}>
              Are you sure you want to delete <strong style={{ color: "var(--c-ffffff)" }}>'{deletingItem.name}'</strong>? This action cannot be undone.
            </p>

            {deleteError && (
              <div
                style={{
                  background: "rgba(239, 68, 68, 0.12)",
                  border: "1px solid rgba(239, 68, 68, 0.3)",
                  borderRadius: 6,
                  padding: "8px 12px",
                  color: "var(--c-f87171)",
                  fontSize: 12.5,
                  marginBottom: 14,
                }}
              >
                {deleteError}
              </div>
            )}

            <div style={{ display: "flex", gap: 10 }}>
              <button
                type="button"
                className="button ghost"
                onClick={() => setDeletingItem(null)}
                disabled={deleteSaving}
                style={{ flex: 1, fontSize: 13 }}
              >
                Cancel
              </button>
              <button
                type="button"
                className="button"
                disabled={deleteSaving}
                onClick={handleDeleteConfirm}
                style={{ flex: 1, fontSize: 13, background: "var(--c-dc2626)", borderColor: "var(--c-dc2626)" }}
              >
                {deleteSaving ? "Deleting..." : "Delete"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

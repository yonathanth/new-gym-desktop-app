import { useState, useEffect } from "react";
import type { ScheduleDto, CreateScheduleInput, UpdateScheduleInput } from "../api/tauri";
import { scheduleCreate, scheduleUpdate, scheduleDuplicate } from "../api/tauri";

interface ScheduleModalProps {
  open: boolean;
  editingSchedule?: ScheduleDto | null;
  duplicatingSchedule?: ScheduleDto | null;
  onClose: () => void;
  onSaved: (schedule: ScheduleDto) => void;
}

export default function ScheduleModal({
  open,
  editingSchedule,
  duplicatingSchedule,
  onClose,
  onSaved,
}: ScheduleModalProps) {
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [isMain, setIsMain] = useState(false);
  const [isActive, setIsActive] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const isDuplicateMode = Boolean(duplicatingSchedule);

  useEffect(() => {
    if (editingSchedule) {
      setName(editingSchedule.name);
      setDescription(editingSchedule.description || "");
      setIsMain(editingSchedule.is_main);
      setIsActive(editingSchedule.is_active);
    } else if (duplicatingSchedule) {
      setName(`${duplicatingSchedule.name} (Copy)`);
      setDescription(duplicatingSchedule.description || "");
      setIsMain(false);
      setIsActive(true);
    } else {
      setName("");
      setDescription("");
      setIsMain(false);
      setIsActive(true);
    }
    setError(null);
  }, [editingSchedule, duplicatingSchedule, open]);

  if (!open) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);

    const trimmedName = name.trim();
    if (!trimmedName) {
      setError("Please enter a schedule name.");
      return;
    }

    setSaving(true);
    try {
      if (isDuplicateMode && duplicatingSchedule) {
        const result = await scheduleDuplicate(duplicatingSchedule.id, trimmedName);
        onSaved(result);
        onClose();
      } else if (editingSchedule) {
        const input: UpdateScheduleInput = {
          name: trimmedName,
          description: description.trim() || undefined,
          is_main: isMain,
          is_active: isActive,
        };
        const result = await scheduleUpdate(editingSchedule.id, input);
        onSaved(result);
        onClose();
      } else {
        const input: CreateScheduleInput = {
          name: trimmedName,
          description: description.trim() || undefined,
          is_main: isMain,
        };
        const result = await scheduleCreate(input);
        onSaved(result);
        onClose();
      }
    } catch (err: any) {
      setError(err?.message || String(err) || "Failed to save schedule");
    } finally {
      setSaving(false);
    }
  };

  const titleText = isDuplicateMode
    ? "Duplicate Schedule"
    : editingSchedule
    ? "Edit Weekly Schedule"
    : "Create Weekly Schedule";

  return (
    <div
      style={{
        position: "fixed",
        top: 0,
        left: 0,
        right: 0,
        bottom: 0,
        background: "rgba(var(--rgb-shade), calc(0.75 * var(--shade-k)))",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        zIndex: 1000,
        padding: 20,
      }}
      onClick={onClose}
    >
      <div
        style={{
          background: "var(--c-18181b)",
          border: "1px solid var(--c-27272a)",
          borderRadius: 12,
          width: "100%",
          maxWidth: 480,
          display: "flex",
          flexDirection: "column",
          overflow: "hidden",
          boxShadow: "0 25px 50px -12px rgba(var(--rgb-shade), calc(0.5 * var(--shade-k)))",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div
          style={{
            padding: "16px 20px",
            borderBottom: "1px solid var(--c-27272a)",
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
          }}
        >
          <div>
            <h3 style={{ margin: 0, fontSize: 16, fontWeight: 600, color: "var(--c-ffffff)" }}>
              {titleText}
            </h3>
            <div style={{ fontSize: 12, color: "var(--c-a1a1aa)", marginTop: 2 }}>
              {isDuplicateMode
                ? "Copies all classes from the source schedule into a new timetable"
                : "Manage weekly class timetables and alternative schedules"}
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            style={{
              background: "transparent",
              border: "none",
              color: "var(--c-a1a1aa)",
              cursor: "pointer",
              fontSize: 18,
            }}
          >
            ✕
          </button>
        </div>

        {/* Body */}
        <form onSubmit={handleSubmit} style={{ padding: "20px", display: "flex", flexDirection: "column", gap: 16 }}>
          {error && (
            <div
              style={{
                padding: "10px 14px",
                background: "rgba(239, 68, 68, 0.12)",
                border: "1px solid rgba(239, 68, 68, 0.3)",
                borderRadius: 8,
                color: "var(--c-fca5a5)",
                fontSize: 13,
              }}
            >
              {error}
            </div>
          )}

          <div>
            <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
              Schedule Name *
            </label>
            <input
              type="text"
              className="input"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. Main Schedule, Summer Timetable, Ramadan Classes"
              style={{ width: "100%", fontSize: 13 }}
              required
              autoFocus
            />
          </div>

          {!isDuplicateMode && (
            <div>
              <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
                Description / Purpose (Optional)
              </label>
              <textarea
                className="input"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                placeholder="e.g. Regular weekly classes operating during standard gym hours"
                rows={2}
                style={{ width: "100%", fontSize: 13, resize: "none" }}
              />
            </div>
          )}

          {!isDuplicateMode && (
            <div style={{ paddingTop: 4 }}>
              <label style={{ display: "flex", alignItems: "center", gap: 8, cursor: "pointer", fontSize: 13, color: "var(--c-e4e4e7)" }}>
                <input
                  type="checkbox"
                  checked={isMain}
                  onChange={(e) => setIsMain(e.target.checked)}
                  style={{ accentColor: "var(--c-3b82f6)", width: 16, height: 16 }}
                />
                <span>
                  <strong>Set as Main Schedule</strong> (Default active schedule for the gym)
                </span>
              </label>
            </div>
          )}

          {/* Footer */}
          <div
            style={{
              display: "flex",
              justifyContent: "flex-end",
              gap: 10,
              paddingTop: 14,
              borderTop: "1px solid var(--c-27272a)",
            }}
          >
            <button
              type="button"
              className="button ghost"
              onClick={onClose}
              disabled={saving}
              style={{ fontSize: 13 }}
            >
              Cancel
            </button>
            <button
              type="submit"
              className="button primary"
              disabled={saving}
              style={{ fontSize: 13, minWidth: 100 }}
            >
              {saving ? "Saving..." : isDuplicateMode ? "Duplicate" : editingSchedule ? "Update" : "Create Schedule"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

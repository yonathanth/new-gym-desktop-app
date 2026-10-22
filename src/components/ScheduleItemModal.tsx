import { useState, useEffect } from "react";
import type {
  ScheduleItemDto,
  CreateScheduleItemInput,
  UpdateScheduleItemInput,
  StaffDto,
} from "../api/tauri";
import {
  scheduleItemCreate,
  scheduleItemUpdate,
  scheduleItemDelete,
  staffList,
} from "../api/tauri";

interface ScheduleItemModalProps {
  open: boolean;
  scheduleId: number;
  editingItem?: ScheduleItemDto | null;
  initialDay?: number;
  initialPeriod?: "morning" | "afternoon";
  onClose: () => void;
  onSaved: () => void;
}

const DAYS_OF_WEEK = [
  { value: 1, label: "Monday" },
  { value: 2, label: "Tuesday" },
  { value: 3, label: "Wednesday" },
  { value: 4, label: "Thursday" },
  { value: 5, label: "Friday" },
  { value: 6, label: "Saturday" },
  { value: 7, label: "Sunday" },
];

const QUICK_ACTIVITIES = [
  "Aerobics",
  "Crossfit",
  "Zumba",
  "Boxing",
  "HIIT",
  "Yoga",
  "Open Gym",
  "Spinning",
  "Bodybuilding",
];

const COLOR_PALETTE = [
  { hex: "#3b82f6", name: "Blue" },
  { hex: "#10b981", name: "Emerald" },
  { hex: "#f59e0b", name: "Amber" },
  { hex: "#ec4899", name: "Pink" },
  { hex: "#8b5cf6", name: "Purple" },
  { hex: "#06b6d4", name: "Cyan" },
];

export default function ScheduleItemModal({
  open,
  scheduleId,
  editingItem,
  initialDay,
  initialPeriod,
  onClose,
  onSaved,
}: ScheduleItemModalProps) {
  const [dayOfWeek, setDayOfWeek] = useState<number>(1);
  const [title, setTitle] = useState("");
  const [startTime, setStartTime] = useState("06:00");
  const [endTime, setEndTime] = useState("07:30");
  const [timePeriod, setTimePeriod] = useState<"morning" | "afternoon">("morning");

  // Trainer assignment: staff member vs custom name
  const [trainerMode, setTrainerMode] = useState<"staff" | "custom">("staff");
  const [staffId, setStaffId] = useState<number | "">("");
  const [customTrainerName, setCustomTrainerName] = useState("");

  const [room, setRoom] = useState("");
  const [color, setColor] = useState("var(--c-3b82f6)");
  const [capacity, setCapacity] = useState("");
  const [notes, setNotes] = useState("");

  const [staffCatalog, setStaffCatalog] = useState<StaffDto[]>([]);
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      staffList({ limit: 100, offset: 0 })
        .then((res) => {
          setStaffCatalog(Array.isArray(res) ? res : []);
        })
        .catch(() => setStaffCatalog([]));
    }
  }, [open]);

  useEffect(() => {
    if (editingItem) {
      setDayOfWeek(editingItem.day_of_week);
      setTitle(editingItem.title);
      setStartTime(editingItem.start_time);
      setEndTime(editingItem.end_time);
      setTimePeriod(editingItem.time_period || "morning");

      if (editingItem.staff_id) {
        setTrainerMode("staff");
        setStaffId(editingItem.staff_id);
        setCustomTrainerName("");
      } else if (editingItem.custom_trainer_name) {
        setTrainerMode("custom");
        setCustomTrainerName(editingItem.custom_trainer_name);
        setStaffId("");
      } else {
        setTrainerMode("staff");
        setStaffId("");
        setCustomTrainerName("");
      }

      setRoom(editingItem.room || "");
      setColor(editingItem.color || "#3b82f6");
      setCapacity(editingItem.capacity ? String(editingItem.capacity) : "");
      setNotes(editingItem.notes || "");
    } else {
      setDayOfWeek(initialDay || 1);
      setTitle("");
      const isAft = initialPeriod === "afternoon";
      setStartTime(isAft ? "17:00" : "06:00");
      setEndTime(isAft ? "18:30" : "07:30");
      setTimePeriod(initialPeriod || "morning");
      setTrainerMode("staff");
      setStaffId("");
      setCustomTrainerName("");
      setRoom("");
      setColor("#3b82f6");
      setCapacity("");
      setNotes("");
    }
    setError(null);
  }, [editingItem, initialDay, initialPeriod, open]);

  if (!open) return null;

  // Auto-detect period when startTime changes
  const handleStartTimeChange = (val: string) => {
    setStartTime(val);
    const hour = parseInt(val.split(":")[0], 10);
    if (!isNaN(hour)) {
      setTimePeriod(hour >= 12 ? "afternoon" : "morning");
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);

    const trimmedTitle = title.trim();
    if (!trimmedTitle) {
      setError("Please enter a class or activity title.");
      return;
    }

    if (!startTime || !endTime) {
      setError("Please specify both start and end time.");
      return;
    }

    if (startTime >= endTime) {
      setError("Start time must be before end time.");
      return;
    }

    const resolvedStaffId = trainerMode === "staff" && staffId !== "" ? Number(staffId) : null;
    const resolvedCustomTrainer = trainerMode === "custom" ? customTrainerName.trim() || null : null;
    const capNum = capacity ? parseInt(capacity, 10) : undefined;

    setSaving(true);
    try {
      if (editingItem) {
        const input: UpdateScheduleItemInput = {
          day_of_week: dayOfWeek,
          title: trimmedTitle,
          start_time: startTime,
          end_time: endTime,
          time_period: timePeriod,
          staff_id: resolvedStaffId,
          custom_trainer_name: resolvedCustomTrainer,
          room: room.trim() || undefined,
          color,
          capacity: isNaN(capNum!) ? undefined : capNum,
          notes: notes.trim() || undefined,
        };
        await scheduleItemUpdate(editingItem.id, input);
      } else {
        const input: CreateScheduleItemInput = {
          schedule_id: scheduleId,
          day_of_week: dayOfWeek,
          title: trimmedTitle,
          start_time: startTime,
          end_time: endTime,
          time_period: timePeriod,
          staff_id: resolvedStaffId,
          custom_trainer_name: resolvedCustomTrainer,
          room: room.trim() || undefined,
          color,
          capacity: isNaN(capNum!) ? undefined : capNum,
          notes: notes.trim() || undefined,
        };
        await scheduleItemCreate(input);
      }
      onSaved();
      onClose();
    } catch (err: any) {
      setError(err?.message || String(err) || "Failed to save schedule session");
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = async () => {
    if (!editingItem) return;
    setDeleting(true);
    try {
      await scheduleItemDelete(editingItem.id);
      onSaved();
      onClose();
    } catch (err: any) {
      setError(err?.message || String(err) || "Failed to delete schedule session");
    } finally {
      setDeleting(false);
    }
  };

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
          maxWidth: 560,
          maxHeight: "92vh",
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
              {editingItem ? "Edit Class / Session" : "Schedule Class / Session"}
            </h3>
            <div style={{ fontSize: 12, color: "var(--c-a1a1aa)", marginTop: 2 }}>
              Add classes to timetable with assigned staff or guest trainers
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

        {/* Form Body */}
        <form
          onSubmit={handleSubmit}
          style={{
            overflowY: "auto",
            padding: "20px",
            display: "flex",
            flexDirection: "column",
            gap: 16,
          }}
        >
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

          {/* Day of Week */}
          <div>
            <label className="label" style={{ fontSize: 12, marginBottom: 6, display: "block", color: "var(--c-e4e4e7)" }}>
              Day of Week *
            </label>
            <div style={{ display: "grid", gridTemplateColumns: "repeat(7, 1fr)", gap: 4 }}>
              {DAYS_OF_WEEK.map((d) => (
                <button
                  key={d.value}
                  type="button"
                  onClick={() => setDayOfWeek(d.value)}
                  style={{
                    padding: "6px 2px",
                    borderRadius: 6,
                    border: dayOfWeek === d.value ? "1px solid var(--c-3b82f6)" : "1px solid var(--c-3f3f46)",
                    background: dayOfWeek === d.value ? "rgba(59, 130, 246, 0.2)" : "rgba(var(--rgb-ov), 0.03)",
                    color: dayOfWeek === d.value ? "var(--c-93c5fd)" : "var(--c-a1a1aa)",
                    fontSize: 11.5,
                    fontWeight: 600,
                    cursor: "pointer",
                    textAlign: "center",
                  }}
                >
                  {d.label.slice(0, 3)}
                </button>
              ))}
            </div>
          </div>

          {/* Title & Quick Suggestions */}
          <div>
            <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
              Class / Activity Name *
            </label>
            <input
              type="text"
              className="input"
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              placeholder="e.g. Morning Aerobics, Crossfit WOD, Pro Boxing"
              style={{ width: "100%", fontSize: 13 }}
              required
            />
            {/* Quick chips */}
            <div style={{ display: "flex", flexWrap: "wrap", gap: 4, marginTop: 6 }}>
              {QUICK_ACTIVITIES.map((act) => (
                <button
                  key={act}
                  type="button"
                  onClick={() => setTitle(act)}
                  style={{
                    padding: "2px 8px",
                    borderRadius: 4,
                    background: title === act ? "rgba(59, 130, 246, 0.25)" : "rgba(var(--rgb-ov), 0.05)",
                    border: title === act ? "1px solid var(--c-3b82f6)" : "1px solid var(--c-27272e)",
                    color: title === act ? "var(--c-93c5fd)" : "var(--c-a1a1aa)",
                    fontSize: 11,
                    cursor: "pointer",
                  }}
                >
                  {act}
                </button>
              ))}
            </div>
          </div>

          {/* Times & Period */}
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 10 }}>
            <div>
              <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
                Start Time *
              </label>
              <input
                type="time"
                className="input"
                value={startTime}
                onChange={(e) => handleStartTimeChange(e.target.value)}
                style={{ width: "100%", fontSize: 13 }}
                required
              />
            </div>

            <div>
              <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
                End Time *
              </label>
              <input
                type="time"
                className="input"
                value={endTime}
                onChange={(e) => setEndTime(e.target.value)}
                style={{ width: "100%", fontSize: 13 }}
                required
              />
            </div>

            <div>
              <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
                Time Period
              </label>
              <div style={{ display: "flex", gap: 4 }}>
                <button
                  type="button"
                  onClick={() => setTimePeriod("morning")}
                  style={{
                    flex: 1,
                    padding: "7px 4px",
                    borderRadius: 6,
                    border: timePeriod === "morning" ? "1px solid var(--c-3b82f6)" : "1px solid var(--c-3f3f46)",
                    background: timePeriod === "morning" ? "rgba(59, 130, 246, 0.2)" : "rgba(var(--rgb-ov), 0.03)",
                    color: timePeriod === "morning" ? "var(--c-93c5fd)" : "var(--c-a1a1aa)",
                    fontSize: 11.5,
                    fontWeight: 600,
                    cursor: "pointer",
                  }}
                >
                  Morning
                </button>
                <button
                  type="button"
                  onClick={() => setTimePeriod("afternoon")}
                  style={{
                    flex: 1,
                    padding: "7px 4px",
                    borderRadius: 6,
                    border: timePeriod === "afternoon" ? "1px solid var(--c-3b82f6)" : "1px solid var(--c-3f3f46)",
                    background: timePeriod === "afternoon" ? "rgba(59, 130, 246, 0.2)" : "rgba(var(--rgb-ov), 0.03)",
                    color: timePeriod === "afternoon" ? "var(--c-93c5fd)" : "var(--c-a1a1aa)",
                    fontSize: 11.5,
                    fontWeight: 600,
                    cursor: "pointer",
                  }}
                >
                  Afternoon
                </button>
              </div>
            </div>
          </div>

          {/* Trainer Assignment */}
          <div>
            <label className="label" style={{ fontSize: 12, marginBottom: 6, display: "block", color: "var(--c-e4e4e7)" }}>
              Trainer / Instructor Assignment
            </label>
            <div style={{ display: "flex", gap: 8, marginBottom: 8 }}>
              <label
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 6,
                  fontSize: 12.5,
                  color: "var(--c-e4e4e7)",
                  cursor: "pointer",
                  padding: "6px 12px",
                  background: trainerMode === "staff" ? "rgba(59, 130, 246, 0.15)" : "rgba(var(--rgb-ov), 0.03)",
                  border: trainerMode === "staff" ? "1px solid var(--c-3b82f6)" : "1px solid var(--c-3f3f46)",
                  borderRadius: 6,
                  flex: 1,
                }}
              >
                <input
                  type="radio"
                  name="trainerMode"
                  checked={trainerMode === "staff"}
                  onChange={() => setTrainerMode("staff")}
                  style={{ accentColor: "var(--c-3b82f6)" }}
                />
                <span>Gym Staff Member</span>
              </label>

              <label
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 6,
                  fontSize: 12.5,
                  color: "var(--c-e4e4e7)",
                  cursor: "pointer",
                  padding: "6px 12px",
                  background: trainerMode === "custom" ? "rgba(59, 130, 246, 0.15)" : "rgba(var(--rgb-ov), 0.03)",
                  border: trainerMode === "custom" ? "1px solid var(--c-3b82f6)" : "1px solid var(--c-3f3f46)",
                  borderRadius: 6,
                  flex: 1,
                }}
              >
                <input
                  type="radio"
                  name="trainerMode"
                  checked={trainerMode === "custom"}
                  onChange={() => setTrainerMode("custom")}
                  style={{ accentColor: "var(--c-3b82f6)" }}
                />
                <span>Custom / Guest Instructor</span>
              </label>
            </div>

            {trainerMode === "staff" ? (
              <select
                className="select"
                value={staffId}
                onChange={(e) => setStaffId(e.target.value === "" ? "" : Number(e.target.value))}
                style={{ width: "100%", fontSize: 13 }}
              >
                <option value="">-- No specific staff assigned --</option>
                {staffCatalog.map((st) => (
                  <option key={st.id} value={st.id}>
                    {st.full_name} {st.role ? `(${st.role})` : ""}
                  </option>
                ))}
              </select>
            ) : (
              <input
                type="text"
                className="input"
                value={customTrainerName}
                onChange={(e) => setCustomTrainerName(e.target.value)}
                placeholder="e.g. Coach Abel (Freelance), Sarah K. (Guest Instructor)"
                style={{ width: "100%", fontSize: 13 }}
              />
            )}
          </div>

          {/* Room & Color */}
          <div style={{ display: "grid", gridTemplateColumns: "1.2fr 1fr", gap: 10 }}>
            <div>
              <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
                Room / Area (Optional)
              </label>
              <input
                type="text"
                className="input"
                value={room}
                onChange={(e) => setRoom(e.target.value)}
                placeholder="e.g. Studio A, Main Floor, Boxing Ring"
                style={{ width: "100%", fontSize: 13 }}
              />
            </div>

            <div>
              <label className="label" style={{ fontSize: 12, marginBottom: 6, display: "block", color: "var(--c-e4e4e7)" }}>
                Color Tag
              </label>
              <div style={{ display: "flex", gap: 6, alignItems: "center", height: 38 }}>
                {COLOR_PALETTE.map((c) => (
                  <button
                    key={c.hex}
                    type="button"
                    title={c.name}
                    onClick={() => setColor(c.hex)}
                    style={{
                      width: 24,
                      height: 24,
                      borderRadius: "50%",
                      background: c.hex,
                      border: color === c.hex ? "2px solid var(--c-ffffff)" : "2px solid transparent",
                      cursor: "pointer",
                      boxShadow: color === c.hex ? "0 0 0 1px var(--c-3b82f6)" : "none",
                    }}
                  />
                ))}
              </div>
            </div>
          </div>

          {/* Capacity & Notes */}
          <div style={{ display: "grid", gridTemplateColumns: "1fr 2fr", gap: 10 }}>
            <div>
              <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
                Capacity (Optional)
              </label>
              <input
                type="number"
                min="1"
                className="input"
                value={capacity}
                onChange={(e) => setCapacity(e.target.value)}
                placeholder="e.g. 25"
                style={{ width: "100%", fontSize: 13 }}
              />
            </div>

            <div>
              <label className="label" style={{ fontSize: 12, marginBottom: 4, display: "block", color: "var(--c-e4e4e7)" }}>
                Notes (Optional)
              </label>
              <input
                type="text"
                className="input"
                value={notes}
                onChange={(e) => setNotes(e.target.value)}
                placeholder="e.g. Bring boxing wraps and water"
                style={{ width: "100%", fontSize: 13 }}
              />
            </div>
          </div>

          {/* Footer Actions */}
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              paddingTop: 12,
              borderTop: "1px solid var(--c-27272a)",
            }}
          >
            {editingItem ? (
              <button
                type="button"
                className="button danger"
                onClick={handleDelete}
                disabled={deleting || saving}
                style={{ fontSize: 12.5 }}
              >
                {deleting ? "Deleting..." : "Delete Session"}
              </button>
            ) : (
              <div />
            )}

            <div style={{ display: "flex", gap: 8 }}>
              <button
                type="button"
                className="button ghost"
                onClick={onClose}
                disabled={saving || deleting}
                style={{ fontSize: 13 }}
              >
                Cancel
              </button>
              <button
                type="submit"
                className="button primary"
                disabled={saving || deleting}
                style={{ fontSize: 13, minWidth: 100 }}
              >
                {saving ? "Saving..." : editingItem ? "Update Session" : "Add to Schedule"}
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
}

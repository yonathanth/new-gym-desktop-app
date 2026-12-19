import { useState, useEffect } from "react";
import {
  usageServiceCreate,
  usageServiceUpdate,
  type UsageServiceDto,
  type UsageServiceCategory,
  MAX_DOOR_ACCESS_HOURS,
} from "../api/tauri";
import ColorPicker from "./ColorPicker";
import { sponsoredSet } from "../api/tauri";
import { announceSponsoredChange, useSponsored } from "../hooks/useSponsored";
import { SponsoredToggle } from "./Sponsored";

interface Props {
  open: boolean;
  onClose: () => void;
  initial?: UsageServiceDto | null;
  onSaved: () => void;
}

/**
 * Whether a drop-in of this service opens the door, stored as door_access_hours:
 * "default" (null) keeps what the category does without a setting of its own (a Daily
 * pass uses the hours in Settings → Access Device, others open nothing), "hours" sets
 * this service's own length, "off" (0) never opens it.
 */
type DoorMode = "default" | "hours" | "off";

function doorModeOf(hours: number | null | undefined): DoorMode {
  if (hours == null) return "default";
  return hours === 0 ? "off" : "hours";
}

const categories: { id: UsageServiceCategory; label: string }[] = [
  { id: "daily_pass", label: "Daily Pass / Walk-in" },
  { id: "spa", label: "Spa Treatment" },
  { id: "sauna_steam", label: "Sauna & Steam" },
  { id: "swimming", label: "Swimming Pool" },
  { id: "fitness", label: "Fitness / Single Session" },
  { id: "recovery", label: "Recovery & Wellness" },
  { id: "beauty", label: "Beauty Services" },
  { id: "other", label: "Other" },
];


export default function UsageServiceModal({
  open,
  onClose,
  initial,
  onSaved,
}: Props) {
  const [name, setName] = useState("");
  const [category, setCategory] = useState<UsageServiceCategory>("daily_pass");
  const [description, setDescription] = useState("");
  const [price, setPrice] = useState("0");
  const [status, setStatus] = useState<"active" | "inactive">("active");
  const [color, setColor] = useState("");
  const [doorMode, setDoorMode] = useState<DoorMode>("default");
  const [doorHours, setDoorHours] = useState("24");
  // Whether people can be put on it freely, or only by those allowed to (see Sponsored).
  const { isSponsored } = useSponsored();
  const wasSponsored = initial ? isSponsored("usage_service", initial.id) : false;
  const [sponsored, setSponsored] = useState(false);
  useEffect(() => {
    if (open) setSponsored(wasSponsored);
  }, [open, wasSponsored]);

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      if (initial) {
        setName(initial.name);
        setCategory(initial.category);
        setDescription(initial.description || "");
        setPrice(String(initial.price));
        setStatus(initial.status);
        setColor(initial.color || "");
        setDoorMode(doorModeOf(initial.door_access_hours));
        setDoorHours(initial.door_access_hours ? String(initial.door_access_hours) : "24");
      } else {
        setName("");
        setCategory("daily_pass");
        setDescription("");
        setPrice("150");
        setStatus("active");
        setColor("");
        setDoorMode("default");
        setDoorHours("24");
      }
      setError(null);
    }
  }, [open, initial]);

  if (!open) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const cleanName = name.trim();
    if (!cleanName) {
      setError("Service name is required");
      return;
    }

    const priceNum = parseFloat(price);
    if (isNaN(priceNum) || priceNum < 0) {
      setError("Price must be a valid non-negative number");
      return;
    }

    const hoursNum = Number(doorHours);
    if (doorMode === "hours" && (!Number.isInteger(hoursNum) || hoursNum < 1 || hoursNum > MAX_DOOR_ACCESS_HOURS)) {
      setError(`Door access must be a whole number of hours, 1 to ${MAX_DOOR_ACCESS_HOURS}`);
      return;
    }
    const door_access_hours = doorMode === "default" ? null : doorMode === "off" ? 0 : hoursNum;

    setLoading(true);
    setError(null);

    try {
      if (initial) {
        await usageServiceUpdate(initial.id, {
          name: cleanName,
          category,
          description: description.trim() || null,
          price: priceNum,
          status,
          color: color || null,
          door_access_hours,
        });
        if (sponsored !== wasSponsored) {
          await sponsoredSet("usage_service", initial.id, sponsored);
          announceSponsoredChange();
        }
      } else {
        const created = await usageServiceCreate({
          name: cleanName,
          category,
          description: description.trim() || null,
          price: priceNum,
          color: color || null,
          door_access_hours,
        });
        if (sponsored !== wasSponsored) {
          await sponsoredSet("usage_service", created.id, sponsored);
          announceSponsoredChange();
        }
      }

      onSaved();
      onClose();
    } catch (err: any) {
      const msg =
        err?.message ||
        (typeof err === "string" ? err : null) ||
        (typeof err?.data === "string" ? err.data : null) ||
        JSON.stringify(err) ||
        "Failed to save service";
      setError(msg);
    } finally {
      setLoading(false);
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
        zIndex: 10000,
        padding: 16,
      }}
    >
      <div
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 12,
          width: "100%",
          maxWidth: 520,
          maxHeight: "90vh",
          display: "flex",
          flexDirection: "column",
          overflow: "hidden",
          boxShadow: "0 20px 40px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
        }}
      >
        {/* Header */}
        <div
          style={{
            padding: "18px 24px",
            borderBottom: "1px solid var(--c-27272e)",
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
          }}
        >
          <div>
            <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
              {initial ? "Edit Drop-In Offering" : "New Drop-In Offering"}
            </h3>
            <p style={{ margin: "2px 0 0", fontSize: 12.5, color: "var(--c-94a3b8)" }}>
              Configure offerings available for day passes, spa sessions, and facility visits.
            </p>
          </div>
          <button
            type="button"
            className="button ghost"
            onClick={onClose}
            style={{ padding: "4px 8px", fontSize: 13, color: "var(--c-94a3b8)" }}
          >
            ✕
          </button>
        </div>

        {/* Body */}
        <form onSubmit={handleSubmit} style={{ overflowY: "auto", padding: "20px 24px", display: "flex", flexDirection: "column", gap: 14 }}>
          {error && (
            <div
              style={{
                background: "rgba(239, 68, 68, 0.1)",
                border: "1px solid rgba(239, 68, 68, 0.3)",
                color: "var(--c-f87171)",
                padding: "8px 12px",
                borderRadius: 6,
                fontSize: 13,
              }}
            >
              {error}
            </div>
          )}

          {/* Name */}
          <div>
            <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 5 }}>
              Service Name *
            </label>
            <input
              type="text"
              className="input"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. Day Pass - Gym Workout, Sauna & Steam Session"
              style={{ width: "100%" }}
              required
            />
          </div>

          {/* Category */}
          <div>
            <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 5 }}>
              Category *
            </label>
            <select
              className="input"
              value={category}
              onChange={(e) => setCategory(e.target.value as UsageServiceCategory)}
              style={{ width: "100%" }}
              required
            >
              {categories.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.label}
                </option>
              ))}
            </select>
          </div>

          {/* Price */}
          <div>
            <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 5 }}>
              Standard Price (ETB) *
            </label>
            <input
              type="number"
              min="0"
              step="any"
              className="input"
              value={price}
              onChange={(e) => setPrice(e.target.value)}
              placeholder="0.00"
              style={{ width: "100%", fontFamily: "monospace", fontWeight: 700 }}
              required
            />
          </div>

          {/* Door access */}
          <div>
            <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 5 }}>
              Opens the door
            </label>
            <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
              <select
                className="input"
                value={doorMode}
                onChange={(e) => setDoorMode(e.target.value as DoorMode)}
                style={{ flex: "1 1 200px" }}
              >
                <option value="default">
                  {category === "daily_pass" ? "Default (hours set in Settings → Access Device)" : "Default (does not open the door)"}
                </option>
                <option value="hours">For a set number of hours</option>
                <option value="off">Never</option>
              </select>
              {doorMode === "hours" && (
                <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                  <input
                    type="number"
                    min={1}
                    max={MAX_DOOR_ACCESS_HOURS}
                    step={1}
                    className="input"
                    value={doorHours}
                    onChange={(e) => setDoorHours(e.target.value)}
                    style={{ width: 90, fontFamily: "monospace", fontWeight: 700 }}
                  />
                  <span style={{ fontSize: 12.5, color: "var(--c-94a3b8)" }}>hours after it is bought</span>
                </span>
              )}
            </div>
            <div style={{ fontSize: 11.5, color: "var(--c-64748b)", marginTop: 5, lineHeight: 1.45 }}>
              A walk-in&apos;s face or fingerprint is taken at the terminal after the sale, with a PIN as backup; a member
              uses their own. The terminals stop it at the end time and remove the visitor afterwards.
            </div>
          </div>

          {/* Description */}
          <div>
            <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 5 }}>
              Description (Optional)
            </label>
            <textarea
              className="input"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="Brief details about what is included in this day pass or session..."
              rows={2}
              style={{ width: "100%", resize: "vertical" }}
            />
          </div>

          <ColorPicker value={color} onChange={setColor} />

          {/* Status (when editing) */}
          {initial && (
            <div>
              <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 5 }}>
                Status
              </label>
              <select
                className="input"
                value={status}
                onChange={(e) => setStatus(e.target.value as "active" | "inactive")}
                style={{ width: "100%" }}
              >
                <option value="active">Active</option>
                <option value="inactive">Inactive</option>
              </select>
            </div>
          )}

          <SponsoredToggle checked={sponsored} onChange={setSponsored} noun="drop-in" />

          {/* Footer */}
          <div
            style={{
              display: "flex",
              justifyContent: "flex-end",
              gap: 10,
              paddingTop: 12,
              borderTop: "1px solid var(--c-27272e)",
              marginTop: 6,
            }}
          >
            <button
              type="button"
              className="button ghost"
              onClick={onClose}
              disabled={loading}
              style={{ padding: "8px 16px" }}
            >
              Cancel
            </button>
            <button
              type="submit"
              className="button primary"
              disabled={loading}
              style={{ padding: "8px 20px", fontWeight: 700, background: "var(--c-f1f5f9)", color: "var(--c-0f172a)" }}
            >
              {loading ? "Saving..." : initial ? "Save Changes" : "Create Offering"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

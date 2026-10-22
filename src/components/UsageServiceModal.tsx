import { useState, useEffect } from "react";
import {
  usageServiceCreate,
  usageServiceUpdate,
  type UsageServiceDto,
  type UsageServiceCategory,
} from "../api/tauri";

interface Props {
  open: boolean;
  onClose: () => void;
  initial?: UsageServiceDto | null;
  onSaved: () => void;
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

const colorPalette = [
  "#38bdf8", // sky
  "#818cf8", // indigo
  "#c084fc", // purple
  "#f472b6", // pink
  "#fb7185", // rose
  "#fb923c", // orange
  "#facc15", // yellow
  "#4ade80", // green
  "#2dd4bf", // teal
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
  const [color, setColor] = useState("var(--c-38bdf8)");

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
        setColor(initial.color || "#38bdf8");
      } else {
        setName("");
        setCategory("daily_pass");
        setDescription("");
        setPrice("150");
        setStatus("active");
        setColor("#38bdf8");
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
          color,
        });
      } else {
        await usageServiceCreate({
          name: cleanName,
          category,
          description: description.trim() || null,
          price: priceNum,
          color,
        });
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

          {/* Color Accent Picker */}
          <div>
            <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
              Color Accent
            </label>
            <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
              {colorPalette.map((c) => (
                <div
                  key={c}
                  onClick={() => setColor(c)}
                  style={{
                    width: 24,
                    height: 24,
                    borderRadius: "50%",
                    background: c,
                    cursor: "pointer",
                    border: color === c ? "2px solid var(--c-ffffff)" : "2px solid transparent",
                    boxShadow: color === c ? "0 0 8px " + c : "none",
                    transition: "transform 100ms ease",
                    transform: color === c ? "scale(1.15)" : "scale(1)",
                  }}
                />
              ))}
            </div>
          </div>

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

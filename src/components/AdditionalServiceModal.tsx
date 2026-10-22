import { useState, useEffect } from "react";
import FreezeRuleEditor from "./FreezeRuleEditor";
import { freezeRuleGet, freezeRuleSet, type FreezeRule } from "../api/tauri";
import {
  additionalServiceCreate,
  additionalServiceUpdate,
  serviceList,
  type AdditionalServiceDto,
  type ServiceDto,
  type AdditionalServiceCategory,
} from "../api/tauri";

interface Props {
  open: boolean;
  onClose: () => void;
  service: AdditionalServiceDto | null;
  onSaved: () => void;
}

const CATEGORY_OPTIONS: { id: AdditionalServiceCategory; label: string }[] = [
  { id: "classes", label: "Classes" },
  { id: "personal_trainer", label: "Personal Trainer" },
  { id: "recovery_wellness", label: "Recovery & Wellness" },
  { id: "beauty_services", label: "Beauty Services" },
  { id: "others", label: "Others" },
];

/** A variant row being edited. `key` keeps React rows stable before an id exists. */
interface VariantDraft {
  key: string;
  id?: number;
  name: string;
  period: string;
  price: string;
  status: "active" | "inactive";
}

/** One-click starting points for the common periods. */
const VARIANT_PRESETS: Array<{ name: string; period: number }> = [
  { name: "Monthly", period: 30 },
  { name: "Quarterly", period: 90 },
  { name: "Half-year", period: 180 },
  { name: "Yearly", period: 365 },
];

let draftCounter = 0;
function newDraft(name = "", period = "", price = ""): VariantDraft {
  draftCounter += 1;
  return { key: `new-${draftCounter}`, name, period, price, status: "active" };
}

const PRESET_COLORS = [
  "#38bdf8", // sky
  "#818cf8", // indigo
  "#c084fc", // purple
  "#f472b6", // pink
  "#4ade80", // green
  "#fbbf24", // amber
  "#fb923c", // orange
  "#f87171", // red
];

export default function AdditionalServiceModal({ open, onClose, service, onSaved }: Props) {
  const [name, setName] = useState("");
  const [category, setCategory] = useState<AdditionalServiceCategory>("classes");
  const [description, setDescription] = useState("");
  const [variants, setVariants] = useState<VariantDraft[]>([newDraft("Monthly", "30")]);
  const [freezeRule, setFreezeRule] = useState<FreezeRule>({ max_days: null, max_count: null, mode: "any" });

  useEffect(() => {
    if (!open) return;
    if (!service) {
      setFreezeRule({ max_days: null, max_count: null, mode: "any" });
      return;
    }
    freezeRuleGet("addon", service.id).then(setFreezeRule).catch(() => {});
  }, [service, open]);
  const [status, setStatus] = useState<"active" | "inactive">("active");
  const [color, setColor] = useState(PRESET_COLORS[0]);
  const [selectedMemberships, setSelectedMemberships] = useState<number[]>([]);
  const [availableMemberships, setAvailableMemberships] = useState<ServiceDto[]>([]);
  const [restrictMemberships, setRestrictMemberships] = useState(false);

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    serviceList().then((svcs) => {
      setAvailableMemberships(svcs.filter((s) => s.status === "active"));
    }).catch(console.error);
  }, []);

  useEffect(() => {
    if (service) {
      setName(service.name);
      setCategory((service.category as AdditionalServiceCategory) || "classes");
      setDescription(service.description || "");
      setVariants(
        (service.variants ?? []).length > 0
          ? service.variants.map((v) => ({
              key: `id-${v.id}`,
              id: v.id,
              name: v.name,
              period: String(v.period_days),
              price: String(v.price),
              status: v.status === "inactive" ? "inactive" : "active",
            }))
          : [newDraft("Monthly", "30", String(service.price ?? ""))]
      );
      setStatus((service.status as "active" | "inactive") || "active");
      setColor(service.color || PRESET_COLORS[0]);
      if (service.allowed_membership_ids && service.allowed_membership_ids.length > 0) {
        setRestrictMemberships(true);
        setSelectedMemberships(service.allowed_membership_ids);
      } else {
        setRestrictMemberships(false);
        setSelectedMemberships([]);
      }
    } else {
      setName("");
      setCategory("classes");
      setDescription("");
      setVariants([newDraft("Monthly", "30")]);
      setStatus("active");
      setColor(PRESET_COLORS[0]);
      setRestrictMemberships(false);
      setSelectedMemberships([]);
    }
    setError(null);
  }, [service, open]);

  if (!open) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) {
      setError("Please enter a service name.");
      return;
    }

    // Every row needs a period and a price; the name falls back to the period.
    const cleaned = [];
    for (const v of variants) {
      const period = parseInt(v.period, 10);
      const priceNum = v.price.trim() === "" ? 0 : parseFloat(v.price);
      if (!Number.isFinite(period) || period <= 0) {
        setError("Every variant needs a period of at least 1 day.");
        return;
      }
      if (!Number.isFinite(priceNum) || priceNum < 0) {
        setError("Every variant needs a valid price (0 for free).");
        return;
      }
      cleaned.push({
        id: v.id ?? null,
        name: v.name.trim() || `${period} days`,
        period_days: period,
        price: priceNum,
        status: v.status,
      });
    }
    if (!cleaned.some((v) => v.status === "active")) {
      setError("Add at least one active variant.");
      return;
    }

    setLoading(true);
    setError(null);

    try {
      const allowedIds = restrictMemberships && selectedMemberships.length > 0 ? selectedMemberships : [];

      if (service) {
        await additionalServiceUpdate(service.id, {
          name: name.trim(),
          category,
          description: description.trim() || null,
          status,
          color,
          allowed_membership_ids: allowedIds,
          variants: cleaned,
        });
        await freezeRuleSet("addon", service.id, freezeRule);
      } else {
        const created = await additionalServiceCreate({
          name: name.trim(),
          category,
          description: description.trim() || null,
          status,
          color,
          allowed_membership_ids: allowedIds,
          variants: cleaned,
        });
        await freezeRuleSet("addon", created.id, freezeRule);
      }
      onSaved();
      onClose();
    } catch (err: any) {
      setError(err?.message || "Failed to save service");
    } finally {
      setLoading(false);
    }
  };

  const updateVariant = (key: string, patch: Partial<VariantDraft>) =>
    setVariants((list) => list.map((v) => (v.key === key ? { ...v, ...patch } : v)));
  const removeVariant = (key: string) => setVariants((list) => list.filter((v) => v.key !== key));

  const toggleMembership = (id: number) => {
    if (selectedMemberships.includes(id)) {
      setSelectedMemberships(selectedMemberships.filter((x) => x !== id));
    } else {
      setSelectedMemberships([...selectedMemberships, id]);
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
        zIndex: 9999,
        padding: 20,
      }}
    >
      <div
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 12,
          width: "100%",
          maxWidth: 540,
          maxHeight: "90vh",
          display: "flex",
          flexDirection: "column",
          overflow: "hidden",
          boxShadow: "0 20px 40px rgba(var(--rgb-shade), calc(0.5 * var(--shade-k)))",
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
              {service ? "Edit Add-On Service" : "New Add-On Service"}
            </h3>
            <p style={{ margin: "2px 0 0", fontSize: 12.5, color: "var(--c-94a3b8)" }}>
              Set the details, then the ways it is sold: each variant has its own period and price.
            </p>
          </div>
          <button
            type="button"
            className="button ghost"
            onClick={onClose}
            style={{ padding: "4px 8px", fontSize: 13 }}
          >
            ✕
          </button>
        </div>

        {/* Body */}
        <form onSubmit={handleSubmit} style={{ overflowY: "auto", padding: "20px 24px", display: "flex", flexDirection: "column", gap: 16 }}>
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
            <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
              Service Name *
            </label>
            <input
              type="text"
              className="input"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. Yoga Class, Personal Trainer John, Steam & Sauna"
              style={{ width: "100%" }}
              required
            />
          </div>

          {/* Category */}
          <div>
            <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
              Category *
            </label>
            <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(140px, 1fr))", gap: 8 }}>
              {CATEGORY_OPTIONS.map((cat) => {
                const isSelected = category === cat.id;
                return (
                  <button
                    key={cat.id}
                    type="button"
                    onClick={() => setCategory(cat.id)}
                    style={{
                      background: isSelected ? "rgba(var(--rgb-ov), 0.12)" : "rgba(var(--rgb-ov), 0.03)",
                      border: isSelected ? "1px solid var(--c-ffffff)" : "1px solid var(--c-27272e)",
                      color: isSelected ? "var(--c-ffffff)" : "var(--c-94a3b8)",
                      borderRadius: 8,
                      padding: "8px 12px",
                      fontSize: 12.5,
                      fontWeight: isSelected ? 600 : 500,
                      cursor: "pointer",
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "center",
                      gap: 8,
                      transition: "all 120ms ease",
                    }}
                  >
                    <span>{cat.label}</span>
                  </button>
                );
              })}
            </div>
          </div>

          {/* Variants: each way the add-on is sold, with its own period and price. */}
          <div style={{ background: "var(--c-1b1b22)", padding: "12px 14px", borderRadius: 8, border: "1px solid var(--c-27272e)", display: "grid", gap: 10 }}>
            <div>
              <div style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>Variants *</div>
              <div style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
                Members pick one when subscribing. Its period sets the expiry; a price of 0 makes it free.
              </div>
            </div>

            <div style={{ display: "grid", gridTemplateColumns: "1.4fr 0.8fr 1fr 28px", gap: 8, fontSize: 11, color: "var(--c-64748b)" }}>
              <span>Name</span>
              <span>Period (days)</span>
              <span>Price (ETB)</span>
              <span />
            </div>
            {variants.map((v) => {
              const retired = v.status === "inactive";
              return (
                <div
                  key={v.key}
                  style={{
                    display: "grid",
                    gridTemplateColumns: "1.4fr 0.8fr 1fr 28px",
                    gap: 8,
                    alignItems: "center",
                    opacity: retired ? 0.55 : 1,
                  }}
                >
                  <input
                    className="input"
                    value={v.name}
                    onChange={(e) => updateVariant(v.key, { name: e.target.value })}
                    placeholder={v.period ? `${v.period} days` : "e.g. Monthly"}
                    style={{ fontSize: 13 }}
                  />
                  <input
                    className="input"
                    type="number"
                    min="1"
                    step="1"
                    value={v.period}
                    onChange={(e) => updateVariant(v.key, { period: e.target.value })}
                    placeholder="30"
                    style={{ fontSize: 13 }}
                  />
                  <input
                    className="input"
                    type="number"
                    min="0"
                    step="any"
                    value={v.price}
                    onChange={(e) => updateVariant(v.key, { price: e.target.value })}
                    placeholder="0"
                    style={{ fontSize: 13, fontWeight: 600 }}
                  />
                  {v.id != null ? (
                    // Saved variants may have been bought, so they are retired rather
                    // than removed; the server keeps any that are in use.
                    <button
                      type="button"
                      title={retired ? "Put back on sale" : "Stop selling this variant"}
                      onClick={() => updateVariant(v.key, { status: retired ? "active" : "inactive" })}
                      style={{
                        width: 28,
                        height: 28,
                        borderRadius: 6,
                        border: "1px solid var(--c-27272e)",
                        background: "transparent",
                        color: "var(--c-94a3b8)",
                        cursor: "pointer",
                        fontSize: 12,
                      }}
                    >
                      {retired ? "↺" : "–"}
                    </button>
                  ) : (
                    <button
                      type="button"
                      title="Remove"
                      onClick={() => removeVariant(v.key)}
                      disabled={variants.length === 1}
                      style={{
                        width: 28,
                        height: 28,
                        borderRadius: 6,
                        border: "1px solid var(--c-27272e)",
                        background: "transparent",
                        color: "var(--c-94a3b8)",
                        cursor: variants.length === 1 ? "default" : "pointer",
                        fontSize: 14,
                      }}
                    >
                      ×
                    </button>
                  )}
                </div>
              );
            })}

            <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center" }}>
              <button
                type="button"
                className="button ghost"
                onClick={() => setVariants((list) => [...list, newDraft()])}
                style={{ fontSize: 12, padding: "4px 10px" }}
              >
                + Add variant
              </button>
              <span style={{ fontSize: 11, color: "var(--c-64748b)", marginLeft: 4 }}>Quick add:</span>
              {VARIANT_PRESETS.filter((p) => !variants.some((v) => Number(v.period) === p.period)).map((p) => (
                <button
                  key={p.period}
                  type="button"
                  onClick={() => setVariants((list) => [...list, newDraft(p.name, String(p.period))])}
                  style={{
                    fontSize: 11.5,
                    padding: "3px 9px",
                    borderRadius: 999,
                    border: "1px solid var(--c-2e2e36)",
                    background: "transparent",
                    color: "var(--c-cbd5e1)",
                    cursor: "pointer",
                  }}
                >
                  {p.name}
                </button>
              ))}
            </div>
          </div>

          <FreezeRuleEditor value={freezeRule} onChange={setFreezeRule} />

          {/* Color & Status */}
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 14 }}>
            <div>
              <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
                Badge Color
              </label>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
                {PRESET_COLORS.map((c) => (
                  <div
                    key={c}
                    onClick={() => setColor(c)}
                    style={{
                      width: 22,
                      height: 22,
                      borderRadius: "50%",
                      background: c,
                      cursor: "pointer",
                      boxShadow: color === c ? "0 0 0 2px var(--c-ffffff)" : "none",
                      transform: color === c ? "scale(1.15)" : "scale(1)",
                      transition: "all 120ms ease",
                    }}
                  />
                ))}
              </div>
            </div>

            <div>
              <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
                Status
              </label>
              <select
                className="input"
                value={status}
                onChange={(e) => setStatus(e.target.value as "active" | "inactive")}
                style={{ width: "100%" }}
              >
                <option value="active">Active (Available)</option>
                <option value="inactive">Inactive (Hidden)</option>
              </select>
            </div>
          </div>

          {/* Description */}
          <div>
            <label style={{ display: "block", fontSize: 12.5, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 6 }}>
              Description & Terms (Optional)
            </label>
            <textarea
              className="input"
              rows={2}
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="e.g. Access to morning sessions from 6 AM to 10 AM..."
              style={{ width: "100%", resize: "vertical" }}
            />
          </div>

          {/* Associated Memberships Restriction */}
          <div style={{ borderTop: "1px solid var(--c-27272e)", paddingTop: 14 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 8 }}>
              <div>
                <div style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>Membership Restriction</div>
                <div style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
                  Limit this add-on to members with specific membership plans.
                </div>
              </div>
              <label style={{ display: "flex", alignItems: "center", gap: 8, cursor: "pointer", fontSize: 12.5, color: "var(--c-cbd5e1)" }}>
                <input
                  type="checkbox"
                  checked={restrictMemberships}
                  onChange={(e) => setRestrictMemberships(e.target.checked)}
                />
                Restrict
              </label>
            </div>

            {restrictMemberships && (
              <div
                style={{
                  background: "var(--c-0e0e11)",
                  border: "1px solid var(--c-27272e)",
                  borderRadius: 8,
                  padding: 10,
                  display: "flex",
                  flexWrap: "wrap",
                  gap: 8,
                  maxHeight: 120,
                  overflowY: "auto",
                }}
              >
                {availableMemberships.map((m) => {
                  const isChecked = selectedMemberships.includes(m.id);
                  return (
                    <div
                      key={m.id}
                      onClick={() => toggleMembership(m.id)}
                      style={{
                        padding: "4px 10px",
                        borderRadius: 6,
                        fontSize: 12,
                        fontWeight: 600,
                        cursor: "pointer",
                        background: isChecked ? "rgba(var(--rgb-ov), 0.15)" : "rgba(var(--rgb-ov), 0.04)",
                        border: isChecked ? "1px solid var(--c-ffffff)" : "1px solid var(--c-27272e)",
                        color: isChecked ? "var(--c-ffffff)" : "var(--c-94a3b8)",
                        transition: "all 120ms ease",
                      }}
                    >
                      {m.name}
                    </div>
                  );
                })}
              </div>
            )}
          </div>

          {/* Footer Actions */}
          <div
            style={{
              display: "flex",
              justifyContent: "flex-end",
              gap: 10,
              paddingTop: 10,
              borderTop: "1px solid var(--c-27272e)",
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
              className="button"
              disabled={loading}
              style={{ padding: "8px 20px", fontWeight: 600 }}
            >
              {loading ? "Saving..." : service ? "Save Changes" : "Create Service"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

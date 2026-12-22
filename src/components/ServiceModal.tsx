import { useEffect, useMemo, useState } from "react";
import FreezeRuleEditor from "./FreezeRuleEditor";
import { freezeRuleGet, freezeRuleSet, type FreezeRule } from "../api/tauri";
import type { CreateServiceInput, GroupPricing, ServiceDto } from "../api/tauri";
import { serviceCreate, serviceUpdate, accessScheduleList, serviceSetAccessSchedule, type AccessScheduleDto } from "../api/tauri";
import ColorPicker from "./ColorPicker";
import { sponsoredSet } from "../api/tauri";
import { announceSponsoredChange, useSponsored } from "../hooks/useSponsored";
import { SponsoredToggle } from "./Sponsored";

const categories = [
  "body building",
  "aerobics",
  "with trainer",
  "others",
] as const;
type Category = (typeof categories)[number];

interface Props {
  open: boolean;
  onClose: () => void;
  initial?: ServiceDto | null;
  onSaved?: (svc: ServiceDto) => void;
}

export default function ServiceModal({
  open,
  onClose,
  initial,
  onSaved,
}: Props) {
  const [name, setName] = useState("");
  const [period, setPeriod] = useState<number>(30);
  const [price, setPrice] = useState<number>(0);
  const [category, setCategory] = useState<Category>("body building");
  const [color, setColor] = useState<string>("");
  const [description, setDescription] = useState("");
  const [freezeRule, setFreezeRule] = useState<FreezeRule>({ max_days: null, max_count: null, mode: "any" });
  // Whether people can be put on it freely, or only by those allowed to (see Sponsored).
  const { isSponsored } = useSponsored();
  const wasSponsored = initial ? isSponsored("service", initial.id) : false;
  const [sponsored, setSponsored] = useState(false);
  useEffect(() => {
    if (open) setSponsored(wasSponsored);
  }, [open, wasSponsored]);

  useEffect(() => {
    if (!open) return;
    if (!initial) {
      setFreezeRule({ max_days: null, max_count: null, mode: "any" });
      return;
    }
    freezeRuleGet("membership", initial.id).then(setFreezeRule).catch(() => {});
  }, [initial, open]);

  // Door hours (off-peak): which schedule, if any, limits this plan.
  const [schedules, setSchedules] = useState<AccessScheduleDto[]>([]);
  const [scheduleId, setScheduleId] = useState<number | null>(null);
  const [initialScheduleId, setInitialScheduleId] = useState<number | null>(null);
  useEffect(() => {
    if (!open) return;
    accessScheduleList()
      .then((list) => {
        setSchedules(list);
        const current = initial ? list.find((s) => s.service_ids.includes(initial.id))?.id ?? null : null;
        setScheduleId(current);
        setInitialScheduleId(current);
      })
      .catch(() => {
        setSchedules([]);
        setScheduleId(null);
        setInitialScheduleId(null);
      });
  }, [initial, open]);
  const [maxUsage, setMaxUsage] = useState<number | "" | null>(null);
  const [usageType, setUsageType] = useState<"limited" | "unlimited">(
    "unlimited"
  );
  // A group plan is taken by exactly `groupSize` people at once.
  const [isGroup, setIsGroup] = useState(false);
  const [groupSize, setGroupSize] = useState<number | "">(2);
  const [groupPricing, setGroupPricing] = useState<GroupPricing>("total");
  // "N or more": the size is a minimum and the price is always per person.
  const [groupOpenEnded, setGroupOpenEnded] = useState(false);
  // status is fixed to active for now; no UI control
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (initial) {
      setName(initial.name);
      setPeriod(initial.period);
      setPrice(initial.price);
      setCategory((initial.category as Category) || "body building");
      setColor(initial.color ?? "");
      setDescription(initial.description ?? "");
      setMaxUsage(initial.max_usage_count ?? null);
      setUsageType((initial.usage_type as any) ?? "unlimited");
      setIsGroup(initial.group_size != null);
      setGroupSize(initial.group_size ?? 2);
      setGroupPricing(initial.group_pricing ?? "total");
      setGroupOpenEnded(!!initial.group_open_ended);
      // keep status always active for now
    } else {
      setName("");
      setPeriod(30);
      setPrice(0);
      setCategory("body building");
      setColor("");
      setDescription("");
      setMaxUsage(null);
      setUsageType("unlimited");
      setIsGroup(false);
      setGroupSize(2);
      setGroupPricing("total");
      setGroupOpenEnded(false);
      // keep status always active for now
    }
  }, [initial, open]);

  const title = useMemo(
    () => (initial ? "Edit Service" : "Add New Service"),
    [initial]
  );

  if (!open) return null;

  async function handleSave() {
    setSaving(true);
    setError(null);
    try {
      if (usageType === "limited") {
        const val = maxUsage === "" || maxUsage === null ? 0 : Number(maxUsage);
        if (!val || val <= 0) {
          setError("Max uses is required for limited services");
          setSaving(false);
          return;
        }
      }
      if (isGroup) {
        const n = Number(groupSize);
        if (!Number.isInteger(n) || n < 2 || n > 50) {
          setError("Group size must be a whole number from 2 to 50");
          setSaving(false);
          return;
        }
      }
      const payload: CreateServiceInput = {
        name: name.trim(),
        period: Number(period),
        price: Number(price),
        category,
        color: color || null,
        description: description.trim() || null,
        max_usage_count:
          usageType === "limited"
            ? maxUsage === ""
              ? null
              : (maxUsage as number | null)
            : null,
        usage_type: usageType,
        group_size: isGroup ? Number(groupSize) : null,
        group_pricing: isGroup ? (groupOpenEnded ? "per_person" : groupPricing) : null,
        group_open_ended: isGroup && groupOpenEnded,
        // Editing must not quietly put an inactive plan back on sale.
        status: initial?.status === "inactive" ? "inactive" : "active",
      };
      let saved: ServiceDto;
      if (initial) {
        saved = await serviceUpdate(initial.id, payload);
      } else {
        saved = await serviceCreate(payload);
      }
      await freezeRuleSet("membership", saved.id, freezeRule);
      if (scheduleId !== initialScheduleId) {
        await serviceSetAccessSchedule(saved.id, scheduleId);
      }
      if (sponsored !== wasSponsored) {
        await sponsoredSet("service", saved.id, sponsored);
        announceSponsoredChange();
      }
      onSaved?.(saved);
      onClose();
    } catch (e: any) {
      setError(e?.message || "An error occurred");
    } finally {
      setSaving(false);
    }
  }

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
          maxWidth: 520,
          maxHeight: "90vh",
          overflowY: "auto",
          boxShadow: "0 16px 40px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
        }}
      >
        <h3 style={{ margin: "0 0 16px", fontSize: 17, fontWeight: 700, color: "var(--c-ffffff)" }}>{title}</h3>
        {error ? (
          <div style={{ color: "var(--c-f87171)", fontSize: 13, marginBottom: 12, padding: "8px 12px", background: "rgba(239, 68, 68, 0.1)", borderRadius: 6, border: "1px solid rgba(239, 68, 68, 0.3)" }}>
            {error}
          </div>
        ) : null}

        <label className="label">Package Name</label>
        <input
          className="input"
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="e.g. Elite 3-Month Plan"
          style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
        />

        <div style={{ marginTop: 10 }}>
          <label className="label">
            {!isGroup
              ? "Price (ETB)"
              : groupPricing === "total" && !groupOpenEnded
                ? "Price for the whole group (ETB)"
                : "Price per person (ETB)"}
          </label>
          <input
            type="number"
            className="input"
            value={price}
            onChange={(e) => setPrice(Number(e.target.value))}
            placeholder="2500"
            style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
          />
        </div>

        <div style={{ marginTop: 10 }}>
          <label className="label">Category</label>
          <select
            className="select"
            value={category}
            onChange={(e) => setCategory(e.target.value as Category)}
            style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
          >
            {categories.map((cat) => (
              <option key={cat} value={cat}>
                {cat.charAt(0).toUpperCase() + cat.slice(1)}
              </option>
            ))}
          </select>
        </div>

        <div style={{ marginTop: 10 }}>
          <ColorPicker value={color} onChange={setColor} />
        </div>


        <div style={{ marginTop: 10 }}>
          <label className="label">Package Details & Perks</label>
          <textarea
            className="input"
            rows={3}
            value={description}
            onChange={(e) => setDescription(e.target.value)}
            placeholder="Shower, Locker, Full Equipment Access..."
            style={{ resize: "vertical", background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
          />
        </div>

        <div className="row" style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12, marginTop: 10 }}>
          <div>
            <label className="label">Period (days)</label>
            <input
              type="number"
              className="input"
              value={period}
              onChange={(e) => setPeriod(Number(e.target.value))}
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
            />
          </div>
          <div>
            <label className="label">Usage Type</label>
            <div style={{ display: "flex", gap: 6, marginTop: 2 }}>
              <button
                type="button"
                className={`button ${usageType === "unlimited" ? "" : "ghost"}`}
                onClick={() => {
                  setUsageType("unlimited");
                  setMaxUsage(null);
                }}
                style={{ flex: 1, fontSize: 12, padding: "6px 8px" }}
              >
                Unlimited
              </button>
              <button
                type="button"
                className={`button ${usageType === "limited" ? "" : "ghost"}`}
                onClick={() => {
                  setUsageType("limited");
                  if (maxUsage === null) setMaxUsage(30);
                }}
                style={{ flex: 1, fontSize: 12, padding: "6px 8px" }}
              >
                Limited
              </button>
            </div>
          </div>
        </div>

        {usageType === "limited" && (
          <div style={{ marginTop: 10 }}>
            <label className="label">Max Allowed Check-ins</label>
            <input
              type="number"
              className="input"
              value={maxUsage ?? ""}
              min={1}
              onChange={(e) =>
                setMaxUsage(
                  e.target.value === "" ? "" : Number(e.target.value)
                )
              }
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
            />
          </div>
        )}

        <SponsoredToggle checked={sponsored} onChange={setSponsored} noun="plan" />

        <div style={{ marginTop: 10 }}>
          <label className="label">Door hours</label>
          <select
            className="select"
            value={scheduleId ?? ""}
            onChange={(e) => setScheduleId(e.target.value === "" ? null : Number(e.target.value))}
            style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
          >
            <option value="">Any hour</option>
            {schedules.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name} · {s.summary}
              </option>
            ))}
          </select>
          <div style={{ fontSize: 12, color: "var(--c-94a3b8)", marginTop: 4 }}>
            {schedules.length === 0
              ? "For off-peak plans: add hours with the Door hours button on the Services page."
              : "The door terminal lets people on this plan in only during these hours."}
          </div>
        </div>

        <div
          style={{
            marginTop: 14,
            padding: 12,
            border: "1px solid var(--c-27272e)",
            borderRadius: 8,
          }}
        >
          <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 13, color: "var(--c-e2e8f0)", cursor: "pointer" }}>
            <input type="checkbox" checked={isGroup} onChange={(e) => setIsGroup(e.target.checked)} />
            Group plan
          </label>
          <div style={{ fontSize: 12, color: "var(--c-94a3b8)", marginTop: 4 }}>
            Only a group of this many people can take it, registered together from the Groups page.
            Each person is then managed on their own.
          </div>
          {isGroup && (
            <div style={{ display: "grid", gridTemplateColumns: "1fr 2fr", gap: 12, marginTop: 10 }}>
              <div style={{ gridColumn: "1 / -1" }}>
                <label className="label">Group size</label>
                <div style={{ display: "flex", gap: 6, marginTop: 2 }}>
                  <button
                    type="button"
                    className={`button ${groupOpenEnded ? "ghost" : ""}`}
                    onClick={() => setGroupOpenEnded(false)}
                    style={{ flex: 1, fontSize: 12, padding: "6px 8px" }}
                  >
                    Exactly this many
                  </button>
                  <button
                    type="button"
                    className={`button ${groupOpenEnded ? "" : "ghost"}`}
                    onClick={() => setGroupOpenEnded(true)}
                    style={{ flex: 1, fontSize: 12, padding: "6px 8px" }}
                  >
                    This many or more
                  </button>
                </div>
              </div>
              <div>
                <label className="label">{groupOpenEnded ? "At least" : "People in the group"}</label>
                <input
                  type="number"
                  className="input"
                  min={2}
                  max={50}
                  value={groupSize}
                  onChange={(e) => setGroupSize(e.target.value === "" ? "" : Number(e.target.value))}
                  style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                />
              </div>
              {groupOpenEnded ? (
                <div style={{ fontSize: 12, color: "var(--c-94a3b8)", alignSelf: "end", paddingBottom: 8 }}>
                  Priced per person, so the charge follows how many people join
                  ({Number(groupSize) || 2}+ people).
                </div>
              ) : (
              <div>
                <label className="label">The price is</label>
                <div style={{ display: "flex", gap: 6, marginTop: 2 }}>
                  <button
                    type="button"
                    className={`button ${groupPricing === "total" ? "" : "ghost"}`}
                    onClick={() => setGroupPricing("total")}
                    style={{ flex: 1, fontSize: 12, padding: "6px 8px" }}
                  >
                    For the whole group
                  </button>
                  <button
                    type="button"
                    className={`button ${groupPricing === "per_person" ? "" : "ghost"}`}
                    onClick={() => setGroupPricing("per_person")}
                    style={{ flex: 1, fontSize: 12, padding: "6px 8px" }}
                  >
                    Per person
                  </button>
                </div>
              </div>
              )}
              <div style={{ gridColumn: "1 / -1", fontSize: 12, color: "var(--c-94a3b8)" }}>
                {groupPricing === "total" && !groupOpenEnded
                  ? "Recorded as one payment for the group."
                  : "Recorded as one payment for each person."}
              </div>
            </div>
          )}
        </div>

        <div style={{ marginTop: 14 }}>
          <FreezeRuleEditor value={freezeRule} onChange={setFreezeRule} />
        </div>

        <div
          style={{
            display: "flex",
            justifyContent: "flex-end",
            gap: 10,
            marginTop: 20,
          }}
        >
          <button className="button ghost" onClick={onClose} disabled={saving} style={{ fontSize: 13, padding: "8px 16px" }}>
            Cancel
          </button>
          <button className="button" onClick={handleSave} disabled={saving} style={{ fontSize: 13, padding: "8px 18px", fontWeight: 600 }}>
            {saving ? "Saving..." : "Save Package"}
          </button>
        </div>
      </div>
    </div>
  );
}

import { useEffect, useState, useMemo } from "react";
import {
  healthMetricStandardList,
  healthMetricStandardCreate,
  healthMetricStandardUpdate,
  type HealthMetricStandardDto,
  type UpdateHealthMetricStandardInput,
} from "../api/tauri";
import RecordedMetricsCard from "./RecordedMetricsCard";

const METRIC_NAMES = [
  { value: "bmi", label: "BMI" },
  { value: "body_fat_percent", label: "Body Fat %" },
  { value: "heart_rate", label: "Heart Rate" },
  { value: "muscle_mass", label: "Muscle Mass" },
  { value: "lean_body_mass", label: "Lean Body Mass" },
  { value: "bone_mass", label: "Bone Mass" },
  { value: "skeletal_muscle_mass", label: "Skeletal Muscle Mass" },
  { value: "visceral_fat", label: "Visceral Fat" },
  { value: "subcutaneous_fat_percent", label: "Subcutaneous Fat %" },
  { value: "protein_percent", label: "Protein %" },
];

const GENDER_OPTIONS = [
  { value: "", label: "All Genders" },
  { value: "M", label: "Male" },
  { value: "F", label: "Female" },
];

export default function HealthMetricsSettingsSection() {
  const [standards, setStandards] = useState<HealthMetricStandardDto[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [showAddForm, setShowAddForm] = useState(false);
  const [editingId, setEditingId] = useState<number | null>(null);
  const [saving, setSaving] = useState(false);
  const [selectedMetricFilter, setSelectedMetricFilter] = useState<string>("all");

  // Form state for adding
  const [newMetricName, setNewMetricName] = useState("bmi");
  const [newAgeMin, setNewAgeMin] = useState<string>("");
  const [newAgeMax, setNewAgeMax] = useState<string>("");
  const [newGender, setNewGender] = useState<string>("");
  const [newLowMax, setNewLowMax] = useState<string>("");
  const [newStandardMin, setNewStandardMin] = useState<string>("");
  const [newStandardMax, setNewStandardMax] = useState<string>("");
  const [newHighMin, setNewHighMin] = useState<string>("");
  const [newExcellentMin, setNewExcellentMin] = useState<string>("");

  // Form state for editing
  const [_editMetricName, setEditMetricName] = useState("");
  const [editAgeMin, setEditAgeMin] = useState<string>("");
  const [editAgeMax, setEditAgeMax] = useState<string>("");
  const [editGender, setEditGender] = useState<string>("");
  const [editLowMax, setEditLowMax] = useState<string>("");
  const [editStandardMin, setEditStandardMin] = useState<string>("");
  const [editStandardMax, setEditStandardMax] = useState<string>("");
  const [editHighMin, setEditHighMin] = useState<string>("");
  const [editExcellentMin, setEditExcellentMin] = useState<string>("");

  const loadStandards = async () => {
    setLoading(true);
    setError(null);
    try {
      const list = await healthMetricStandardList();
      setStandards(list);
    } catch (e: any) {
      setError(e?.message || "Failed to load standards");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadStandards();
  }, []);

  const groupedStandards = useMemo(() => {
    const grouped: Record<string, HealthMetricStandardDto[]> = {};
    for (const standard of standards) {
      if (selectedMetricFilter !== "all" && standard.metric_name !== selectedMetricFilter) {
        continue;
      }
      if (!grouped[standard.metric_name]) {
        grouped[standard.metric_name] = [];
      }
      grouped[standard.metric_name].push(standard);
    }
    return grouped;
  }, [standards, selectedMetricFilter]);

  const handleAdd = async () => {
    if (!newMetricName) {
      setError("Metric name is required");
      return;
    }
    setSaving(true);
    setError(null);
    try {
      const input: UpdateHealthMetricStandardInput = {
        age_min: newAgeMin ? parseInt(newAgeMin) : null,
        age_max: newAgeMax ? parseInt(newAgeMax) : null,
        gender: newGender || null,
        low_max: newLowMax ? parseFloat(newLowMax) : null,
        standard_min: newStandardMin ? parseFloat(newStandardMin) : null,
        standard_max: newStandardMax ? parseFloat(newStandardMax) : null,
        high_min: newHighMin ? parseFloat(newHighMin) : null,
        excellent_min: newExcellentMin ? parseFloat(newExcellentMin) : null,
      };
      await healthMetricStandardCreate(newMetricName, input);
      resetAddForm();
      setShowAddForm(false);
      await loadStandards();
    } catch (e: any) {
      setError(e?.message || "Failed to create standard");
    } finally {
      setSaving(false);
    }
  };

  const handleEdit = (standard: HealthMetricStandardDto) => {
    setEditingId(standard.id);
    setEditMetricName(standard.metric_name);
    setEditAgeMin(standard.age_min?.toString() || "");
    setEditAgeMax(standard.age_max?.toString() || "");
    setEditGender(standard.gender || "");
    setEditLowMax(standard.low_max?.toString() || "");
    setEditStandardMin(standard.standard_min?.toString() || "");
    setEditStandardMax(standard.standard_max?.toString() || "");
    setEditHighMin(standard.high_min?.toString() || "");
    setEditExcellentMin(standard.excellent_min?.toString() || "");
    setShowAddForm(false);
  };

  const handleUpdate = async () => {
    if (!editingId) return;
    setSaving(true);
    setError(null);
    try {
      const input: UpdateHealthMetricStandardInput = {
        age_min: editAgeMin ? parseInt(editAgeMin) : null,
        age_max: editAgeMax ? parseInt(editAgeMax) : null,
        gender: editGender || null,
        low_max: editLowMax ? parseFloat(editLowMax) : null,
        standard_min: editStandardMin ? parseFloat(editStandardMin) : null,
        standard_max: editStandardMax ? parseFloat(editStandardMax) : null,
        high_min: editHighMin ? parseFloat(editHighMin) : null,
        excellent_min: editExcellentMin ? parseFloat(editExcellentMin) : null,
      };
      await healthMetricStandardUpdate(editingId, input);
      setEditingId(null);
      resetEditForm();
      await loadStandards();
    } catch (e: any) {
      setError(e?.message || "Failed to update standard");
    } finally {
      setSaving(false);
    }
  };

  const resetAddForm = () => {
    setNewMetricName(selectedMetricFilter !== "all" ? selectedMetricFilter : "bmi");
    setNewAgeMin("");
    setNewAgeMax("");
    setNewGender("");
    setNewLowMax("");
    setNewStandardMin("");
    setNewStandardMax("");
    setNewHighMin("");
    setNewExcellentMin("");
  };

  const resetEditForm = () => {
    setEditMetricName("");
    setEditAgeMin("");
    setEditAgeMax("");
    setEditGender("");
    setEditLowMax("");
    setEditStandardMin("");
    setEditStandardMax("");
    setEditHighMin("");
    setEditExcellentMin("");
  };

  const formatRange = (standard: HealthMetricStandardDto) => {
    const parts: string[] = [];
    if (standard.age_min || standard.age_max) {
      const ageRange = standard.age_min && standard.age_max
        ? `${standard.age_min}-${standard.age_max} yrs`
        : standard.age_min
        ? `${standard.age_min}+ yrs`
        : `0-${standard.age_max} yrs`;
      parts.push(`Age: ${ageRange}`);
    }
    if (standard.gender) {
      parts.push(`Gender: ${standard.gender === "M" ? "Male" : "Female"}`);
    }
    return parts.length > 0 ? parts.join(" • ") : "All Ages & Genders (Default)";
  };

  const renderThresholdInputs = (
    lowMax: string,
    setLowMax: (v: string) => void,
    standardMin: string,
    setStandardMin: (v: string) => void,
    standardMax: string,
    setStandardMax: (v: string) => void,
    highMin: string,
    setHighMin: (v: string) => void,
    excellentMin: string,
    setExcellentMin: (v: string) => void
  ) => (
    <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(130px, 1fr))", gap: 10 }}>
      <div style={{ background: "rgba(239, 68, 68, 0.1)", padding: 10, borderRadius: 6, border: "1px solid rgba(239, 68, 68, 0.3)" }}>
        <label className="label" style={{ color: "var(--c-fca5a5)", margin: "0 0 4px", fontWeight: 600 }}>Low (Max ≤)</label>
        <input
          className="input"
          type="number"
          step="any"
          value={lowMax}
          onChange={(e) => setLowMax(e.target.value)}
          placeholder="≤ value"
          style={{ fontSize: 13, padding: "6px 10px" }}
        />
      </div>
      <div style={{ background: "rgba(34, 197, 94, 0.1)", padding: 10, borderRadius: 6, border: "1px solid rgba(34, 197, 94, 0.3)" }}>
        <label className="label" style={{ color: "var(--c-86efac)", margin: "0 0 4px", fontWeight: 600 }}>Standard Min (≥)</label>
        <input
          className="input"
          type="number"
          step="any"
          value={standardMin}
          onChange={(e) => setStandardMin(e.target.value)}
          placeholder="≥ min"
          style={{ fontSize: 13, padding: "6px 10px" }}
        />
      </div>
      <div style={{ background: "rgba(34, 197, 94, 0.1)", padding: 10, borderRadius: 6, border: "1px solid rgba(34, 197, 94, 0.3)" }}>
        <label className="label" style={{ color: "var(--c-86efac)", margin: "0 0 4px", fontWeight: 600 }}>Standard Max (≤)</label>
        <input
          className="input"
          type="number"
          step="any"
          value={standardMax}
          onChange={(e) => setStandardMax(e.target.value)}
          placeholder="≤ max"
          style={{ fontSize: 13, padding: "6px 10px" }}
        />
      </div>
      <div style={{ background: "rgba(245, 158, 11, 0.1)", padding: 10, borderRadius: 6, border: "1px solid rgba(245, 158, 11, 0.3)" }}>
        <label className="label" style={{ color: "var(--c-fde047)", margin: "0 0 4px", fontWeight: 600 }}>High (Min ≥)</label>
        <input
          className="input"
          type="number"
          step="any"
          value={highMin}
          onChange={(e) => setHighMin(e.target.value)}
          placeholder="≥ value"
          style={{ fontSize: 13, padding: "6px 10px" }}
        />
      </div>
      <div style={{ background: "rgba(var(--rgb-ov), 0.08)", padding: 10, borderRadius: 6, border: "1px solid rgba(var(--rgb-ov), 0.2)" }}>
        <label className="label" style={{ color: "var(--c-ffffff)", margin: "0 0 4px", fontWeight: 600 }}>Excellent (Min ≥)</label>
        <input
          className="input"
          type="number"
          step="any"
          value={excellentMin}
          onChange={(e) => setExcellentMin(e.target.value)}
          placeholder="≥ value"
          style={{ fontSize: 13, padding: "6px 10px" }}
        />
      </div>
    </div>
  );

  return (
    <>
    <RecordedMetricsCard />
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
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          marginBottom: 18,
          flexWrap: "wrap",
          gap: 12,
          width: "100%",
        }}
      >
        <div style={{ minWidth: 0, flex: 1 }}>
          <h4 style={{ margin: 0, fontSize: 16, fontWeight: 600, color: "var(--c-ffffff)" }}>Health Metric Standards</h4>
          <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)", lineHeight: 1.4 }}>
            Configure standard evaluation ranges (Low, Normal, High, Excellent) by demographic criteria.
          </p>
        </div>
        {!showAddForm && editingId === null && (
          <button
            className="button"
            style={{
              padding: "7px 16px",
              fontSize: 13,
              flexShrink: 0,
            }}
            onClick={() => {
              resetAddForm();
              setShowAddForm(true);
            }}
            disabled={saving || loading}
          >
            + Add Standard
          </button>
        )}
      </div>

      {/* Filter Tabs by Metric */}
      <div
        style={{
          display: "flex",
          gap: 8,
          overflowX: "auto",
          width: "100%",
          maxWidth: "100%",
          minWidth: 0,
          paddingBottom: 10,
          marginBottom: 18,
          borderBottom: "1px solid var(--c-27272e)",
          boxSizing: "border-box",
        }}
      >
        <button
          className="button ghost"
          onClick={() => setSelectedMetricFilter("all")}
          style={{
            padding: "6px 14px",
            fontSize: 13,
            borderRadius: 6,
            background: selectedMetricFilter === "all" ? "var(--c-ffffff)" : "rgba(var(--rgb-ov), 0.03)",
            borderColor: selectedMetricFilter === "all" ? "var(--c-ffffff)" : "var(--c-27272e)",
            color: selectedMetricFilter === "all" ? "var(--c-09090b)" : "var(--c-94a3b8)",
            fontWeight: selectedMetricFilter === "all" ? 600 : 500,
            whiteSpace: "nowrap",
          }}
        >
          All Metrics ({standards.length})
        </button>
        {METRIC_NAMES.map((m) => {
          const count = standards.filter((s) => s.metric_name === m.value).length;
          const isActive = selectedMetricFilter === m.value;
          return (
            <button
              key={m.value}
              className="button ghost"
              onClick={() => setSelectedMetricFilter(m.value)}
              style={{
                padding: "6px 14px",
                fontSize: 13,
                borderRadius: 6,
                background: isActive ? "var(--c-ffffff)" : "rgba(var(--rgb-ov), 0.03)",
                borderColor: isActive ? "var(--c-ffffff)" : "var(--c-27272e)",
                color: isActive ? "var(--c-09090b)" : "var(--c-94a3b8)",
                fontWeight: isActive ? 600 : 500,
                whiteSpace: "nowrap",
                display: "flex",
                alignItems: "center",
                gap: 8,
              }}
            >
              <span>{m.label}</span>
              {count > 0 && (
                <span
                  style={{
                    background: isActive ? "var(--c-09090b)" : "rgba(var(--rgb-ov), 0.12)",
                    color: isActive ? "var(--c-ffffff)" : "var(--c-e2e8f0)",
                    padding: "1px 7px",
                    borderRadius: 4,
                    fontSize: 11,
                    fontWeight: 700,
                  }}
                >
                  {count}
                </span>
              )}
            </button>
          );
        })}
      </div>

      {error && (
        <div
          style={{
            background: "rgba(239, 68, 68, 0.12)",
            border: "1px solid rgba(239, 68, 68, 0.4)",
            borderRadius: 8,
            padding: "10px 14px",
            color: "var(--c-fca5a5)",
            fontSize: 13,
            marginBottom: 16,
          }}
        >
          {error}
        </div>
      )}

      {/* Add New Standard Form */}
      {showAddForm && (
        <div
          style={{
            padding: 18,
            background: "var(--c-0c0c0e)",
            borderRadius: 8,
            border: "1px solid var(--c-3f3f4c)",
            marginBottom: 18,
            boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.4 * var(--shade-k)))",
          }}
        >
          <div style={{ fontWeight: 600, fontSize: 14, marginBottom: 14, color: "var(--c-ffffff)" }}>
            Add New Metric Threshold Standard
          </div>
          <div style={{ display: "grid", gap: 14 }}>
            <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(140px, 1fr))", gap: 12 }}>
              <div>
                <label className="label" style={{ margin: "0 0 6px", color: "var(--c-cbd5e1)" }}>Metric Name *</label>
                <select
                  className="input"
                  value={newMetricName}
                  onChange={(e) => setNewMetricName(e.target.value)}
                >
                  {METRIC_NAMES.map((m) => (
                    <option key={m.value} value={m.value}>
                      {m.label}
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <label className="label" style={{ margin: "0 0 6px", color: "var(--c-cbd5e1)" }}>Gender Target</label>
                <select
                  className="input"
                  value={newGender}
                  onChange={(e) => setNewGender(e.target.value)}
                >
                  {GENDER_OPTIONS.map((g) => (
                    <option key={g.value} value={g.value}>
                      {g.label}
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <label className="label" style={{ margin: "0 0 6px", color: "var(--c-cbd5e1)" }}>Min Age</label>
                <input
                  className="input"
                  type="number"
                  value={newAgeMin}
                  onChange={(e) => setNewAgeMin(e.target.value)}
                  placeholder="e.g. 18"
                />
              </div>
              <div>
                <label className="label" style={{ margin: "0 0 6px", color: "var(--c-cbd5e1)" }}>Max Age</label>
                <input
                  className="input"
                  type="number"
                  value={newAgeMax}
                  onChange={(e) => setNewAgeMax(e.target.value)}
                  placeholder="e.g. 39"
                />
              </div>
            </div>

            <div>
              <div style={{ fontSize: 13, fontWeight: 600, color: "var(--c-cbd5e1)", marginBottom: 8 }}>
                Target Values / Cutoffs:
              </div>
              {renderThresholdInputs(
                newLowMax,
                setNewLowMax,
                newStandardMin,
                setNewStandardMin,
                newStandardMax,
                setNewStandardMax,
                newHighMin,
                setNewHighMin,
                newExcellentMin,
                setNewExcellentMin
              )}
            </div>

            <div style={{ display: "flex", gap: 10, justifyContent: "flex-end", marginTop: 6 }}>
              <button
                className="button ghost"
                onClick={() => {
                  setShowAddForm(false);
                  resetAddForm();
                  setError(null);
                }}
                disabled={saving}
                style={{ fontSize: 13, padding: "8px 16px" }}
              >
                Cancel
              </button>
              <button
                className="button"
                onClick={handleAdd}
                disabled={saving || !newMetricName}
                style={{ fontSize: 13, padding: "8px 18px" }}
              >
                {saving ? "Saving..." : "Save Standard"}
              </button>
            </div>
          </div>
        </div>
      )}

      {loading ? (
        <div style={{ padding: 28, textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
          Loading standards...
        </div>
      ) : Object.keys(groupedStandards).length === 0 && !showAddForm ? (
        <div
          style={{
            padding: 36,
            textAlign: "center",
            color: "var(--c-94a3b8)",
            fontSize: 13,
            background: "var(--c-0c0c0e)",
            borderRadius: 8,
            border: "1px dashed var(--c-27272e)",
          }}
        >
          No standards found for the selected filter. Click <strong>&quot;+ Add Standard&quot;</strong> to create one.
        </div>
      ) : (
        <div style={{ display: "grid", gap: 16 }}>
          {Object.entries(groupedStandards).map(([metricName, metricStandards]) => {
            const metricLabel = METRIC_NAMES.find((m) => m.value === metricName)?.label || metricName;
            return (
              <div
                key={metricName}
                style={{
                  padding: 18,
                  background: "var(--c-0c0c0e)",
                  borderRadius: 8,
                  border: "1px solid var(--c-27272e)",
                }}
              >
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 14 }}>
                  <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                    <span style={{ fontWeight: 700, fontSize: 15, color: "var(--c-ffffff)" }}>{metricLabel}</span>
                    <span
                      style={{
                        background: "rgba(var(--rgb-ov), 0.08)",
                        color: "var(--c-ffffff)",
                        border: "1px solid rgba(var(--rgb-ov), 0.15)",
                        padding: "2px 8px",
                        borderRadius: 4,
                        fontSize: 11,
                        fontWeight: 700,
                      }}
                    >
                      {metricStandards.length} rule{metricStandards.length !== 1 ? "s" : ""}
                    </span>
                  </div>
                </div>

                <div style={{ display: "grid", gap: 10 }}>
                  {metricStandards.map((standard) =>
                    editingId === standard.id ? (
                      <div
                        key={standard.id}
                        style={{
                          padding: 18,
                          background: "var(--c-141417)",
                          borderRadius: 8,
                          border: "1px solid var(--c-ffffff)",
                          boxShadow: "0 4px 16px rgba(var(--rgb-ov), 0.1)",
                        }}
                      >
                        <div style={{ fontWeight: 600, fontSize: 14, marginBottom: 12, color: "var(--c-ffffff)" }}>Edit Rule</div>
                        <div style={{ display: "grid", gap: 14 }}>
                          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(120px, 1fr))", gap: 10 }}>
                            <div>
                              <label className="label" style={{ margin: "0 0 6px", color: "var(--c-cbd5e1)" }}>Min Age</label>
                              <input
                                className="input"
                                type="number"
                                value={editAgeMin}
                                onChange={(e) => setEditAgeMin(e.target.value)}
                                placeholder="Optional"
                              />
                            </div>
                            <div>
                              <label className="label" style={{ margin: "0 0 6px", color: "var(--c-cbd5e1)" }}>Max Age</label>
                              <input
                                className="input"
                                type="number"
                                value={editAgeMax}
                                onChange={(e) => setEditAgeMax(e.target.value)}
                                placeholder="Optional"
                              />
                            </div>
                            <div>
                              <label className="label" style={{ margin: "0 0 6px", color: "var(--c-cbd5e1)" }}>Gender Target</label>
                              <select
                                className="input"
                                value={editGender}
                                onChange={(e) => setEditGender(e.target.value)}
                              >
                                {GENDER_OPTIONS.map((g) => (
                                  <option key={g.value} value={g.value}>
                                    {g.label}
                                  </option>
                                ))}
                              </select>
                            </div>
                          </div>
                          {renderThresholdInputs(
                            editLowMax,
                            setEditLowMax,
                            editStandardMin,
                            setEditStandardMin,
                            editStandardMax,
                            setEditStandardMax,
                            editHighMin,
                            setEditHighMin,
                            editExcellentMin,
                            setEditExcellentMin
                          )}
                          <div style={{ display: "flex", gap: 10, justifyContent: "flex-end" }}>
                            <button
                              className="button ghost"
                              onClick={() => {
                                setEditingId(null);
                                resetEditForm();
                                setError(null);
                              }}
                              disabled={saving}
                              style={{ fontSize: 13, padding: "7px 14px" }}
                            >
                              Cancel
                            </button>
                            <button
                              className="button"
                              onClick={handleUpdate}
                              disabled={saving}
                              style={{ fontSize: 13, padding: "7px 16px" }}
                            >
                              {saving ? "Updating..." : "Update Rule"}
                            </button>
                          </div>
                        </div>
                      </div>
                    ) : (
                      <div
                        key={standard.id}
                        style={{
                          padding: "14px 16px",
                          background: "var(--c-141417)",
                          borderRadius: 8,
                          border: "1px solid var(--c-27272e)",
                          display: "flex",
                          justifyContent: "space-between",
                          alignItems: "center",
                          gap: 12,
                        }}
                      >
                        <div style={{ flex: 1, minWidth: 0 }}>
                          <div style={{ fontWeight: 600, fontSize: 14, color: "var(--c-ffffff)", marginBottom: 6 }}>
                            {formatRange(standard)}
                          </div>
                          <div
                            style={{
                              display: "flex",
                              gap: 10,
                              flexWrap: "wrap",
                              fontSize: 12,
                            }}
                          >
                            {standard.low_max !== null && (
                              <span style={{ background: "rgba(239, 68, 68, 0.15)", color: "var(--c-fca5a5)", padding: "3px 9px", borderRadius: 4, border: "1px solid rgba(239, 68, 68, 0.3)", fontWeight: 500 }}>
                                Low: ≤ {standard.low_max}
                              </span>
                            )}
                            {(standard.standard_min !== null || standard.standard_max !== null) && (
                              <span style={{ background: "rgba(34, 197, 94, 0.15)", color: "var(--c-86efac)", padding: "3px 9px", borderRadius: 4, border: "1px solid rgba(34, 197, 94, 0.3)", fontWeight: 500 }}>
                                Standard: {standard.standard_min ?? "—"} – {standard.standard_max ?? "—"}
                              </span>
                            )}
                            {standard.high_min !== null && (
                              <span style={{ background: "rgba(245, 158, 11, 0.15)", color: "var(--c-fde047)", padding: "3px 9px", borderRadius: 4, border: "1px solid rgba(245, 158, 11, 0.3)", fontWeight: 500 }}>
                                High: ≥ {standard.high_min}
                              </span>
                            )}
                            {standard.excellent_min !== null && (
                              <span style={{ background: "rgba(var(--rgb-ov), 0.1)", color: "var(--c-ffffff)", padding: "3px 9px", borderRadius: 4, border: "1px solid rgba(var(--rgb-ov), 0.25)", fontWeight: 500 }}>
                                Excellent: ≥ {standard.excellent_min}
                              </span>
                            )}
                          </div>
                        </div>
                        <div style={{ display: "flex", gap: 8, flexShrink: 0 }}>
                          <button
                            className="button ghost"
                            onClick={() => handleEdit(standard)}
                            disabled={saving || editingId !== null}
                            style={{ fontSize: 12, padding: "5px 12px" }}
                          >
                            Edit
                          </button>
                        </div>
                      </div>
                    )
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
    </>
  );
}

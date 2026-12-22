import { useState, useEffect } from "react";
import {
  getMemberFieldsConfig,
  saveMemberFieldsConfig,
  DEFAULT_HEARD_FROM_OPTIONS,
  getHeardFromOptions,
  saveHeardFromOptions,
  DEFAULT_OPTIONAL_FIELDS,
  OPTIONAL_FIELDS_DEFINITIONS,
  type OptionalMemberFieldsConfig,
  type OptionalFieldKey,
} from "../utils/memberFieldsConfig";

interface Props {
  onShowToast?: (msg: string) => void;
}

/** Adds and removes the sources offered for "How they heard about us". */
function HeardFromOptions({ onSaved }: { onSaved: () => void }) {
  const [options, setOptions] = useState<string[]>(getHeardFromOptions);
  const [text, setText] = useState("");
  const [error, setError] = useState<string | null>(null);
  const isDefault = options.join("\n") === DEFAULT_HEARD_FROM_OPTIONS.join("\n");

  const save = (next: string[], change: string) => {
    setOptions(next);
    saveHeardFromOptions(next, change);
    setError(null);
    onSaved();
  };

  const add = () => {
    const name = text.trim().replace(/\s+/g, " ");
    if (!name) return;
    if (options.some((o) => o.toLowerCase() === name.toLowerCase())) {
      setError(`"${name}" is already on the list.`);
      return;
    }
    // "Other" stays last, where people look for it.
    const at = options[options.length - 1] === "Other" ? options.length - 1 : options.length;
    save([...options.slice(0, at), name, ...options.slice(at)], `added ${name}`);
    setText("");
  };

  return (
    <div style={{ marginTop: 14, paddingTop: 14, borderTop: "1px solid var(--c-27272e)", display: "grid", gap: 10 }}>
      <div>
        <div style={{ fontSize: 13.5, fontWeight: 600, color: "var(--c-ffffff)" }}>Choices for "How They Heard About Us"</div>
        <div style={{ fontSize: 12, color: "var(--c-94a3b8)", marginTop: 3 }}>
          Removing a choice only stops it being offered. Members who already have it keep it, and Analytics still counts it.
        </div>
      </div>
      <div style={{ display: "flex", flexWrap: "wrap", gap: 8 }}>
        {options.map((o) => (
          <span
            key={o}
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: 6,
              maxWidth: "100%",
              padding: "4px 4px 4px 12px",
              borderRadius: 999,
              border: "1px solid var(--c-27272e)",
              background: "var(--c-141417)",
              color: "var(--c-cbd5e1)",
              fontSize: 13,
              overflowWrap: "anywhere",
            }}
          >
            {o}
            <button
              type="button"
              className="button ghost"
              aria-label={`Remove ${o}`}
              title={options.length === 1 ? "Keep at least one choice" : `Remove ${o}`}
              disabled={options.length === 1}
              onClick={() => save(options.filter((x) => x !== o), `removed ${o}`)}
              style={{ fontSize: 11, lineHeight: 1, padding: "5px 7px", borderRadius: 999 }}
            >
              ✕
            </button>
          </span>
        ))}
      </div>
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
        <input
          className="input"
          value={text}
          maxLength={40}
          aria-label="New choice"
          placeholder="Add a choice, e.g. YouTube"
          onChange={(e) => {
            setText(e.target.value);
            setError(null);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              add();
            }
          }}
          style={{ maxWidth: 260, fontSize: 13 }}
        />
        <button type="button" className="button" disabled={!text.trim()} onClick={add} style={{ fontSize: 12.5, padding: "7px 14px" }}>
          Add
        </button>
        {!isDefault && (
          <button
            type="button"
            className="button ghost"
            onClick={() => save([...DEFAULT_HEARD_FROM_OPTIONS], "back to the original list")}
            style={{ fontSize: 12, padding: "6px 12px" }}
          >
            Restore original list
          </button>
        )}
        {error && <span role="alert" style={{ fontSize: 12, color: "var(--c-f87171)" }}>{error}</span>}
      </div>
    </div>
  );
}

export default function MemberFieldsSettingsSection({ onShowToast }: Props) {
  const [config, setConfig] = useState<OptionalMemberFieldsConfig>(getMemberFieldsConfig());
  const [savedBadge, setSavedBadge] = useState(false);

  useEffect(() => {
    setConfig(getMemberFieldsConfig());
  }, []);

  const updateField = (key: OptionalFieldKey, value: boolean) => {
    const updated = { ...config, [key]: value };
    setConfig(updated);
    saveMemberFieldsConfig(updated);
    showFeedback();
  };

  const selectAll = () => {
    const allEnabled: OptionalMemberFieldsConfig = {
      dateOfBirth: true,
      gender: true,
      bloodType: true,
      age: true,
      height: true,
      telegramUsername: true,
      objective: true,
      remark: true,
      fingerprint: true,
      healthMetrics: true,
      trainer: true,
      registrationFee: true,
      heardFrom: true,
    };
    setConfig(allEnabled);
    saveMemberFieldsConfig(allEnabled);
    showFeedback("All optional fields enabled");
  };

  const resetToEssential = () => {
    setConfig({ ...DEFAULT_OPTIONAL_FIELDS });
    saveMemberFieldsConfig({ ...DEFAULT_OPTIONAL_FIELDS });
    showFeedback("Reset to essential fields only");
  };

  const showFeedback = (msg?: string) => {
    setSavedBadge(true);
    setTimeout(() => setSavedBadge(false), 2000);
    if (msg && onShowToast) {
      onShowToast(msg);
    }
  };

  const categories = [
    "Demographics & Profile",
    "Biometrics & Health",
    "Add-Ons & Messaging",
  ] as const;

  return (
    <div
      style={{
        background: "var(--c-141417)",
        borderRadius: 10,
        padding: "22px 24px",
        border: "1px solid var(--c-27272e)",
        boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
        width: "100%",
        boxSizing: "border-box",
      }}
    >
      {/* Header */}
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "flex-start",
          gap: 16,
          flexWrap: "wrap",
          marginBottom: 18,
        }}
      >
        <div style={{ flex: 1, minWidth: 260 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <h4 style={{ margin: 0, fontSize: 16, fontWeight: 600, color: "var(--c-ffffff)" }}>
              Member Form Fields Customization
            </h4>
            {savedBadge && (
              <span style={{ fontSize: 12, color: "var(--c-4ade80)", fontWeight: 600 }}>
                Saved
              </span>
            )}
          </div>
          <p style={{ margin: "6px 0 0", fontSize: 13, color: "var(--c-94a3b8)", lineHeight: 1.45 }}>
            Choose which optional fields appear in the Add and Edit Member modals. Necessary fields (Full Name, Phone, Service Package, and Activation) are always included.
          </p>
        </div>

        {/* Quick action buttons */}
        <div style={{ display: "flex", gap: 8, flexShrink: 0 }}>
          <button
            type="button"
            className="button ghost"
            onClick={resetToEssential}
            style={{ fontSize: 12, padding: "6px 12px" }}
          >
            Essential Only
          </button>
          <button
            type="button"
            className="button ghost"
            onClick={selectAll}
            style={{ fontSize: 12, padding: "6px 12px" }}
          >
            Select All
          </button>
        </div>
      </div>

      {/* Grouped Fields List */}
      <div style={{ display: "grid", gap: 16 }}>
        {categories.map((category) => {
          const items = OPTIONAL_FIELDS_DEFINITIONS.filter((d) => d.category === category);
          if (items.length === 0) return null;

          return (
            <div
              key={category}
              style={{
                background: "var(--c-0c0c0e)",
                borderRadius: 8,
                border: "1px solid var(--c-27272e)",
                padding: "14px 16px",
              }}
            >
              <div
                style={{
                  fontSize: 12,
                  fontWeight: 700,
                  textTransform: "uppercase",
                  letterSpacing: "0.06em",
                  color: "var(--c-64748b)",
                  marginBottom: 12,
                }}
              >
                {category}
              </div>

              <div
                style={{
                  display: "grid",
                  gridTemplateColumns: "repeat(auto-fill, minmax(220px, 1fr))",
                  gap: 10,
                }}
              >
                {items.map((item) => {
                  const isChecked = Boolean(config[item.key]);
                  return (
                    <label
                      key={item.key}
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: 10,
                        padding: "9px 12px",
                        background: isChecked ? "rgba(var(--rgb-ov), 0.10)" : "var(--c-141417)",
                        border: `1px solid ${isChecked ? "var(--c-ffffff)" : "var(--c-222228)"}`,
                        boxShadow: isChecked ? "0 0 12px rgba(var(--rgb-ov), 0.08)" : "none",
                        borderRadius: 6,
                        cursor: "pointer",
                        userSelect: "none",
                        transition: "all 0.15s ease",
                      }}
                    >
                      <input
                        type="checkbox"
                        checked={isChecked}
                        onChange={(e) => updateField(item.key, e.target.checked)}
                        style={{
                          accentColor: "var(--c-ffffff)",
                          cursor: "pointer",
                          width: 15,
                          height: 15,
                        }}
                      />
                      <span
                        style={{
                          fontSize: 13.5,
                          fontWeight: isChecked ? 600 : 500,
                          color: isChecked ? "var(--c-ffffff)" : "var(--c-cbd5e1)",
                        }}
                      >
                        {item.label}
                      </span>
                    </label>
                  );
                })}
              </div>
              {config.heardFrom && items.some((d) => d.key === "heardFrom") && <HeardFromOptions onSaved={() => showFeedback()} />}
            </div>
          );
        })}
      </div>
    </div>
  );
}

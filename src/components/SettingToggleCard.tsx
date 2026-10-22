import { useEffect, useState } from "react";
import { settingsGet, type SystemSettingsDto } from "../api/tauri";

/** An On/Off setting stored with the system settings. Shown to managers only. */
export default function SettingToggleCard({
  title,
  description,
  read,
  load,
  save,
  onShowToast,
}: {
  title: string;
  description: React.ReactNode;
  /** Picks the setting out of the system settings. */
  read?: (s: SystemSettingsDto) => boolean;
  /** For a setting that is not part of the system settings DTO. */
  load?: () => Promise<boolean>;
  /** Returns the saved settings, or nothing when the setting was saved on its own. */
  save: (on: boolean) => Promise<SystemSettingsDto | void>;
  onShowToast: (msg: string) => void;
}) {
  const [enabled, setEnabled] = useState<boolean | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    (load ? load() : settingsGet().then((s) => Boolean(read?.(s))))
      .then(setEnabled)
      .catch(() => setEnabled(false));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function toggle(next: boolean) {
    setSaving(true);
    setError(null);
    try {
      const saved = await save(next);
      setEnabled(saved && read ? read(saved) : next);
      onShowToast(`${title} turned ${next ? "on" : "off"}`);
    } catch (e: any) {
      setError(e?.message || "Could not save");
    } finally {
      setSaving(false);
    }
  }

  return (
    <div
      style={{
        background: "var(--c-141417)",
        borderRadius: 10,
        padding: "20px 24px",
        border: "1px solid var(--c-27272e)",
        boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
      }}
    >
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", gap: 16 }}>
        <div>
          <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>{title}</h4>
          <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)", lineHeight: 1.4, maxWidth: 560 }}>
            {description}
          </p>
        </div>
        <label
          style={{
            display: "flex",
            alignItems: "center",
            gap: 8,
            fontSize: 13,
            color: "var(--c-e2e8f0)",
            cursor: saving ? "default" : "pointer",
            whiteSpace: "nowrap",
          }}
        >
          <input
            type="checkbox"
            checked={Boolean(enabled)}
            disabled={enabled === null || saving}
            onChange={(e) => toggle(e.target.checked)}
          />
          {enabled ? "On" : "Off"}
        </label>
      </div>
      {error && <div style={{ color: "var(--c-f87171)", fontSize: 12.5, marginTop: 8 }}>{error}</div>}
    </div>
  );
}

import { useEffect, useState } from "react";
import { dayPassSettingsGet, dayPassSettingsSet } from "../api/tauri";
import { useAuth } from "../AuthContext";

const CARD: React.CSSProperties = {
  background: "var(--c-141417)",
  border: "1px solid var(--c-27272e)",
  borderRadius: 10,
  padding: "16px 18px",
  display: "grid",
  gap: 12,
};
const HINT: React.CSSProperties = { fontSize: 12, color: "var(--c-94a3b8)", lineHeight: 1.5 };

/**
 * How a day pass (a drop-in in the Daily pass category) opens the door on the DS-F881
 * terminals: for how many hours after it is bought, and how many digits a walk-in's
 * PIN has. Members use their own face, fingerprint or card instead of a PIN.
 */
export default function DayPassSettingsCard({ onShowToast }: { onShowToast: (msg: string) => void }) {
  const { can } = useAuth();
  const editable = can("devices.configure");
  const [hours, setHours] = useState("8");
  const [pinLength, setPinLength] = useState(6);
  const [saved, setSaved] = useState<{ hours: number; pin_length: number } | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    dayPassSettingsGet()
      .then((s) => {
        setSaved(s);
        setHours(String(s.hours));
        setPinLength(s.pin_length);
      })
      .catch((e) => setError((e as { message?: string })?.message || "Could not load day pass settings"));
  }, []);

  const h = Number(hours);
  const valid = Number.isInteger(h) && h >= 1 && h <= 24;
  const changed = saved != null && (h !== saved.hours || pinLength !== saved.pin_length);

  async function save() {
    if (!valid) return setError("Choose between 1 and 24 hours");
    setSaving(true);
    setError(null);
    try {
      const s = await dayPassSettingsSet(h, pinLength);
      setSaved(s);
      onShowToast("Day pass settings saved");
    } catch (e) {
      setError((e as { message?: string })?.message || "Could not save");
    } finally {
      setSaving(false);
    }
  }

  return (
    <div style={CARD}>
      <div>
        <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>Day passes</h4>
        <div style={{ ...HINT, marginTop: 4 }}>
          A drop-in in the Daily pass category opens the door. A walk-in gets a PIN of their own; a member uses their own
          face, fingerprint or card. The terminals stop it at the end time by themselves, and it is removed from them
          afterwards.
        </div>
      </div>

      <div style={{ display: "flex", gap: 16, flexWrap: "wrap", alignItems: "flex-end" }}>
        <div>
          <label className="label">Opens the door for</label>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <input
              className="input"
              type="number"
              min={1}
              max={24}
              value={hours}
              disabled={!editable}
              onChange={(e) => setHours(e.target.value)}
              style={{ width: 80 }}
            />
            <span style={HINT}>hours after it is bought</span>
          </div>
        </div>
        <div>
          <label className="label">Walk-in PIN</label>
          <select
            className="select"
            value={pinLength}
            disabled={!editable}
            onChange={(e) => setPinLength(Number(e.target.value))}
            style={{ width: 150 }}
          >
            <option value={6}>6 digits (safer)</option>
            <option value={4}>4 digits</option>
          </select>
        </div>
        {editable && (
          <button
            className="button"
            onClick={save}
            disabled={saving || !changed || !valid}
            style={{ padding: "8px 16px", fontSize: 13 }}
          >
            {saving ? "Saving..." : "Save"}
          </button>
        )}
      </div>

      {pinLength === 4 && (
        <div style={{ ...HINT, color: "var(--c-fbbf24)" }}>
          A 4-digit PIN is about 100 times easier to guess. Use it only if the terminal locks its keypad after wrong
          tries, or the door is watched.
        </div>
      )}
      {error && <div style={{ fontSize: 12, color: "var(--c-fca5a5)" }}>{error}</div>}
      {!editable && <div style={HINT}>Ask an admin to change these.</div>}
    </div>
  );
}

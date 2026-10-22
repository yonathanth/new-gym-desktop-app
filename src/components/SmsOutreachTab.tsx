import { useCallback, useEffect, useMemo, useState } from "react";
import {
  smsOutreachCandidates,
  smsOutreachConfigGet,
  smsOutreachConfigUpdate,
  smsOutreachSend,
  type OutreachCandidate,
  type OutreachConfig,
  type OutreachKind,
} from "../api/tauri";

const DEFAULT_ABSENCE =
  "Hi {name}, we haven't seen you at the gym for {days} days. We miss you! Come back and keep your progress going.";
const DEFAULT_INACTIVE =
  "Hi {name}, we miss you at the gym! It's been {days} days since your membership ended. Come back and renew, we'd love to see you again.";

/** Inactive-member audiences: at least this many days since the membership ended. */
const AUDIENCES: { label: string; minDays: number | null }[] = [
  { label: "Inactive 1+ month", minDays: 30 },
  { label: "Inactive 3+ months", minDays: 90 },
  { label: "All inactive", minDays: null },
];

const card: React.CSSProperties = {
  background: "var(--c-141417)",
  borderRadius: 10,
  padding: "20px 24px",
  border: "1px solid var(--c-27272e)",
  boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
  width: "100%",
  boxSizing: "border-box",
};
const label: React.CSSProperties = { fontSize: 12, fontWeight: 600, color: "var(--c-94a3b8)", marginBottom: 6, display: "block" };
const hint: React.CSSProperties = { fontSize: 12, color: "var(--c-94a3b8)", margin: "6px 0 0" };
const inputStyle: React.CSSProperties = { background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", fontSize: 13 };

function pill(active: boolean): React.CSSProperties {
  return {
    background: active ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
    border: active ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid var(--c-27272e)",
    color: active ? "var(--c-ffffff)" : "var(--c-94a3b8)",
    borderRadius: 6,
    padding: "6px 12px",
    fontSize: 13,
    fontWeight: active ? 600 : 500,
    cursor: "pointer",
  };
}

function parseDays(text: string): number[] {
  return [...new Set(text.split(/[\s,]+/).map((s) => parseInt(s, 10)).filter((n) => Number.isFinite(n) && n > 0))].sort(
    (a, b) => a - b
  );
}

function preview(template: string, fallback: string, c: OutreachCandidate | undefined): string {
  const t = template.trim() || fallback;
  const sample = c ?? { fullName: "Abebe", days: 8, serviceName: "Monthly" };
  return t
    .replace(/\{name\}/g, sample.fullName.trim())
    .replace(/\{days\}/g, String(sample.days))
    .replace(/\{service\}/g, sample.serviceName ?? "your membership")
    .replace(/\{gym\}/g, "the gym");
}

function errorText(e: unknown, fallback: string): string {
  const err = e as { message?: string; data?: unknown };
  return err?.message ?? (typeof err?.data === "string" ? err.data : null) ?? (String(e) || fallback);
}

/** SMS to members who stopped coming (absent) or whose membership lapsed (inactive). */
export default function SmsOutreachTab({ onSent }: { onSent?: () => void }) {
  const [kind, setKind] = useState<OutreachKind>("absent");
  const [config, setConfig] = useState<OutreachConfig | null>(null);
  const [daysText, setDaysText] = useState("3, 5, 7");
  const [customMin, setCustomMin] = useState("3");
  const [customMax, setCustomMax] = useState("90");
  const [audience, setAudience] = useState<"preset" | "custom">("preset");
  const [saving, setSaving] = useState(false);
  const [list, setList] = useState<OutreachCandidate[]>([]);
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [search, setSearch] = useState("");
  const [loading, setLoading] = useState(false);
  const [sending, setSending] = useState(false);
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);

  useEffect(() => {
    smsOutreachConfigGet()
      .then((c) => {
        setConfig(c);
        if (c.absenceDays.length) setDaysText(c.absenceDays.join(", "));
        const preset = c.inactiveMaxDays == null && AUDIENCES.some((a) => a.minDays === c.inactiveMinDays);
        setAudience(preset ? "preset" : "custom");
        if (!preset) {
          setCustomMin(c.inactiveMinDays != null ? String(c.inactiveMinDays) : "0");
          setCustomMax(c.inactiveMaxDays != null ? String(c.inactiveMaxDays) : "");
        }
      })
      .catch((e) => setMessage({ ok: false, text: errorText(e, "Failed to load settings") }));
  }, []);

  const days = useMemo(() => parseDays(daysText), [daysText]);
  const minDays = useMemo(() => {
    if (!config) return null;
    if (audience === "custom") {
      const n = parseInt(customMin, 10);
      return Number.isFinite(n) && n >= 0 ? n : 0;
    }
    return config.inactiveMinDays;
  }, [audience, customMin, config]);
  /** Blank "to" means no upper limit. */
  const maxDays = useMemo(() => {
    if (audience !== "custom") return null;
    const n = parseInt(customMax, 10);
    return Number.isFinite(n) && n >= 0 ? n : null;
  }, [audience, customMax]);
  const rangeError = maxDays != null && minDays != null && maxDays < minDays;

  const loadList = useCallback(async () => {
    if (!config) return;
    setLoading(true);
    try {
      const rows =
        kind === "absent"
          ? await smsOutreachCandidates("absent", { days })
          : await smsOutreachCandidates("inactive", { minDays, maxDays });
      setList(rows);
      setSelected(new Set(rows.map((r) => r.id)));
    } catch (e) {
      setMessage({ ok: false, text: errorText(e, "Failed to load members") });
    } finally {
      setLoading(false);
    }
  }, [config, kind, days, minDays, maxDays]);

  useEffect(() => {
    if (rangeError) return;
    const id = setTimeout(loadList, 300);
    return () => clearTimeout(id);
  }, [loadList, rangeError]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return q ? list.filter((c) => c.fullName.toLowerCase().includes(q) || c.phoneNumber.includes(q)) : list;
  }, [list, search]);

  if (!config) {
    return <div style={{ ...card, color: "var(--c-94a3b8)", fontSize: 14 }}>{message?.text ?? "Loading…"}</div>;
  }

  const update = (patch: Partial<OutreachConfig>) => setConfig({ ...config, ...patch });

  const save = async () => {
    setSaving(true);
    setMessage(null);
    try {
      if (rangeError) throw new Error("The range ends before it starts");
      const next = { ...config, absenceDays: days, inactiveMinDays: minDays, inactiveMaxDays: maxDays };
      await smsOutreachConfigUpdate({
        absenceEnabled: next.absenceEnabled,
        absenceDays: next.absenceDays,
        absenceTemplate: next.absenceTemplate,
        inactiveEnabled: next.inactiveEnabled,
        inactiveFrequency: next.inactiveFrequency,
        inactiveMinDays: next.inactiveMinDays,
        inactiveMaxDays: next.inactiveMaxDays,
        inactiveTemplate: next.inactiveTemplate,
      });
      setConfig(next);
      setMessage({ ok: true, text: "Saved." });
    } catch (e) {
      setMessage({ ok: false, text: errorText(e, "Failed to save") });
    } finally {
      setSaving(false);
    }
  };

  const send = async () => {
    const ids = list.filter((c) => selected.has(c.id)).map((c) => c.id);
    if (ids.length === 0) return;
    if (!window.confirm(`Send an SMS to ${ids.length} member(s) now?`)) return;
    setSending(true);
    setMessage(null);
    try {
      const template = kind === "absent" ? config.absenceTemplate : config.inactiveTemplate;
      const r = await smsOutreachSend(kind, ids, kind === "absent" ? { days, template } : { minDays, maxDays, template });
      setMessage({ ok: r.failed === 0, text: `Sent ${r.success}, failed ${r.failed}.` });
      onSent?.();
    } catch (e) {
      setMessage({ ok: false, text: errorText(e, "Sending failed") });
    } finally {
      setSending(false);
    }
  };

  const template = kind === "absent" ? config.absenceTemplate ?? "" : config.inactiveTemplate ?? "";
  const fallback = kind === "absent" ? DEFAULT_ABSENCE : DEFAULT_INACTIVE;
  const lastRun = kind === "absent" ? config.absenceLastRun : config.inactiveLastRun;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16, width: "100%" }}>
      <div style={{ display: "flex", gap: 6 }}>
        <button style={pill(kind === "absent")} onClick={() => setKind("absent")}>
          Absent members
        </button>
        <button style={pill(kind === "inactive")} onClick={() => setKind("inactive")}>
          Inactive members
        </button>
      </div>

      {/* Settings */}
      <div style={card}>
        <h4 style={{ margin: 0, fontSize: 16, fontWeight: 600, color: "var(--c-ffffff)" }}>
          {kind === "absent" ? "Members who stopped coming" : "Members whose membership ended"}
        </h4>
        <p style={{ margin: "4px 0 18px", fontSize: 13, color: "var(--c-94a3b8)" }}>
          {kind === "absent"
            ? "Active members are texted when it has been exactly one of these numbers of days since their last visit."
            : "Members whose membership has lapsed are texted on a regular schedule."}
        </p>

        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(260px, 1fr))", gap: 18 }}>
          {kind === "absent" ? (
            <div>
              <span style={label}>Days absent</span>
              <input className="input" value={daysText} onChange={(e) => setDaysText(e.target.value)} style={inputStyle} placeholder="3, 5, 7" />
              <p style={hint}>Separate with commas. Each member gets one message per number.</p>
            </div>
          ) : (
            <>
              <div>
                <span style={label}>Who</span>
                <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
                  {AUDIENCES.map((a) => (
                    <button
                      key={a.label}
                      style={pill(audience === "preset" && config.inactiveMinDays === a.minDays)}
                      onClick={() => {
                        setAudience("preset");
                        update({ inactiveMinDays: a.minDays, inactiveMaxDays: null });
                      }}
                    >
                      {a.label}
                    </button>
                  ))}
                  <button style={pill(audience === "custom")} onClick={() => setAudience("custom")}>
                    Custom
                  </button>
                </div>
                {audience === "custom" && (
                  <>
                    <div style={{ display: "flex", alignItems: "center", gap: 8, marginTop: 8, flexWrap: "wrap" }}>
                      <span style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>Inactive from</span>
                      <input
                        className="input"
                        type="number"
                        min={0}
                        value={customMin}
                        onChange={(e) => setCustomMin(e.target.value)}
                        style={{ ...inputStyle, width: 80 }}
                      />
                      <span style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>to</span>
                      <input
                        className="input"
                        type="number"
                        min={0}
                        value={customMax}
                        placeholder="any"
                        onChange={(e) => setCustomMax(e.target.value)}
                        style={{ ...inputStyle, width: 80 }}
                      />
                      <span style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>days</span>
                    </div>
                    <p style={{ ...hint, color: rangeError ? "var(--c-fca5a5)" : hint.color }}>
                      {rangeError ? "The second number must not be smaller than the first." : "Leave \"to\" empty for no upper limit."}
                    </p>
                  </>
                )}
              </div>
              <div>
                <span style={label}>How often</span>
                <div style={{ display: "flex", gap: 6 }}>
                  {(["weekly", "monthly"] as const).map((f) => (
                    <button key={f} style={pill(config.inactiveFrequency === f)} onClick={() => update({ inactiveFrequency: f })}>
                      {f === "weekly" ? "Once a week" : "Once a month"}
                    </button>
                  ))}
                </div>
              </div>
            </>
          )}

          <div>
            <span style={label}>Automatic sending</span>
            <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 13, color: "var(--c-ffffff)", cursor: "pointer" }}>
              <input
                type="checkbox"
                checked={kind === "absent" ? config.absenceEnabled : config.inactiveEnabled}
                onChange={(e) => update(kind === "absent" ? { absenceEnabled: e.target.checked } : { inactiveEnabled: e.target.checked })}
                style={{ accentColor: "var(--c-ffffff)" }}
              />
              {kind === "absent" ? "Send every day from 9:00" : `Send ${config.inactiveFrequency === "weekly" ? "weekly" : "monthly"} from 9:00`}
            </label>
            <p style={hint}>
              Runs while the app is open, also if it is opened later in the day.
              {lastRun ? ` Last automatic run: ${lastRun}.` : ""}
            </p>
          </div>
        </div>

        <div style={{ marginTop: 18 }}>
          <span style={label}>Message</span>
          <textarea
            className="input"
            rows={3}
            value={template}
            placeholder={fallback}
            onChange={(e) => update(kind === "absent" ? { absenceTemplate: e.target.value } : { inactiveTemplate: e.target.value })}
            style={{ ...inputStyle, width: "100%", resize: "vertical", fontFamily: "inherit" }}
          />
          <p style={hint}>
            Placeholders: {"{name}"}, {"{days}"}, {"{service}"}, {"{gym}"}. Leave empty for the default.
          </p>
          <p style={{ ...hint, color: "var(--c-cbd5e1)" }}>Preview: {preview(template, fallback, list[0])}</p>
        </div>

        <div style={{ marginTop: 16, display: "flex", alignItems: "center", gap: 12 }}>
          <button className="button" onClick={save} disabled={saving} style={{ padding: "9px 20px", fontSize: 13 }}>
            {saving ? "Saving…" : "Save settings"}
          </button>
          {message && (
            <span style={{ fontSize: 13, color: message.ok ? "var(--c-4ade80)" : "var(--c-fca5a5)" }}>{message.text}</span>
          )}
        </div>
      </div>

      {/* Who qualifies now */}
      <div style={card}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 12, marginBottom: 14 }}>
          <div>
            <h4 style={{ margin: 0, fontSize: 16, fontWeight: 600, color: "var(--c-ffffff)" }}>
              {kind === "absent" ? "Absent today" : "Inactive members"} ({list.length})
            </h4>
            <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)" }}>
              Who would get the message right now. Members without a phone number are left out.
            </p>
          </div>
          <input
            className="input"
            placeholder="Search…"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            style={{ ...inputStyle, width: 180 }}
          />
        </div>

        {loading ? (
          <div style={{ textAlign: "center", padding: "40px 20px", color: "var(--c-94a3b8)", fontSize: 14 }}>Loading…</div>
        ) : filtered.length === 0 ? (
          <div style={{ textAlign: "center", padding: "40px 20px", color: "var(--c-94a3b8)", fontSize: 14 }}>
            {kind === "absent" && days.length === 0 ? "Enter the numbers of days absent above." : "Nobody matches right now."}
          </div>
        ) : (
          <div style={{ maxHeight: 420, overflowY: "auto" }}>
            <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left" }}>
              <thead>
                <tr style={{ background: "var(--c-0e0e11)", color: "var(--c-94a3b8)", fontSize: 12, textTransform: "uppercase", letterSpacing: "0.05em" }}>
                  <th style={{ padding: "10px 14px", width: 40 }}>
                    <input
                      type="checkbox"
                      checked={filtered.every((c) => selected.has(c.id))}
                      onChange={(e) => {
                        const next = new Set(selected);
                        filtered.forEach((c) => (e.target.checked ? next.add(c.id) : next.delete(c.id)));
                        setSelected(next);
                      }}
                      style={{ accentColor: "var(--c-ffffff)" }}
                    />
                  </th>
                  <th style={{ padding: "10px 14px" }}>Member</th>
                  <th style={{ padding: "10px 14px" }}>Phone</th>
                  <th style={{ padding: "10px 14px" }}>Plan</th>
                  <th style={{ padding: "10px 14px" }}>{kind === "absent" ? "Days since visit" : "Days inactive"}</th>
                </tr>
              </thead>
              <tbody>
                {filtered.map((c) => (
                  <tr key={c.id} style={{ borderBottom: "1px solid var(--c-222228)" }}>
                    <td style={{ padding: "10px 14px" }}>
                      <input
                        type="checkbox"
                        checked={selected.has(c.id)}
                        onChange={() => {
                          const next = new Set(selected);
                          if (next.has(c.id)) next.delete(c.id);
                          else next.add(c.id);
                          setSelected(next);
                        }}
                        style={{ accentColor: "var(--c-ffffff)" }}
                      />
                    </td>
                    <td style={{ padding: "10px 14px", fontWeight: 600, color: "var(--c-ffffff)", fontSize: 13.5 }}>{c.fullName}</td>
                    <td style={{ padding: "10px 14px", color: "var(--c-cbd5e1)", fontSize: 13, fontFamily: "monospace" }}>{c.phoneNumber}</td>
                    <td style={{ padding: "10px 14px", color: "var(--c-94a3b8)", fontSize: 13 }}>{c.serviceName ?? "—"}</td>
                    <td style={{ padding: "10px 14px", color: "var(--c-fbbf24)", fontSize: 13, fontWeight: 600 }}>{c.days}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        <div style={{ marginTop: 16, paddingTop: 14, borderTop: "1px solid var(--c-222228)", display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <span style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>{list.filter((c) => selected.has(c.id)).length} selected</span>
          <button
            className="button"
            disabled={sending || !list.some((c) => selected.has(c.id))}
            onClick={send}
            style={{ padding: "9px 20px", fontSize: 13 }}
          >
            {sending ? "Sending…" : "Send now to selected"}
          </button>
        </div>
      </div>
    </div>
  );
}

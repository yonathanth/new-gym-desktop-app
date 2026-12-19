import { useEffect, useState } from "react";
import {
  smsConfigGet,
  smsConfigUpdate,
  smsOutreachConfigGet,
  smsOutreachConfigUpdate,
  smsProspectConfigGet,
  smsProspectConfigUpdate,
  type OutreachConfig,
  type ProspectSmsConfig,
  type SmsConfigDto,
} from "../api/tauri";
import SmsLengthHint from "./SmsLengthHint";
import PackageReminderDays from "./PackageReminderDays";

/**
 * Every kind of SMS the app sends, switched on or off in one place.
 *
 * Automatic messages are sent by the app from 9:00 while it is open. The others are
 * offered in the form that triggers them: when on, the "send SMS" box there starts
 * ticked (staff can untick it for one case); when off, the box is hidden.
 */

const DEFAULTS = {
  renewal: "Hi {name}, your membership expires on {expiry_date} ({days_left} day(s) left). Renew to keep enjoying {service}!",
  absence: "Hi {name}, we haven't seen you at the gym for {days} days. We miss you! Come back and keep your progress going.",
  inactive:
    "Hi {name}, we miss you at the gym! It's been {days} days since your membership ended. Come back and renew, we'd love to see you again.",
  welcome: "Welcome {name}! Thank you for joining us. We're excited to have you!",
  thankYou: "Hi {name}, thank you for renewing! We appreciate your continued trust. Enjoy {service}!",
  progress: "Hi {name}, your progress since last time: {changes}. Keep it up!",
  // Same as sms_prospects.rs; {gym} falls back to "our gym" there.
  prospectWelcome:
    "Hi {name}, thank you for your interest in {gym}! We'd love to see you. Visit us anytime to get started.",
  prospectFollowup:
    "Hi {name}, you asked about joining {gym} {days} days ago. We're ready when you are! Come in and start your journey.",
};

/** Sample values for the previews. */
const SAMPLE: Record<string, string> = {
  name: "Abebe",
  expiry_date: "October 26, 2026",
  days_left: "3",
  days: "8",
  service: "Monthly Gym",
  gym: "the gym",
  changes: "Weight 74.0kg->71.0kg, Body fat 18.0%->15.0%",
  weight_change: "74.0kg->71.0kg",
  bmi_change: "24.5->23.2",
  body_fat_change: "18.0%->15.0%",
  muscle_mass_change: "58.0kg->60.0kg",
  bmr_change: "1650kcal->1700kcal",
  visceral_fat_change: "9->8",
  protein_change: "16.0%->17.0%",
  subcutaneous_fat_change: "20.0%->18.0%",
};

const INACTIVE_AUDIENCES: { label: string; minDays: number | null }[] = [
  { label: "1+ month", minDays: 30 },
  { label: "3+ months", minDays: 90 },
  { label: "All", minDays: null },
];

const card: React.CSSProperties = {
  background: "var(--c-141417)",
  borderRadius: 10,
  padding: "20px 24px",
  border: "1px solid var(--c-27272e)",
  boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
};
const h4: React.CSSProperties = { margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" };
const sub: React.CSSProperties = { margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)", lineHeight: 1.4 };
const hint: React.CSSProperties = { fontSize: 12, color: "var(--c-94a3b8)", margin: "6px 0 0" };
const fieldLabel: React.CSSProperties = { fontSize: 12, fontWeight: 600, color: "var(--c-94a3b8)", marginBottom: 6, display: "block" };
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

function parseDays(text: string, allowZero: boolean): number[] {
  return [
    ...new Set(
      text
        .split(/[\s,]+/)
        .map((s) => parseInt(s, 10))
        .filter((n) => Number.isFinite(n) && (allowZero ? n >= 0 : n > 0))
    ),
  ].sort((a, b) => a - b);
}

function fill(template: string, fallback: string): string {
  return (template.trim() || fallback).replace(/\{(\w+)\}/g, (m, k: string) => SAMPLE[k] ?? m);
}

function errorText(e: unknown, fallback: string): string {
  const err = e as { message?: string; data?: unknown };
  return err?.message ?? (typeof err?.data === "string" ? err.data : null) ?? (String(e) || fallback);
}

/** One kind of message: its switch, and when on, its settings and template. */
function MessageRow({
  title,
  description,
  enabled,
  onToggle,
  template,
  onTemplate,
  fallback,
  tags,
  lastRun,
  children,
}: {
  title: string;
  description: string;
  enabled: boolean;
  onToggle: (on: boolean) => void;
  template: string;
  onTemplate: (t: string) => void;
  fallback: string;
  tags: string[];
  lastRun?: string | null;
  children?: React.ReactNode;
}) {
  const preview = fill(template, fallback);
  return (
    <div style={{ borderTop: "1px solid var(--c-27272e)", paddingTop: 16, marginTop: 16 }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", gap: 16 }}>
        <div>
          <div style={{ fontWeight: 600, fontSize: 14, color: "var(--c-ffffff)" }}>{title}</div>
          <div style={{ ...sub, marginTop: 2 }}>
            {description}
            {lastRun ? ` Last automatic run: ${lastRun}.` : ""}
          </div>
        </div>
        <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 13, color: "var(--c-e2e8f0)", cursor: "pointer", whiteSpace: "nowrap" }}>
          <input
            type="checkbox"
            checked={enabled}
            onChange={(e) => onToggle(e.target.checked)}
            style={{ width: 18, height: 18, cursor: "pointer", accentColor: "var(--c-ffffff)" }}
          />
          {enabled ? "On" : "Off"}
        </label>
      </div>

      {enabled && (
        <div style={{ display: "grid", gap: 12, marginTop: 14 }}>
          {children}
          <div>
            <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center", marginBottom: 6 }}>
              <span style={{ ...fieldLabel, margin: 0 }}>Message</span>
              {tags.map((tag) => (
                <button
                  key={tag}
                  type="button"
                  className="button ghost"
                  onClick={() => onTemplate(`${template || fallback} ${tag}`.trim())}
                  style={{ fontSize: 11, padding: "2px 8px", borderRadius: 4 }}
                >
                  +{tag}
                </button>
              ))}
            </div>
            <textarea
              className="input"
              rows={2}
              value={template}
              placeholder={fallback}
              onChange={(e) => onTemplate(e.target.value)}
              style={{ ...inputStyle, width: "100%", resize: "vertical", fontFamily: "inherit", lineHeight: 1.5 }}
            />
            <p style={{ ...hint, color: "var(--c-cbd5e1)" }}>Preview: {preview}</p>
            <p style={{ ...hint, display: "grid", gap: 2 }}>
              <SmsLengthHint text={preview} />
              <span>
                Counted on the preview; real names and dates can be longer, so leave some room. Leave empty for the
                default.
              </span>
            </p>
          </div>
        </div>
      )}
    </div>
  );
}

export default function SmsSettingsSection({
  onShowToast,
  onError,
}: {
  onShowToast: (msg: string) => void;
  onError: (msg: string | null) => void;
}) {
  const [sms, setSms] = useState<SmsConfigDto | null>(null);
  const [outreach, setOutreach] = useState<OutreachConfig | null>(null);
  const [prospect, setProspect] = useState<ProspectSmsConfig | null>(null);
  const [apiKey, setApiKey] = useState("");
  const [reminderDaysText, setReminderDaysText] = useState("");
  const [absenceDaysText, setAbsenceDaysText] = useState("");
  const [followupDaysText, setFollowupDaysText] = useState("");
  const [inactiveCustom, setInactiveCustom] = useState(false);
  const [customMin, setCustomMin] = useState("0");
  const [customMax, setCustomMax] = useState("");
  const [loadError, setLoadError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    Promise.all([smsConfigGet(), smsOutreachConfigGet(), smsProspectConfigGet()])
      .then(([s, o, p]) => {
        setSms(s);
        setOutreach(o);
        setProspect(p);
        setFollowupDaysText(p.followupDays.length ? p.followupDays.join(", ") : "1, 3, 7");
        setReminderDaysText(s.reminder_days.join(", "));
        setAbsenceDaysText(o.absenceDays.join(", "));
        const preset = o.inactiveMaxDays == null && INACTIVE_AUDIENCES.some((a) => a.minDays === o.inactiveMinDays);
        setInactiveCustom(!preset);
        if (!preset) {
          setCustomMin(o.inactiveMinDays != null ? String(o.inactiveMinDays) : "0");
          setCustomMax(o.inactiveMaxDays != null ? String(o.inactiveMaxDays) : "");
        }
      })
      .catch((e) => setLoadError(errorText(e, "Failed to load SMS settings")));
  }, []);

  if (!sms || !outreach || !prospect) {
    return <div style={{ ...card, color: "var(--c-94a3b8)", fontSize: 14 }}>{loadError ?? "Loading…"}</div>;
  }

  const setS = (patch: Partial<SmsConfigDto>) => setSms({ ...sms, ...patch });
  const setO = (patch: Partial<OutreachConfig>) => setOutreach({ ...outreach, ...patch });
  const setP = (patch: Partial<ProspectSmsConfig>) => setProspect({ ...prospect, ...patch });

  const inactiveMin = inactiveCustom
    ? Math.max(0, parseInt(customMin, 10) || 0)
    : outreach.inactiveMinDays;
  const inactiveMax = inactiveCustom && customMax.trim() !== "" ? Math.max(0, parseInt(customMax, 10) || 0) : null;
  const rangeError = inactiveMax != null && inactiveMin != null && inactiveMax < inactiveMin;

  const save = async () => {
    onError(null);
    setSaving(true);
    try {
      if (rangeError) throw new Error("Inactive members: the range of days ends before it starts");
      const reminderDays = parseDays(reminderDaysText, true);
      const absenceDays = parseDays(absenceDaysText, false);
      if (sms.auto_send_enabled && reminderDays.length === 0) {
        throw new Error("Renewal reminder: enter at least one number of days before expiry");
      }
      if (outreach.absenceEnabled && absenceDays.length === 0) {
        throw new Error("Absent members: enter at least one number of days absent");
      }
      const followupDays = parseDays(followupDaysText, false);
      if (prospect.followupEnabled && followupDays.length === 0) {
        throw new Error("Prospect follow-ups: enter at least one number of days");
      }
      await smsConfigUpdate({
        token: apiKey.trim() || undefined,
        auto_send_enabled: sms.auto_send_enabled,
        reminder_days: reminderDays,
        renewal_template: sms.renewal_template,
        registration_template: sms.registration_template,
        renewal_thank_you_template: sms.renewal_thank_you_template,
        measurement_progress_template: sms.measurement_progress_template,
        welcome_enabled: sms.welcome_enabled,
        thank_you_enabled: sms.thank_you_enabled,
        progress_enabled: sms.progress_enabled,
      });
      await smsOutreachConfigUpdate({
        absenceEnabled: outreach.absenceEnabled,
        absenceDays,
        absenceTemplate: outreach.absenceTemplate,
        inactiveEnabled: outreach.inactiveEnabled,
        inactiveFrequency: outreach.inactiveFrequency,
        inactiveMinDays: inactiveMin,
        inactiveMaxDays: inactiveMax,
        inactiveTemplate: outreach.inactiveTemplate,
      });
      await smsProspectConfigUpdate({ ...prospect, followupDays });
      setSms({ ...sms, reminder_days: reminderDays, has_token: sms.has_token || apiKey.trim() !== "" });
      setOutreach({ ...outreach, absenceDays, inactiveMinDays: inactiveMin, inactiveMaxDays: inactiveMax });
      setProspect({ ...prospect, followupDays });
      setApiKey("");
      onShowToast("SMS settings saved");
    } catch (e) {
      onError(errorText(e, "Failed to save SMS settings"));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div style={{ display: "grid", gap: 18 }}>
      {/* Provider */}
      <div style={card}>
        <h4 style={h4}>SMS Ethiopia</h4>
        <p style={sub}>
          Create an API key in the SMS Ethiopia dashboard under Console → API Keys. The sender name your members see
          comes from the campaign the key belongs to. Only Ethio Telecom numbers (09…) can receive messages; Safaricom
          numbers (07…) are skipped.
        </p>
        <div style={{ marginTop: 14, maxWidth: 420 }}>
          <span style={fieldLabel}>API key</span>
          <input
            className="input"
            type="password"
            autoComplete="off"
            placeholder={sms.has_token ? "Saved. Enter a new key to replace it" : "Paste your SMS Ethiopia API key"}
            value={apiKey}
            onChange={(e) => setApiKey(e.target.value)}
            style={inputStyle}
          />
          <p style={{ ...hint, color: sms.has_token ? "var(--c-4ade80)" : "var(--c-fbbf24)" }}>
            {sms.has_token ? "An API key is saved." : "No API key yet: no SMS can be sent."}
          </p>
        </div>
      </div>

      {/* Automatic */}
      <div style={card}>
        <h4 style={h4}>Automatic messages</h4>
        <p style={sub}>Sent by this app from 9:00 while it is open, also when it is opened later in the day.</p>

        <MessageRow
          title="Renewal reminder"
          description="Members whose membership ends in exactly one of these numbers of days."
          enabled={sms.auto_send_enabled}
          onToggle={(on) => setS({ auto_send_enabled: on })}
          template={sms.renewal_template ?? ""}
          onTemplate={(t) => setS({ renewal_template: t })}
          fallback={DEFAULTS.renewal}
          tags={["{name}", "{expiry_date}", "{days_left}", "{service}"]}
          lastRun={sms.renewal_last_run}
        >
          <div>
            <span style={fieldLabel}>Days before expiry</span>
            <input
              className="input"
              value={reminderDaysText}
              onChange={(e) => setReminderDaysText(e.target.value)}
              placeholder="7, 3, 0"
              style={{ ...inputStyle, maxWidth: 220 }}
            />
            <p style={hint}>Separate with commas; 0 is the last day. Packages can set their own below.</p>
            <PackageReminderDays gymWide={reminderDaysText} onShowToast={onShowToast} />
          </div>
        </MessageRow>

        <MessageRow
          title="Absent members"
          description="Active members whose last visit was exactly one of these numbers of days ago."
          enabled={outreach.absenceEnabled}
          onToggle={(on) => setO({ absenceEnabled: on })}
          template={outreach.absenceTemplate ?? ""}
          onTemplate={(t) => setO({ absenceTemplate: t })}
          fallback={DEFAULTS.absence}
          tags={["{name}", "{days}", "{service}", "{gym}"]}
          lastRun={outreach.absenceLastRun}
        >
          <div>
            <span style={fieldLabel}>Days absent</span>
            <input
              className="input"
              value={absenceDaysText}
              onChange={(e) => setAbsenceDaysText(e.target.value)}
              placeholder="3, 5, 7"
              style={{ ...inputStyle, maxWidth: 220 }}
            />
            <p style={hint}>Each member gets one message per number.</p>
          </div>
        </MessageRow>

        <MessageRow
          title="Inactive members"
          description="Members whose membership ended, texted on a regular schedule to win them back."
          enabled={outreach.inactiveEnabled}
          onToggle={(on) => setO({ inactiveEnabled: on })}
          template={outreach.inactiveTemplate ?? ""}
          onTemplate={(t) => setO({ inactiveTemplate: t })}
          fallback={DEFAULTS.inactive}
          tags={["{name}", "{days}", "{service}", "{gym}"]}
          lastRun={outreach.inactiveLastRun}
        >
          <div style={{ display: "flex", gap: 24, flexWrap: "wrap" }}>
            <div>
              <span style={fieldLabel}>Inactive for</span>
              <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                {INACTIVE_AUDIENCES.map((a) => (
                  <button
                    key={a.label}
                    type="button"
                    style={pill(!inactiveCustom && outreach.inactiveMinDays === a.minDays)}
                    onClick={() => {
                      setInactiveCustom(false);
                      setO({ inactiveMinDays: a.minDays, inactiveMaxDays: null });
                    }}
                  >
                    {a.label}
                  </button>
                ))}
                <button type="button" style={pill(inactiveCustom)} onClick={() => setInactiveCustom(true)}>
                  Custom
                </button>
              </div>
              {inactiveCustom && (
                <div style={{ display: "flex", alignItems: "center", gap: 8, marginTop: 8 }}>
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
                  <span style={{ fontSize: 13, color: rangeError ? "var(--c-fca5a5)" : "var(--c-94a3b8)" }}>
                    {rangeError ? "ends before it starts" : "days"}
                  </span>
                </div>
              )}
            </div>
            <div>
              <span style={fieldLabel}>How often</span>
              <div style={{ display: "flex", gap: 6 }}>
                {(["weekly", "monthly"] as const).map((f) => (
                  <button key={f} type="button" style={pill(outreach.inactiveFrequency === f)} onClick={() => setO({ inactiveFrequency: f })}>
                    {f === "weekly" ? "Once a week" : "Once a month"}
                  </button>
                ))}
              </div>
            </div>
          </div>
        </MessageRow>

        <MessageRow
          title="Prospect welcome"
          description="Prospects from the website or the desk, soon after they sign up (between 9:00 and 20:00; evening sign-ups get it the next morning). Prospects added before this is switched on are not texted."
          enabled={prospect.welcomeEnabled}
          onToggle={(on) => setP({ welcomeEnabled: on })}
          template={prospect.welcomeTemplate ?? ""}
          onTemplate={(t) => setP({ welcomeTemplate: t })}
          fallback={DEFAULTS.prospectWelcome}
          tags={["{name}", "{service}", "{gym}"]}
        />

        <MessageRow
          title="Prospect follow-ups"
          description="Prospects still waiting to join, once for each number of days after they signed up. Stops when they join, are marked not interested, or their number belongs to a member. At most one message a day each."
          enabled={prospect.followupEnabled}
          onToggle={(on) => setP({ followupEnabled: on })}
          template={prospect.followupTemplate ?? ""}
          onTemplate={(t) => setP({ followupTemplate: t })}
          fallback={DEFAULTS.prospectFollowup}
          tags={["{name}", "{days}", "{service}", "{gym}"]}
        >
          <div>
            <span style={fieldLabel}>Days after signing up</span>
            <input
              className="input"
              value={followupDaysText}
              onChange={(e) => setFollowupDaysText(e.target.value)}
              placeholder="1, 3, 7"
              style={{ ...inputStyle, maxWidth: 220 }}
            />
            <p style={hint}>
              Separate with commas. A step missed while the app was closed still goes out up to 2 days late.
            </p>
          </div>
        </MessageRow>
      </div>

      {/* Offered in forms */}
      <div style={card}>
        <h4 style={h4}>Messages offered in forms</h4>
        <p style={sub}>
          When on, the "Send SMS" box in that form starts ticked, and staff can untick it for one member. When off, the box
          is hidden and the message is never sent.
        </p>

        <MessageRow
          title="Welcome"
          description="When a new member is registered."
          enabled={sms.welcome_enabled}
          onToggle={(on) => setS({ welcome_enabled: on })}
          template={sms.registration_template ?? ""}
          onTemplate={(t) => setS({ registration_template: t })}
          fallback={DEFAULTS.welcome}
          tags={["{name}"]}
        />

        <MessageRow
          title="Thank you for renewing"
          description="When a member renews, is reactivated, or pays for a plan."
          enabled={sms.thank_you_enabled}
          onToggle={(on) => setS({ thank_you_enabled: on })}
          template={sms.renewal_thank_you_template ?? ""}
          onTemplate={(t) => setS({ renewal_thank_you_template: t })}
          fallback={DEFAULTS.thankYou}
          tags={["{name}", "{service}"]}
        />

        <MessageRow
          title="Measurement progress"
          description="When a new body measurement is saved for a member who has an earlier one."
          enabled={sms.progress_enabled}
          onToggle={(on) => setS({ progress_enabled: on })}
          template={sms.measurement_progress_template ?? ""}
          onTemplate={(t) => setS({ measurement_progress_template: t })}
          fallback={DEFAULTS.progress}
          tags={["{name}", "{changes}", "{weight_change}", "{bmi_change}", "{body_fat_change}", "{muscle_mass_change}"]}
        >
          <p style={{ ...hint, margin: 0 }}>{"{changes}"} lists only the measurements that changed, which keeps the message short.</p>
        </MessageRow>
      </div>

      <div style={{ display: "flex", justifyContent: "flex-end" }}>
        <button className="button" disabled={saving || rangeError} onClick={save} style={{ padding: "10px 22px", fontSize: 13, fontWeight: 600 }}>
          {saving ? "Saving…" : "Save SMS settings"}
        </button>
      </div>
    </div>
  );
}

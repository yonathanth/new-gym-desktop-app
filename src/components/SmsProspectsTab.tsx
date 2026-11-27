import { useCallback, useEffect, useMemo, useState } from "react";
import {
  serviceList,
  smsProspectCandidates,
  smsProspectSend,
  type ProspectSmsAudience,
  type ProspectSmsCandidate,
  type ServiceDto,
} from "../api/tauri";
import SmsLengthHint from "./SmsLengthHint";
import { DEFAULT_PROSPECT_MESSAGE, prospectBatchSummary, prospectSmsPreview } from "../utils/prospectSms";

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

const STATUSES: { id: NonNullable<ProspectSmsAudience["status"]>; label: string }[] = [
  { id: "pending", label: "Waiting to join" },
  { id: "ignored", label: "Not interested" },
  { id: "all", label: "Both" },
];

/** Added within: at most this many days ago (null = any time). */
const ADDED: { label: string; maxDays: number | null }[] = [
  { label: "Last 7 days", maxDays: 7 },
  { label: "Last 30 days", maxDays: 30 },
  { label: "Last 90 days", maxDays: 90 },
  { label: "Any time", maxDays: null },
];

const NOT_TEXTED: { label: string; days: number | null }[] = [
  { label: "Anyone", days: null },
  { label: "Not texted in 7 days", days: 7 },
  { label: "Not texted in 30 days", days: 30 },
];

function errorText(e: unknown, fallback: string): string {
  const err = e as { message?: string; data?: unknown };
  return err?.message ?? (typeof err?.data === "string" ? err.data : null) ?? (String(e) || fallback);
}

function shortDate(iso: string | null): string {
  if (!iso) return "Never";
  const days = Math.floor((Date.now() - new Date(iso).getTime()) / 86400000);
  if (days <= 0) return "Today";
  if (days === 1) return "Yesterday";
  return `${days} days ago`;
}

/**
 * Sends by hand to prospects: people who asked about joining and have not. Those who
 * joined are never listed. Automatic welcome and follow-up messages are in Settings → SMS.
 */
export default function SmsProspectsTab() {
  const [status, setStatus] = useState<NonNullable<ProspectSmsAudience["status"]>>("pending");
  const [maxDays, setMaxDays] = useState<number | null>(30);
  const [notTexted, setNotTexted] = useState<number | null>(null);
  const [serviceId, setServiceId] = useState<string>("all");
  const [services, setServices] = useState<ServiceDto[]>([]);
  const [list, setList] = useState<ProspectSmsCandidate[]>([]);
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [search, setSearch] = useState("");
  const [template, setTemplate] = useState(DEFAULT_PROSPECT_MESSAGE);
  const [loading, setLoading] = useState(false);
  const [sending, setSending] = useState(false);
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);

  useEffect(() => {
    serviceList()
      .then(setServices)
      .catch(() => setServices([]));
  }, []);

  const loadList = useCallback(async () => {
    setLoading(true);
    try {
      const rows = await smsProspectCandidates({
        status,
        maxDays: maxDays ?? undefined,
        notTextedDays: notTexted ?? undefined,
        serviceId: serviceId === "all" ? undefined : Number(serviceId),
      });
      setList(rows);
      setSelected(new Set(rows.map((r) => r.id)));
    } catch (e) {
      setMessage({ ok: false, text: errorText(e, "Failed to load prospects") });
    } finally {
      setLoading(false);
    }
  }, [status, maxDays, notTexted, serviceId]);

  useEffect(() => {
    loadList();
  }, [loadList]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return q ? list.filter((c) => c.fullName.toLowerCase().includes(q) || c.phoneNumber.includes(q)) : list;
  }, [list, search]);

  const chosen = list.filter((c) => selected.has(c.id));
  const sample = chosen[0] ?? list[0];
  const preview = prospectSmsPreview(
    template,
    sample ? { name: sample.fullName, days: sample.days, service: sample.serviceName } : undefined
  );

  const send = async () => {
    if (chosen.length === 0 || !template.trim()) return;
    if (!window.confirm(`Send an SMS to ${chosen.length} prospect(s) now?`)) return;
    setSending(true);
    setMessage(null);
    try {
      const r = await smsProspectSend(
        chosen.map((c) => c.id),
        template
      );
      setMessage({ ok: r.failed === 0, text: `${prospectBatchSummary(r)}${r.failed > 0 ? " See History for each reason." : ""}` });
      loadList();
    } catch (e) {
      setMessage({ ok: false, text: errorText(e, "Sending failed") });
    } finally {
      setSending(false);
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16, width: "100%" }}>
      {/* Who and what */}
      <div style={card}>
        <h4 style={{ margin: 0, fontSize: 16, fontWeight: 600, color: "var(--c-ffffff)" }}>Prospects</h4>
        <p style={{ margin: "4px 0 18px", fontSize: 13, color: "var(--c-94a3b8)" }}>
          People who asked about joining but have not. Automatic welcome and follow-up messages are set up in Settings → SMS.
        </p>

        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(260px, 1fr))", gap: 18 }}>
          <div>
            <span style={label}>Status</span>
            <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
              {STATUSES.map((s) => (
                <button key={s.id} type="button" style={pill(status === s.id)} onClick={() => setStatus(s.id)}>
                  {s.label}
                </button>
              ))}
            </div>
          </div>
          <div>
            <span style={label}>Added</span>
            <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
              {ADDED.map((a) => (
                <button key={a.label} type="button" style={pill(maxDays === a.maxDays)} onClick={() => setMaxDays(a.maxDays)}>
                  {a.label}
                </button>
              ))}
            </div>
          </div>
          <div>
            <span style={label}>Already texted</span>
            <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
              {NOT_TEXTED.map((n) => (
                <button key={n.label} type="button" style={pill(notTexted === n.days)} onClick={() => setNotTexted(n.days)}>
                  {n.label}
                </button>
              ))}
            </div>
          </div>
          <div>
            <span style={label}>Interested in</span>
            <select className="input" value={serviceId} onChange={(e) => setServiceId(e.target.value)} style={{ ...inputStyle, maxWidth: 260 }}>
              <option value="all">Any plan</option>
              {services.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.name}
                </option>
              ))}
            </select>
          </div>
        </div>

        <div style={{ marginTop: 18 }}>
          <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center", marginBottom: 6 }}>
            <span style={{ ...label, margin: 0 }}>Message</span>
            {["{name}", "{service}", "{days}", "{gym}"].map((t) => (
              <button
                key={t}
                type="button"
                className="button ghost"
                onClick={() => setTemplate((m) => `${m.trimEnd()} ${t}`.trim())}
                style={{ fontSize: 11, padding: "2px 8px", borderRadius: 4 }}
              >
                +{t}
              </button>
            ))}
          </div>
          <textarea
            className="input"
            rows={3}
            value={template}
            onChange={(e) => setTemplate(e.target.value)}
            style={{ ...inputStyle, width: "100%", resize: "vertical", fontFamily: "inherit" }}
          />
          <p style={hint}>{"{days}"} is the number of days since they were added; {"{service}"} the plan they asked about.</p>
          <p style={{ ...hint, color: "var(--c-cbd5e1)" }}>Preview: {preview}</p>
          <p style={hint}>
            <SmsLengthHint text={preview} />
          </p>
        </div>

        {message && (
          <p style={{ margin: "14px 0 0", fontSize: 13, color: message.ok ? "var(--c-4ade80)" : "var(--c-fca5a5)" }}>{message.text}</p>
        )}
      </div>

      {/* Who matches */}
      <div style={card}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 12, marginBottom: 14 }}>
          <div>
            <h4 style={{ margin: 0, fontSize: 16, fontWeight: 600, color: "var(--c-ffffff)" }}>Matching prospects ({list.length})</h4>
            <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)" }}>
              Prospects without a phone number, and those who already joined, are left out.
            </p>
          </div>
          <input className="input" placeholder="Search…" value={search} onChange={(e) => setSearch(e.target.value)} style={{ ...inputStyle, width: 180 }} />
        </div>

        {loading ? (
          <div style={{ textAlign: "center", padding: "40px 20px", color: "var(--c-94a3b8)", fontSize: 14 }}>Loading…</div>
        ) : filtered.length === 0 ? (
          <div style={{ textAlign: "center", padding: "40px 20px", color: "var(--c-94a3b8)", fontSize: 14 }}>Nobody matches right now.</div>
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
                  <th style={{ padding: "10px 14px" }}>Prospect</th>
                  <th style={{ padding: "10px 14px" }}>Phone</th>
                  <th style={{ padding: "10px 14px" }}>Interested in</th>
                  <th style={{ padding: "10px 14px" }}>Added</th>
                  <th style={{ padding: "10px 14px" }}>Last texted</th>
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
                    <td style={{ padding: "10px 14px", fontWeight: 600, color: "var(--c-ffffff)", fontSize: 13.5 }}>
                      {c.fullName}
                      {c.status === "ignored" && (
                        <span style={{ marginLeft: 8, fontSize: 11, fontWeight: 500, color: "var(--c-94a3b8)" }}>not interested</span>
                      )}
                    </td>
                    <td style={{ padding: "10px 14px", color: "var(--c-cbd5e1)", fontSize: 13, fontFamily: "monospace" }}>{c.phoneNumber}</td>
                    <td style={{ padding: "10px 14px", color: "var(--c-94a3b8)", fontSize: 13 }}>{c.serviceName ?? "—"}</td>
                    <td style={{ padding: "10px 14px", color: "var(--c-94a3b8)", fontSize: 13 }}>
                      {c.days === 0 ? "Today" : `${c.days} day${c.days === 1 ? "" : "s"} ago`}
                    </td>
                    <td style={{ padding: "10px 14px", color: c.smsCount > 0 ? "var(--c-fbbf24)" : "var(--c-94a3b8)", fontSize: 13 }}>
                      {shortDate(c.lastSmsAt)}
                      {c.smsCount > 0 && <span style={{ color: "var(--c-94a3b8)" }}> · {c.smsCount}×</span>}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        <div style={{ marginTop: 16, paddingTop: 14, borderTop: "1px solid var(--c-222228)", display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <span style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>{chosen.length} selected</span>
          <button
            className="button"
            disabled={sending || chosen.length === 0 || !template.trim()}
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

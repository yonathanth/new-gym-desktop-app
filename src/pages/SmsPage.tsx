import { useAuth } from "../AuthContext";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  smsSendSingle,
  smsSendBulk,
  smsSendPersonalized,
  smsHistory,
  smsRefreshStatuses,
  smsRenewalCandidates,
  smsSendRenewalToMembers,
  memberList,
  serviceList,
  type ServiceDto,
  type SmsBatchResult,
  type SmsHistoryItem,
  type RenewalCandidateDto,
  type MemberSummaryDto,
} from "../api/tauri";
import { formatDate } from "../utils/date";
import SmsOutreachTab from "../components/SmsOutreachTab";
import SmsProspectsTab from "../components/SmsProspectsTab";
import SmsLengthHint from "../components/SmsLengthHint";
import { useCalendar } from "../CalendarContext";

type Tab = "send" | "renewal" | "outreach" | "prospects" | "history";
type SendSubMode = "members" | "single" | "bulk";

/** "Sent 12, failed 1: <first reason>" */
function batchSummary(r: SmsBatchResult): string {
  return r.failed === 0
    ? `Sent ${r.sent} SMS.`
    : `Sent ${r.sent}, failed ${r.failed}${r.first_error ? `: ${r.first_error}` : ""}. See History for each reason.`;
}

function getErrorMessage(e: unknown, fallback: string): string {
  const err = e as { message?: string; data?: unknown };
  let msg =
    err?.message ??
    (typeof err?.data === "string" ? err.data : null) ??
    (err && typeof err === "object" && "message" in err ? String((err as { message: unknown }).message) : null) ??
    String(e);
  msg = msg || fallback;
  return msg;
}

export default function SmsPage() {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);

  // Bulk, outreach and renewal sends reach many members at once, and the history
  // lists everyone messaged; each has its own permission (the backend checks too).
  const { can } = useAuth();
  const canBulk = can("sms.bulk");
  const canHistory = can("sms.history.view");
  const [activeTab, setActiveTab] = useState<Tab>("send");
  const [sendSubMode, setSendSubMode] = useState<SendSubMode>(canBulk ? "members" : "single");

  const [error, setError] = useState<string | null>(null);
  const [successMessage, setSuccessMessage] = useState<string | null>(null);

  // Send section
  const [singlePhone, setSinglePhone] = useState("");
  const [singleMessage, setSingleMessage] = useState("");
  const [singleSending, setSingleSending] = useState(false);

  const [bulkPhones, setBulkPhones] = useState("");
  const [bulkMessage, setBulkMessage] = useState("");
  const [bulkSending, setBulkSending] = useState(false);

  const [memberSearch, setMemberSearch] = useState("");
  // Narrow the recipients before choosing them, e.g. only inactive members.
  const [pickStatus, setPickStatus] = useState<string>("all");
  const [pickService, setPickService] = useState<string>("all");
  const [pickServices, setPickServices] = useState<ServiceDto[]>([]);
  const [memberListForPick, setMemberListForPick] = useState<MemberSummaryDto[]>([]);
  const [membersLoading, setMembersLoading] = useState(false);
  const [selectedMemberIds, setSelectedMemberIds] = useState<Set<number>>(new Set());
  const [memberMessage, setMemberMessage] = useState("");
  const [sendByMembersSending, setSendByMembersSending] = useState(false);

  // Renewal section
  const [candidates, setCandidates] = useState<RenewalCandidateDto[]>([]);
  const [candidateSearch, setCandidateSearch] = useState("");
  const [candidatesLoading, setCandidatesLoading] = useState(false);
  const [selectedCandidateIds, setSelectedCandidateIds] = useState<Set<number>>(new Set());
  const [renewalSending, setRenewalSending] = useState(false);

  // History section
  const [historyDays, setHistoryDays] = useState<number>(30);
  const [historyItems, setHistoryItems] = useState<SmsHistoryItem[]>([]);
  const [historySearch, setHistorySearch] = useState("");
  const [historyTotal, setHistoryTotal] = useState(0);
  const [historyLoading, setHistoryLoading] = useState(false);
  const [historyPage, setHistoryPage] = useState(0);
  const historyLimit = 50;

  const showSuccess = (msg: string) => {
    setSuccessMessage(msg);
    setTimeout(() => setSuccessMessage((prev) => (prev === msg ? null : prev)), 4000);
  };

  const loadHistory = useCallback(async () => {
    setHistoryLoading(true);
    setError(null);
    try {
      // Delivery is looked up first, so what is shown is current; offline it just shows the last known state.
      await smsRefreshStatuses().catch(() => 0);
      const { items, total } = await smsHistory(
        historyDays,
        historyLimit,
        historyPage * historyLimit
      );
      setHistoryItems(items);
      setHistoryTotal(total);
    } catch (e) {
      setError(getErrorMessage(e, "Failed to load SMS history"));
    } finally {
      setHistoryLoading(false);
    }
  }, [historyDays, historyLimit, historyPage]);

  useEffect(() => {
    if (activeTab === "history") loadHistory();
  }, [activeTab, historyDays, historyPage, loadHistory]);

  // While the history is open and something is still on its way, check again every 30 seconds.
  const historyHasPending = historyItems.some((h) => h.status === "queued" || h.status === "sent");
  useEffect(() => {
    if (activeTab !== "history" || !historyHasPending) return;
    const id = setInterval(loadHistory, 30_000);
    return () => clearInterval(id);
  }, [activeTab, historyHasPending, loadHistory]);

  const loadCandidates = useCallback(async () => {
    setCandidatesLoading(true);
    setError(null);
    try {
      const list = await smsRenewalCandidates();
      setCandidates(list);
      setSelectedCandidateIds(new Set(list.map((c) => c.id)));
    } catch (e) {
      setError(getErrorMessage(e, "Failed to load renewal candidates"));
    } finally {
      setCandidatesLoading(false);
    }
  }, []);

  useEffect(() => {
    if (activeTab === "renewal") loadCandidates();
  }, [activeTab, loadCandidates]);

  const loadMembersForPick = useCallback(async () => {
    setMembersLoading(true);
    try {
      const list = await memberList({
        // High enough that "Select all" reaches everyone the filters match.
        limit: 5000,
        offset: 0,
        search: memberSearch.trim() || undefined,
        status_filter: pickStatus === "all" ? undefined : pickStatus,
        service_filter: pickService === "all" ? undefined : Number(pickService),
      });
      setMemberListForPick(list.data);
    } catch {
      setMemberListForPick([]);
    } finally {
      setMembersLoading(false);
    }
  }, [memberSearch, pickStatus, pickService]);

  useEffect(() => {
    if (sendSubMode === "members" && pickServices.length === 0) {
      serviceList().then(setPickServices).catch(() => setPickServices([]));
    }
  }, [sendSubMode, pickServices.length]);

  useEffect(() => {
    if (activeTab === "send" && sendSubMode === "members") {
      loadMembersForPick();
    }
  }, [activeTab, sendSubMode, memberSearch, pickStatus, pickService, loadMembersForPick]);

  const toggleCandidate = (id: number) => {
    setSelectedCandidateIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const toggleMember = (id: number) => {
    setSelectedMemberIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const filteredCandidates = useMemo(() => {
    if (!candidateSearch.trim()) return candidates;
    const q = candidateSearch.toLowerCase();
    return candidates.filter(
      (c) =>
        c.full_name.toLowerCase().includes(q) ||
        c.phone_number.toLowerCase().includes(q)
    );
  }, [candidates, candidateSearch]);

  /** {name} is counted as the longest selected member's name. */
  const longestSelectedName = useMemo(
    () =>
      memberListForPick
        .filter((m) => selectedMemberIds.has(m.id))
        .reduce((a, m) => (m.full_name.trim().length > a.length ? m.full_name.trim() : a), "Abebe Kebede"),
    [memberListForPick, selectedMemberIds]
  );

  const filteredHistory = useMemo(() => {
    if (!historySearch.trim()) return historyItems;
    const q = historySearch.toLowerCase();
    return historyItems.filter(
      (h) =>
        h.phone_number.toLowerCase().includes(q) ||
        h.message.toLowerCase().includes(q) ||
        h.status.toLowerCase().includes(q)
    );
  }, [historyItems, historySearch]);

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 20,
        width: "100%",
        maxWidth: "100%",
        minWidth: 0,
        boxSizing: "border-box",
      }}
    >
      {/* Top Header */}
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          flexWrap: "wrap",
          gap: 16,
          width: "100%",
        }}
      >
        <div>
          <h2 style={{ margin: 0, fontSize: 20, fontWeight: 700, color: "var(--c-ffffff)", letterSpacing: "-0.01em" }}>
            SMS Messaging
          </h2>
          <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)" }}>
            Send messages by hand and track delivery. Automatic messages are set up in Settings → SMS.
          </p>
        </div>

      </div>

      {/* Segmented Pill Tabs */}
      <div
        style={{
          display: "inline-flex",
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 8,
          padding: 3,
          gap: 4,
          width: "fit-content",
        }}
      >
        <button
          onClick={() => {
            setActiveTab("send");
            setError(null);
          }}
          style={{
            background: activeTab === "send" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
            border: activeTab === "send" ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
            color: activeTab === "send" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
            borderRadius: 6,
            padding: "6px 14px",
            fontSize: 13,
            fontWeight: activeTab === "send" ? 600 : 500,
            cursor: "pointer",
            transition: "all 120ms ease",
          }}
        >
          Send SMS
        </button>

        {canBulk && (
          <button
            onClick={() => {
              setActiveTab("renewal");
              setError(null);
            }}
            style={{
              background: activeTab === "renewal" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
              border: activeTab === "renewal" ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
              color: activeTab === "renewal" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
              borderRadius: 6,
              padding: "6px 14px",
              fontSize: 13,
              fontWeight: activeTab === "renewal" ? 600 : 500,
              cursor: "pointer",
              transition: "all 120ms ease",
            }}
          >
            Renewal Reminders
          </button>
        )}

        {canBulk && (
          <button
            onClick={() => {
              setActiveTab("outreach");
              setError(null);
            }}
            style={{
              background: activeTab === "outreach" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
              border: activeTab === "outreach" ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
              color: activeTab === "outreach" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
              borderRadius: 6,
              padding: "6px 14px",
              fontSize: 13,
              fontWeight: activeTab === "outreach" ? 600 : 500,
              cursor: "pointer",
              transition: "all 120ms ease",
            }}
          >
            Absent &amp; Inactive
          </button>
        )}

        {canBulk && (
          <button
            onClick={() => {
              setActiveTab("prospects");
              setError(null);
            }}
            style={{
              background: activeTab === "prospects" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
              border: activeTab === "prospects" ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
              color: activeTab === "prospects" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
              borderRadius: 6,
              padding: "6px 14px",
              fontSize: 13,
              fontWeight: activeTab === "prospects" ? 600 : 500,
              cursor: "pointer",
              transition: "all 120ms ease",
            }}
          >
            Prospects
          </button>
        )}

        {canHistory && (
          <button
            onClick={() => {
              setActiveTab("history");
              setError(null);
            }}
            style={{
              background: activeTab === "history" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
              border: activeTab === "history" ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
              color: activeTab === "history" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
              borderRadius: 6,
              padding: "6px 14px",
              fontSize: 13,
              fontWeight: activeTab === "history" ? 600 : 500,
              cursor: "pointer",
              transition: "all 120ms ease",
            }}
          >
            SMS History
          </button>
        )}
      </div>

      {/* Alerts */}
      {error && (
        <div
          style={{
            background: "rgba(239, 68, 68, 0.12)",
            border: "1px solid rgba(239, 68, 68, 0.4)",
            borderRadius: 8,
            padding: "12px 16px",
            color: "var(--c-fca5a5)",
            fontSize: 13,
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
          }}
        >
          <span>{error}</span>
          <button
            onClick={() => setError(null)}
            style={{ background: "transparent", border: "none", color: "var(--c-fca5a5)", cursor: "pointer", fontWeight: 600 }}
          >
            Dismiss
          </button>
        </div>
      )}

      {successMessage && (
        <div
          style={{
            background: "rgba(34, 197, 94, 0.12)",
            border: "1px solid rgba(34, 197, 94, 0.4)",
            borderRadius: 8,
            padding: "12px 16px",
            color: "var(--c-4ade80)",
            fontSize: 13,
            fontWeight: 500,
          }}
        >
          {successMessage}
        </div>
      )}

      {/* TAB 1: SEND SMS */}
      {activeTab === "send" && (
        <div
          style={{
            background: "var(--c-141417)",
            borderRadius: 10,
            padding: "20px 24px",
            border: "1px solid var(--c-27272e)",
            boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
            width: "100%",
            boxSizing: "border-box",
          }}
        >
          {/* Sub-mode Segmented Switcher */}
          <div
            style={{
              display: "flex",
              alignItems: "center",
              gap: 8,
              marginBottom: 20,
              paddingBottom: 16,
              borderBottom: "1px solid var(--c-222228)",
            }}
          >
            <span style={{ fontSize: 13, fontWeight: 600, color: "var(--c-94a3b8)", marginRight: 6 }}>
              Recipient Mode:
            </span>
            <div
              style={{
                display: "flex",
                gap: 4,
                background: "var(--c-0c0c0e)",
                padding: 4,
                borderRadius: 8,
                border: "1px solid var(--c-27272e)",
              }}
            >
              {canBulk && (
                <button
                  className={`button ${sendSubMode === "members" ? "" : "ghost"}`}
                  onClick={() => setSendSubMode("members")}
                  style={{ fontSize: 13, padding: "6px 14px", borderRadius: 6, fontWeight: sendSubMode === "members" ? 600 : 500 }}
                >
                  Select Gym Members
                </button>
              )}
              <button
                className={`button ${sendSubMode === "single" ? "" : "ghost"}`}
                onClick={() => setSendSubMode("single")}
                style={{ fontSize: 13, padding: "6px 14px", borderRadius: 6, fontWeight: sendSubMode === "single" ? 600 : 500 }}
              >
                Single Number
              </button>
              {canBulk && (
                <button
                  className={`button ${sendSubMode === "bulk" ? "" : "ghost"}`}
                  onClick={() => setSendSubMode("bulk")}
                  style={{ fontSize: 13, padding: "6px 14px", borderRadius: 6, fontWeight: sendSubMode === "bulk" ? 600 : 500 }}
                >
                  Bulk Custom Numbers
                </button>
              )}
            </div>
          </div>

          {/* Mode 1: Select Gym Members */}
          {sendSubMode === "members" && (
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 24 }}>
              {/* Left Column: Member Search & Multi-Select List */}
              <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                  <label style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>
                    Select Recipients ({selectedMemberIds.size} chosen)
                  </label>
                  <div style={{ display: "flex", gap: 8 }}>
                    <button
                      type="button"
                      className="button ghost"
                      style={{ fontSize: 11, padding: "3px 8px" }}
                      onClick={() => setSelectedMemberIds(new Set(memberListForPick.map((m) => m.id)))}
                    >
                      Select all
                    </button>
                    <button
                      type="button"
                      className="button ghost"
                      style={{ fontSize: 11, padding: "3px 8px" }}
                      onClick={() => setSelectedMemberIds(new Set())}
                    >
                      Clear
                    </button>
                  </div>
                </div>

                <input
                  className="input"
                  placeholder="Search name / phone / ID..."
                  value={memberSearch}
                  onChange={(e) => setMemberSearch(e.target.value)}
                  style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                />

                <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
                  <select
                    className="input"
                    value={pickStatus}
                    onChange={(e) => setPickStatus(e.target.value)}
                    title="Member status"
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  >
                    <option value="all">All statuses</option>
                    <option value="active">Active only</option>
                    <option value="inactive">Inactive only</option>
                    <option value="frozen">Frozen only</option>
                    <option value="pending">Pending only</option>
                  </select>
                  <select
                    className="input"
                    value={pickService}
                    onChange={(e) => setPickService(e.target.value)}
                    title="Membership plan"
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  >
                    <option value="all">All plans</option>
                    {pickServices.map((sv) => (
                      <option key={sv.id} value={String(sv.id)}>
                        {sv.name}
                      </option>
                    ))}
                  </select>
                </div>
                <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)" }}>
                  {membersLoading ? "Loading…" : `${memberListForPick.length} member(s) match`} · "Select all" picks every match
                </div>

                <div
                  style={{
                    height: 280,
                    overflowY: "auto",
                    background: "var(--c-0c0c0e)",
                    border: "1px solid var(--c-27272e)",
                    borderRadius: 8,
                    padding: "6px 10px",
                  }}
                >
                  {membersLoading ? (
                    <div style={{ color: "var(--c-94a3b8)", fontSize: 13, textAlign: "center", padding: 30 }}>
                      Loading members...
                    </div>
                  ) : memberListForPick.length === 0 ? (
                    <div style={{ color: "var(--c-94a3b8)", fontSize: 13, textAlign: "center", padding: 30 }}>
                      No members found
                    </div>
                  ) : (
                    memberListForPick.map((m) => {
                      const isSelected = selectedMemberIds.has(m.id);
                      return (
                        <label
                          key={m.id}
                          style={{
                            display: "flex",
                            alignItems: "center",
                            gap: 10,
                            padding: "8px 10px",
                            borderRadius: 6,
                            cursor: "pointer",
                            background: isSelected ? "rgba(var(--rgb-ov), 0.05)" : "transparent",
                            transition: "background 100ms ease",
                          }}
                        >
                          <input
                            type="checkbox"
                            checked={isSelected}
                            onChange={() => toggleMember(m.id)}
                            style={{ cursor: "pointer", accentColor: "var(--c-ffffff)" }}
                          />
                          <div style={{ display: "flex", flexDirection: "column", flex: 1, minWidth: 0 }}>
                            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                              <span style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>
                                {m.full_name}
                              </span>
                              <span style={{ fontFamily: "monospace", fontSize: 11, color: "var(--c-94a3b8)" }}>
                                #{m.id}
                              </span>
                            </div>
                            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                              <span style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>{m.phone_number}</span>
                              <span style={{ fontSize: 11, color: "var(--c-64748b)" }}>{m.service_name || "—"}</span>
                            </div>
                          </div>
                        </label>
                      );
                    })
                  )}
                </div>
              </div>

              {/* Right Column: Message Input & Send Button */}
              <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                <label style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)" }}>
                  SMS Content
                </label>

                <span style={{ fontSize: 11, color: "var(--c-94a3b8)" }}>
                  Write {"{name}"} to put each member's name in their message.
                </span>
                <textarea
                  className="input"
                  placeholder="Hi {name}, ..."
                  rows={8}
                  value={memberMessage}
                  onChange={(e) => setMemberMessage(e.target.value)}
                  style={{
                    background: "var(--c-0c0c0e)",
                    borderColor: "var(--c-27272e)",
                    lineHeight: 1.5,
                    resize: "none",
                    height: 280,
                  }}
                />
                <SmsLengthHint text={memberMessage.replace(/\{name\}/g, longestSelectedName)} />

                <button
                  className="button"
                  disabled={sendByMembersSending || selectedMemberIds.size === 0 || !memberMessage.trim()}
                  onClick={async () => {
                    setError(null);
                    setSendByMembersSending(true);
                    try {
                      const ids = Array.from(selectedMemberIds);
                      const members = memberListForPick.filter((m) => ids.includes(m.id));
                      const recipients = members.map((m) => ({
                        phone: m.phone_number,
                        message: memberMessage.trim().replace(/\{name\}/g, m.full_name.trim()),
                        member_id: m.id,
                      }));
                      const result = await smsSendPersonalized(recipients);
                      if (result.failed === 0) {
                        setSelectedMemberIds(new Set());
                        setMemberMessage("");
                        showSuccess(batchSummary(result));
                      } else {
                        setError(batchSummary(result));
                      }
                    } catch (e) {
                      setError(getErrorMessage(e, "Send failed"));
                    } finally {
                      setSendByMembersSending(false);
                    }
                  }}
                  style={{ width: "100%", padding: "11px 16px", fontSize: 13 }}
                >
                  {sendByMembersSending
                    ? "Dispatching SMS..."
                    : `Send SMS to ${selectedMemberIds.size} Selected Member${selectedMemberIds.size !== 1 ? "s" : ""}`}
                </button>
              </div>
            </div>
          )}

          {/* Mode 2: Single Number Send */}
          {sendSubMode === "single" && (
            <div style={{ maxWidth: 540, display: "flex", flexDirection: "column", gap: 16 }}>
              <div>
                <label style={{ display: "block", fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)", marginBottom: 6 }}>
                  Recipient Phone Number
                </label>
                <input
                  className="input"
                  placeholder="e.g. 251911234567 or 0911234567"
                  value={singlePhone}
                  onChange={(e) => setSinglePhone(e.target.value)}
                  style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                />
                <span style={{ fontSize: 11, color: "var(--c-94a3b8)", display: "block", marginTop: 4 }}>
                  Ethio Telecom numbers only, as 09… or 2519…
                </span>
              </div>

              <div>
                <label style={{ display: "block", fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)", marginBottom: 6 }}>
                  Message Content
                </label>
                <textarea
                  className="input"
                  placeholder="Write message to send..."
                  rows={5}
                  value={singleMessage}
                  onChange={(e) => setSingleMessage(e.target.value)}
                  style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", resize: "none" }}
                />
                <SmsLengthHint text={singleMessage} style={{ marginTop: 6 }} />
              </div>

              <button
                className="button"
                disabled={singleSending || !singlePhone.trim() || !singleMessage.trim()}
                onClick={async () => {
                  setError(null);
                  setSingleSending(true);
                  try {
                    await smsSendSingle(singlePhone.trim(), singleMessage.trim());
                    setSinglePhone("");
                    setSingleMessage("");
                    showSuccess("Message sent. Its delivery shows in History.");
                  } catch (e) {
                    setError(getErrorMessage(e, "Single send failed"));
                  } finally {
                    setSingleSending(false);
                  }
                }}
                style={{ width: "100%", padding: "10px 16px", fontSize: 13 }}
              >
                {singleSending ? "Sending..." : "Send Single SMS"}
              </button>
            </div>
          )}

          {/* Mode 3: Bulk Custom Numbers */}
          {sendSubMode === "bulk" && (
            <div style={{ maxWidth: 580, display: "flex", flexDirection: "column", gap: 16 }}>
              <div>
                <label style={{ display: "block", fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)", marginBottom: 6 }}>
                  Phone Numbers List
                </label>
                <textarea
                  className="input"
                  placeholder="Paste phone numbers separated by comma or new lines (e.g. 251911234567, 251922345678)"
                  rows={4}
                  value={bulkPhones}
                  onChange={(e) => setBulkPhones(e.target.value)}
                  style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", resize: "none" }}
                />
                <span style={{ fontSize: 11, color: "var(--c-94a3b8)", display: "block", marginTop: 4 }}>
                  Ethio Telecom numbers only (09… or 2519…); Safaricom numbers (07…) are skipped.
                </span>
              </div>

              <div>
                <label style={{ display: "block", fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)", marginBottom: 6 }}>
                  Message Content
                </label>
                <textarea
                  className="input"
                  placeholder="Message to broadcast to all numbers..."
                  rows={4}
                  value={bulkMessage}
                  onChange={(e) => setBulkMessage(e.target.value)}
                  style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", resize: "none" }}
                />
                <SmsLengthHint text={bulkMessage} style={{ marginTop: 6 }} />
              </div>

              <button
                className="button"
                disabled={
                  bulkSending ||
                  !bulkMessage.trim() ||
                  !bulkPhones.split(/[\n,]+/).map((s) => s.trim()).filter(Boolean).length
                }
                onClick={async () => {
                  setError(null);
                  setBulkSending(true);
                  try {
                    const phones = bulkPhones.split(/[\n,]+/).map((s) => s.trim()).filter(Boolean);
                    const result = await smsSendBulk(phones, bulkMessage.trim());
                    if (result.failed === 0) {
                      setBulkPhones("");
                      setBulkMessage("");
                      showSuccess(batchSummary(result));
                    } else {
                      setError(batchSummary(result));
                    }
                  } catch (e) {
                    setError(getErrorMessage(e, "Bulk send failed"));
                  } finally {
                    setBulkSending(false);
                  }
                }}
                style={{ width: "100%", padding: "10px 16px", fontSize: 13 }}
              >
                {bulkSending ? "Sending Bulk SMS..." : "Send Bulk SMS"}
              </button>
            </div>
          )}
        </div>
      )}

      {/* TAB 2: RENEWAL REMINDERS */}
      {activeTab === "renewal" && (
        <div
          style={{
            background: "var(--c-141417)",
            borderRadius: 10,
            padding: "20px 24px",
            border: "1px solid var(--c-27272e)",
            boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
            width: "100%",
            boxSizing: "border-box",
          }}
        >
          {/* Header Controls */}
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              flexWrap: "wrap",
              gap: 12,
              marginBottom: 18,
            }}
          >
            <div>
              <h4 style={{ margin: 0, fontSize: 16, fontWeight: 600, color: "var(--c-ffffff)" }}>
                Renewal Candidates
              </h4>
              <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)" }}>
                Members whose subscriptions are expiring soon based on configured reminder thresholds.
              </p>
            </div>

            <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
              <input
                className="input"
                placeholder="Search candidates..."
                value={candidateSearch}
                onChange={(e) => setCandidateSearch(e.target.value)}
                style={{ width: 180, background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", fontSize: 13 }}
              />
              <button
                className="button ghost"
                onClick={loadCandidates}
                disabled={candidatesLoading}
                style={{ fontSize: 13, padding: "7px 14px" }}
              >
                {candidatesLoading ? "Refreshing..." : "Refresh"}
              </button>
            </div>
          </div>

          {/* Candidates Table */}
          {candidatesLoading ? (
            <div style={{ textAlign: "center", padding: "48px 20px", color: "var(--c-94a3b8)", fontSize: 14 }}>
              Loading renewal candidates...
            </div>
          ) : filteredCandidates.length === 0 ? (
            <div style={{ textAlign: "center", padding: "48px 20px", color: "var(--c-94a3b8)", fontSize: 14 }}>
              No renewal candidates found for the current reminder window.
            </div>
          ) : (
            <div style={{ width: "100%", overflowX: "auto" }}>
              <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left" }}>
                <thead>
                  <tr
                    style={{
                      background: "var(--c-0e0e11)",
                      borderBottom: "1px solid var(--c-27272e)",
                      color: "var(--c-94a3b8)",
                      fontSize: 12,
                      textTransform: "uppercase",
                      letterSpacing: "0.05em",
                    }}
                  >
                    <th style={{ padding: "12px 16px", width: "5%", minWidth: 40 }}>
                      <input
                        type="checkbox"
                        checked={selectedCandidateIds.size === filteredCandidates.length && filteredCandidates.length > 0}
                        onChange={() => {
                          if (selectedCandidateIds.size === filteredCandidates.length) {
                            setSelectedCandidateIds(new Set());
                          } else {
                            setSelectedCandidateIds(new Set(filteredCandidates.map((c) => c.id)));
                          }
                        }}
                        style={{ cursor: "pointer", accentColor: "var(--c-ffffff)" }}
                      />
                    </th>
                    <th style={{ padding: "12px 16px", width: "35%", minWidth: 160 }}>Member Name</th>
                    <th style={{ padding: "12px 16px", width: "22%", minWidth: 130 }}>Phone</th>
                    <th style={{ padding: "12px 16px", width: "20%", minWidth: 130 }}>Expiry Date</th>
                    <th style={{ padding: "12px 16px", width: "18%", minWidth: 110 }}>Status Tag</th>
                  </tr>
                </thead>
                <tbody>
                  {filteredCandidates.map((c) => {
                    const isChecked = selectedCandidateIds.has(c.id);
                    const tagColor =
                      c.remaining_days <= 1
                        ? "var(--c-f87171)"
                        : c.remaining_days <= 5
                        ? "var(--c-fbbf24)"
                        : "var(--c-94a3b8)";

                    return (
                      <tr
                        key={c.id}
                        style={{
                          borderBottom: "1px solid var(--c-222228)",
                          background: isChecked ? "rgba(var(--rgb-ov), 0.03)" : "transparent",
                          transition: "background 100ms ease",
                        }}
                      >
                        <td style={{ padding: "12px 16px" }}>
                          <input
                            type="checkbox"
                            checked={isChecked}
                            onChange={() => toggleCandidate(c.id)}
                            style={{ cursor: "pointer", accentColor: "var(--c-ffffff)" }}
                          />
                        </td>
                        <td style={{ padding: "12px 16px", fontWeight: 600, color: "var(--c-ffffff)", fontSize: 13.5 }}>
                          {c.full_name}
                        </td>
                        <td style={{ padding: "12px 16px", color: "var(--c-cbd5e1)", fontSize: 13, fontFamily: "monospace" }}>
                          {c.phone_number}
                        </td>
                        <td style={{ padding: "12px 16px", color: "var(--c-94a3b8)", fontSize: 13 }}>
                          {formatDate(c.subscription_end_date, calendar)}
                        </td>
                        <td style={{ padding: "12px 16px", fontSize: 12, fontWeight: 600, color: tagColor }}>
                          {c.remaining_days <= 0
                            ? "Expired"
                            : `${c.remaining_days} Day${c.remaining_days !== 1 ? "s" : ""} Left`}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>

              {/* Action Bar */}
              <div
                style={{
                  marginTop: 18,
                  paddingTop: 16,
                  borderTop: "1px solid var(--c-222228)",
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                }}
              >
                <span style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>
                  {selectedCandidateIds.size} of {filteredCandidates.length} candidate(s) selected
                </span>
                <button
                  className="button"
                  disabled={renewalSending || selectedCandidateIds.size === 0}
                  onClick={async () => {
                    setError(null);
                    setRenewalSending(true);
                    try {
                      const result = await smsSendRenewalToMembers(Array.from(selectedCandidateIds));
                      showSuccess(
                        `Renewal SMS sent: ${result.success} succeeded, ${result.failed} failed.`
                      );
                      loadCandidates();
                    } catch (e) {
                      setError(getErrorMessage(e, "Renewal reminders send failed"));
                    } finally {
                      setRenewalSending(false);
                    }
                  }}
                  style={{ padding: "9px 20px", fontSize: 13 }}
                >
                  {renewalSending
                    ? "Dispatching Reminders..."
                    : `Send Renewal SMS to ${selectedCandidateIds.size} Selected`}
                </button>
              </div>
            </div>
          )}
        </div>
      )}

      {activeTab === "outreach" && <SmsOutreachTab />}

      {activeTab === "prospects" && <SmsProspectsTab />}

      {/* TAB 3: SMS HISTORY */}
      {activeTab === "history" && (
        <div
          style={{
            background: "var(--c-141417)",
            borderRadius: 10,
            padding: "20px 24px",
            border: "1px solid var(--c-27272e)",
            boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
            width: "100%",
            boxSizing: "border-box",
          }}
        >
          {/* Controls */}
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              flexWrap: "wrap",
              gap: 12,
              marginBottom: 18,
            }}
          >
            <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
              <label style={{ fontSize: 13, fontWeight: 600, color: "var(--c-94a3b8)" }}>
                Window:
              </label>
              <select
                className="select"
                value={historyDays}
                onChange={(e) => {
                  setHistoryDays(Number(e.target.value));
                  setHistoryPage(0);
                }}
                style={{ width: 130, fontSize: 13 }}
              >
                <option value={7}>Last 7 days</option>
                <option value={30}>Last 30 days</option>
                <option value={90}>Last 90 days</option>
              </select>
            </div>

            <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
              <input
                className="input"
                placeholder="Search history..."
                value={historySearch}
                onChange={(e) => setHistorySearch(e.target.value)}
                style={{ width: 200, background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)", fontSize: 13 }}
              />
              <button
                className="button ghost"
                onClick={loadHistory}
                disabled={historyLoading}
                style={{ fontSize: 13, padding: "7px 14px" }}
              >
                {historyLoading ? "Loading..." : "Refresh"}
              </button>
            </div>
          </div>

          {/* History Table */}
          {historyLoading ? (
            <div style={{ textAlign: "center", padding: "48px 20px", color: "var(--c-94a3b8)", fontSize: 14 }}>
              Loading SMS history records...
            </div>
          ) : filteredHistory.length === 0 ? (
            <div style={{ textAlign: "center", padding: "48px 20px", color: "var(--c-94a3b8)", fontSize: 14 }}>
              No SMS history logs recorded in the selected period.
            </div>
          ) : (
            <div style={{ width: "100%", overflowX: "auto" }}>
              <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left" }}>
                <thead>
                  <tr
                    style={{
                      background: "var(--c-0e0e11)",
                      borderBottom: "1px solid var(--c-27272e)",
                      color: "var(--c-94a3b8)",
                      fontSize: 12,
                      textTransform: "uppercase",
                      letterSpacing: "0.05em",
                    }}
                  >
                    <th style={{ padding: "12px 16px", width: "18%", minWidth: 140 }}>Date</th>
                    <th style={{ padding: "12px 16px", width: "18%", minWidth: 130 }}>Recipient</th>
                    <th style={{ padding: "12px 16px", width: "52%", minWidth: 200 }}>Message Content</th>
                    <th style={{ padding: "12px 16px", width: "12%", minWidth: 90 }}>Status</th>
                  </tr>
                </thead>
                <tbody>
                  {filteredHistory.map((h) => {
                    const statusLower = (h.status || "").toLowerCase();
                    const statusColor =
                      statusLower.includes("sent") || statusLower.includes("deliver") || statusLower.includes("success")
                        ? "var(--c-4ade80)"
                        : statusLower.includes("fail") || statusLower.includes("error")
                        ? "var(--c-f87171)"
                        : "var(--c-fbbf24)";

                    return (
                      <tr
                        key={h.id}
                        style={{
                          borderBottom: "1px solid var(--c-222228)",
                          transition: "background 100ms ease",
                        }}
                      >
                        <td style={{ padding: "12px 16px", color: "var(--c-cbd5e1)", fontSize: 13 }}>
                          {formatDate(h.created_at, calendar)}
                        </td>
                        <td style={{ padding: "12px 16px", color: "var(--c-ffffff)", fontSize: 13, fontFamily: "monospace" }}>
                          {h.phone_number}
                          {h.potential_customer_id != null && (
                            <div style={{ fontFamily: "inherit", fontSize: 11, color: "var(--c-a78bfa)", marginTop: 2 }}>Prospect</div>
                          )}
                        </td>
                        <td style={{ padding: "12px 16px", color: "var(--c-94a3b8)", fontSize: 13, lineHeight: 1.4 }}>
                          {h.message}
                        </td>
                        <td style={{ padding: "12px 16px", fontSize: 12, fontWeight: 600, color: statusColor, textTransform: "capitalize" }}>
                          {h.status}
                          {h.error_message && (
                            <div style={{ fontWeight: 400, fontSize: 11.5, color: "var(--c-fca5a5)", textTransform: "none", marginTop: 2 }}>
                              {h.error_message}
                            </div>
                          )}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>

              {/* Pagination */}
              <div
                style={{
                  marginTop: 18,
                  paddingTop: 16,
                  borderTop: "1px solid var(--c-222228)",
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                }}
              >
                <span style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>
                  Page {historyPage + 1} of {Math.max(1, Math.ceil(historyTotal / historyLimit))} ({historyTotal} total)
                </span>
                <div style={{ display: "flex", gap: 8 }}>
                  <button
                    className="button ghost"
                    disabled={historyPage === 0}
                    onClick={() => setHistoryPage((p) => Math.max(0, p - 1))}
                    style={{ fontSize: 12, padding: "5px 12px" }}
                  >
                    Previous
                  </button>
                  <button
                    className="button ghost"
                    disabled={(historyPage + 1) * historyLimit >= historyTotal}
                    onClick={() => setHistoryPage((p) => p + 1)}
                    style={{ fontSize: 12, padding: "5px 12px" }}
                  >
                    Next
                  </button>
                </div>
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
}


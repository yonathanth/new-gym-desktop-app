import { useEffect, useState, useMemo } from "react";
import {
  notificationList,
  notificationDelete,
  notificationMarkRead,
  notificationMarkAllRead,
  type NotificationDto,
} from "../api/tauri";
import { formatDate } from "../utils/date";
import { useCalendar } from "../CalendarContext";

type FilterTab = "unread" | "read" | "all";

export default function NotificationsPage() {
  const [items, setItems] = useState<NotificationDto[]>([]);
  const [loading, setLoading] = useState(false);
  const [activeFilter, setActiveFilter] = useState<FilterTab>("unread");
  const [error, setError] = useState<string | null>(null);
  const [toastMessage, setToastMessage] = useState<string | null>(null);
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);

  const showToast = (msg: string) => {
    setToastMessage(msg);
    setTimeout(() => setToastMessage((prev) => (prev === msg ? null : prev)), 3500);
  };

  async function load() {
    setLoading(true);
    setError(null);
    try {
      const filterUnread =
        activeFilter === "all"
          ? undefined
          : activeFilter === "unread"
          ? true
          : false;
      const list = await notificationList({ unread: filterUnread });
      setItems(list);
    } catch (e: any) {
      setError(e?.message || "Failed to load notifications");
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeFilter]);

  async function onMarkRead(id: number, read: boolean) {
    try {
      await notificationMarkRead(id, read);
      showToast(read ? "Marked as read" : "Marked as unread");
      load();
    } catch (e: any) {
      setError(e?.message || "Failed to update notification");
    }
  }

  async function onDelete(id: number) {
    try {
      await notificationDelete(id);
      showToast("Notification deleted");
      load();
    } catch (e: any) {
      setError(e?.message || "Failed to delete notification");
    }
  }

  async function onMarkAllRead() {
    try {
      await notificationMarkAllRead();
      showToast("All notifications marked as read");
      load();
    } catch (e: any) {
      setError(e?.message || "Failed to mark all as read");
    }
  }

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 0,
        minHeight: "100%",
        width: "100%",
        maxWidth: "100%",
        minWidth: 0,
        boxSizing: "border-box",
      }}
    >
      {/* Toast Notification */}
      {toastMessage && (
        <div
          style={{
            position: "fixed",
            top: 64,
            right: 28,
            zIndex: 100,
            background: "var(--c-ffffff)",
            color: "var(--c-09090b)",
            padding: "11px 20px",
            borderRadius: 8,
            boxShadow: "0 12px 32px rgba(var(--rgb-shade), calc(0.7 * var(--shade-k)))",
            fontSize: 13,
            fontWeight: 600,
            display: "flex",
            alignItems: "center",
            gap: 10,
          }}
        >
          <span>{toastMessage}</span>
        </div>
      )}

      {/* Main Content Area */}
      <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 18 }}>
        {/* Top Filter & Actions Header */}
        <div
        style={{
          background: "var(--c-141417)",
          borderRadius: 10,
          padding: "16px 20px",
          border: "1px solid var(--c-27272e)",
          boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          flexWrap: "wrap",
          gap: 14,
          width: "100%",
          boxSizing: "border-box",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <span style={{ fontSize: 13, fontWeight: 600, color: "var(--c-cbd5e1)", marginRight: 4 }}>
            Status:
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
            {(["unread", "read", "all"] as FilterTab[]).map((tab) => {
              const isActive = activeFilter === tab;
              const label =
                tab === "unread" ? "Unread" : tab === "read" ? "Read" : "All";
              return (
                <button
                  key={tab}
                  className={`button ${isActive ? "" : "ghost"}`}
                  onClick={() => setActiveFilter(tab)}
                  style={{
                    fontSize: 13,
                    padding: "6px 14px",
                    borderRadius: 6,
                    fontWeight: isActive ? 600 : 500,
                  }}
                >
                  {label}
                </button>
              );
            })}
          </div>
        </div>

        <button
          className="button ghost"
          onClick={onMarkAllRead}
          disabled={items.length === 0 || loading}
          style={{
            fontSize: 13,
            padding: "8px 16px",
            display: "flex",
            alignItems: "center",
            gap: 8,
          }}
        >
          <CheckIcon />
          <span>Mark all as read</span>
        </button>
      </div>

      {/* Error alert banner */}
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
            style={{
              background: "transparent",
              border: "none",
              color: "var(--c-fca5a5)",
              cursor: "pointer",
              fontWeight: 600,
            }}
          >
            Dismiss
          </button>
        </div>
      )}

      {/* Notifications Table (Only 3 Columns: Message, Date, Actions) */}
      <div
        style={{
          background: "var(--c-141417)",
          borderRadius: 10,
          border: "1px solid var(--c-27272e)",
          boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
          overflow: "hidden",
          width: "100%",
          boxSizing: "border-box",
        }}
      >
        {loading ? (
          <div style={{ textAlign: "center", padding: "48px 20px", color: "var(--c-94a3b8)", fontSize: 14 }}>
            Loading notifications...
          </div>
        ) : items.length === 0 ? (
          <div style={{ textAlign: "center", padding: "54px 20px", color: "var(--c-94a3b8)", fontSize: 14 }}>
            No {activeFilter === "unread" ? "unread" : activeFilter === "read" ? "read" : ""} notifications found.
          </div>
        ) : (
          <div style={{ width: "100%", overflowX: "auto" }}>
            <table
              style={{
                width: "100%",
                borderCollapse: "collapse",
                textAlign: "left",
              }}
            >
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
                  <th style={{ padding: "14px 20px" }}>Message</th>
                  <th style={{ padding: "14px 18px", width: 160, whiteSpace: "nowrap" }}>Date</th>
                  <th style={{ padding: "14px 20px", width: 110, textAlign: "right", whiteSpace: "nowrap" }}>Actions</th>
                </tr>
              </thead>
              <tbody>
                {items.map((n) => {
                  const details = parseNotificationDetails(n.title, n.message, n.type);
                  const isUnread = !n.read;

                  return (
                    <tr
                      key={n.id}
                      style={{
                        borderBottom: "1px solid var(--c-222228)",
                        background: isUnread ? "rgba(var(--rgb-ov), 0.02)" : "transparent",
                        transition: "background 120ms ease",
                      }}
                    >
                      {/* 1. MESSAGE COLUMN (Clean, Structured Member Name, ID & Message Text) */}
                      <td style={{ padding: "16px 20px", verticalAlign: "middle" }}>
                        <div style={{ display: "flex", alignItems: "flex-start", gap: 12 }}>
                          {/* Unread Indicator Dot */}
                          <div style={{ paddingTop: 5 }}>
                            <span
                              style={{
                                display: "inline-block",
                                width: 7,
                                height: 7,
                                borderRadius: "50%",
                                background: isUnread ? "var(--c-ffffff)" : "transparent",
                                border: isUnread ? "none" : "1px solid var(--c-3f3f4c)",
                                boxShadow: isUnread ? "0 0 6px rgba(var(--rgb-ov), 0.6)" : "none",
                              }}
                              title={isUnread ? "Unread" : "Read"}
                            />
                          </div>

                          <div style={{ flex: 1, minWidth: 0 }}>
                            {/* Member Name + ID + Tag (No Box, Just colored text) */}
                            <div
                              style={{
                                display: "flex",
                                alignItems: "center",
                                gap: 8,
                                flexWrap: "wrap",
                                marginBottom: 3,
                              }}
                            >
                              <span style={{ fontWeight: 600, fontSize: 14, color: "var(--c-ffffff)" }}>
                                {details.memberName}
                              </span>

                              {details.memberId && details.memberName !== `Member #${details.memberId}` && (
                                <span
                                  style={{
                                    fontFamily: "monospace",
                                    color: "var(--c-94a3b8)",
                                    fontSize: 13,
                                    fontWeight: 500,
                                  }}
                                >
                                  #{details.memberId}
                                </span>
                              )}

                              {details.typeLabel && (
                                <>
                                  <span style={{ color: "var(--c-4b4b58)", fontSize: 11 }}>•</span>
                                  <span
                                    style={{
                                      color: details.tagColor,
                                      fontSize: 12,
                                      fontWeight: 600,
                                      background: "transparent",
                                      border: "none",
                                      padding: 0,
                                    }}
                                  >
                                    {details.typeLabel}
                                  </span>
                                </>
                              )}
                            </div>

                            {/* Message Content Description */}
                            <div
                              style={{
                                color: isUnread ? "var(--c-cbd5e1)" : "var(--c-94a3b8)",
                                fontSize: 13,
                                lineHeight: 1.45,
                              }}
                            >
                              {details.formattedMessage}
                            </div>
                          </div>
                        </div>
                      </td>

                      {/* 2. DATE COLUMN */}
                      <td
                        style={{
                          padding: "16px 18px",
                          color: "var(--c-cbd5e1)",
                          fontSize: 13,
                          verticalAlign: "middle",
                          whiteSpace: "nowrap",
                        }}
                      >
                        {formatDate(n.created_at, calendar)}
                      </td>

                      {/* 3. ACTIONS COLUMN */}
                      <td
                        style={{
                          padding: "16px 20px",
                          verticalAlign: "middle",
                          textAlign: "right",
                          whiteSpace: "nowrap",
                        }}
                      >
                        <div style={{ display: "flex", gap: 6, justifyContent: "flex-end" }}>
                          <button
                            className="button ghost"
                            title={n.read ? "Mark as unread" : "Mark as read"}
                            onClick={() => onMarkRead(n.id, !n.read)}
                            style={{
                              width: 34,
                              height: 34,
                              padding: 0,
                              display: "inline-flex",
                              alignItems: "center",
                              justifyContent: "center",
                              borderRadius: 6,
                              color: n.read ? "var(--c-94a3b8)" : "var(--c-ffffff)",
                              borderColor: n.read ? "var(--c-27272e)" : "rgba(var(--rgb-ov), 0.3)",
                            }}
                          >
                            <CheckIcon />
                          </button>

                          <button
                            className="button ghost"
                            title="Delete notification"
                            onClick={() => onDelete(n.id)}
                            style={{
                              width: 34,
                              height: 34,
                              padding: 0,
                              display: "inline-flex",
                              alignItems: "center",
                              justifyContent: "center",
                              borderRadius: 6,
                              color: "var(--c-f87171)",
                              borderColor: "rgba(var(--rgb-red), 0.25)",
                            }}
                          >
                            <TrashIcon />
                          </button>
                        </div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </div>
      </div>

      {/* Subtle Company Branding Footer */}
      <div
        style={{
          marginTop: 36,
          paddingTop: 18,
          borderTop: "1px solid var(--c-1f1f26)",
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          color: "var(--c-64748b)",
          fontSize: 12,
        }}
      >
        <span style={{ fontWeight: 600, color: "var(--c-cbd5e1)", letterSpacing: "0.04em" }}>
          SHALOPS DIGITALS
        </span>
        <span style={{ fontFamily: "monospace", color: "var(--c-94a3b8)" }}>
          0993971420 | 0909205909
        </span>
      </div>
    </div>
  );
}

function formatName(name: string): string {
  if (!name) return "";
  return name
    .trim()
    .split(/\s+/)
    .map((word) => word.charAt(0).toUpperCase() + word.slice(1).toLowerCase())
    .join(" ");
}

function parseNotificationDetails(title: string, message: string, type: string) {
  let memberName = "";
  let memberId = "";

  const cleanTitle = (title || "").trim();
  const cleanMsg = (message || "").trim();

  // 1. Check for Pattern: "Member <name> (#<id>)..." or "<name> (#<id>)"
  const idInParenMatch =
    cleanTitle.match(/\(#?\s*(\d+)\s*\)/) || cleanMsg.match(/\(#?\s*(\d+)\s*\)/);

  if (idInParenMatch) {
    memberId = idInParenMatch[1];
    // Extract full name before the (#id)
    const beforeParen = cleanTitle.split(/\(#?\s*\d+\s*\)/)[0] || cleanMsg.split(/\(#?\s*\d+\s*\)/)[0];
    const rawName = beforeParen
      .replace(/^Member\s+/i, "")
      .replace(/^Subscription for\s+/i, "")
      .replace(/[-:]+$/, "")
      .trim();

    if (rawName) {
      memberName = formatName(rawName);
    }
  }

  // 2. Check for Pattern: "Member <id> became inactive" or "Member <id> unfrozen" (where only ID is in title)
  if (!memberId) {
    const memberNumMatch = cleanTitle.match(/^Member\s+(\d+)\b/i);
    if (memberNumMatch) {
      memberId = memberNumMatch[1];
      memberName = `Member #${memberId}`;
    }
  }

  // 3. Check for Pattern: "Member <name> became inactive" or "Member <name> unfrozen" (without parenthesized ID)
  if (!memberName && !memberId) {
    const nameMatch = cleanTitle.match(
      /^Member\s+([A-Za-z0-9\s'.-]+?)(?:\s+became|\s+unfrozen|\s+expired|\s+-|$)/i
    );
    if (nameMatch) {
      const extracted = nameMatch[1].trim();
      if (/^\d+$/.test(extracted)) {
        memberId = extracted;
        memberName = `Member #${memberId}`;
      } else {
        memberName = formatName(extracted);
      }
    }
  }

  // Fallback to title
  if (!memberName) {
    memberName = cleanTitle || "Notification";
  }

  // Tag Label and Tag Color (Clean unboxed text)
  let typeLabel = "";
  let tagColor = "var(--c-94a3b8)";

  const normalizedType = (type || "").toLowerCase();
  const normalizedTitle = cleanTitle.toLowerCase();

  if (
    normalizedType.includes("5_day") ||
    normalizedType.includes("5 day") ||
    normalizedTitle.includes("5 days")
  ) {
    typeLabel = "5 Days Left";
    tagColor = "var(--c-fbbf24)"; // Bright amber
  } else if (
    normalizedType.includes("1_day") ||
    normalizedType.includes("1 day") ||
    normalizedTitle.includes("1 day")
  ) {
    typeLabel = "1 Day Left";
    tagColor = "var(--c-f87171)"; // Red
  } else if (
    normalizedType.includes("inactive") ||
    normalizedTitle.includes("inactive")
  ) {
    typeLabel = "Inactive";
    tagColor = "var(--c-94a3b8)"; // Slate
  } else if (
    normalizedType.includes("unfreeze") ||
    normalizedType.includes("unfrozen") ||
    normalizedTitle.includes("unfrozen")
  ) {
    typeLabel = "Unfrozen";
    tagColor = "var(--c-4ade80)"; // Green
  } else if (type.trim()) {
    typeLabel = type.replace(/_/g, " ");
    tagColor = "var(--c-cbd5e1)";
  }

  // Refine message description
  let formattedMessage = cleanMsg;
  if (
    cleanMsg.startsWith("A member's subscription will expire in 5 days") ||
    cleanMsg.startsWith("Subscription for")
  ) {
    formattedMessage = "Subscription will expire in 5 days. Consider contacting for renewal.";
  } else if (
    cleanMsg.startsWith("A member's subscription will expire tomorrow")
  ) {
    formattedMessage = "Subscription expires tomorrow. Urgent renewal contact recommended.";
  } else if (
    cleanMsg.startsWith("A member was automatically unfrozen") ||
    cleanMsg.includes("automatically unfrozen")
  ) {
    formattedMessage = "Member was automatically unfrozen and returned to active status.";
  } else if (
    cleanMsg.startsWith("A member's status changed to inactive") ||
    cleanMsg.includes("transitioned to inactive")
  ) {
    formattedMessage = "Member transitioned to inactive status (subscription ended).";
  }

  return {
    memberName,
    memberId,
    typeLabel,
    tagColor,
    formattedMessage,
  };
}

function CheckIcon() {
  return (
    <svg
      width="15"
      height="15"
      viewBox="0 0 24 24"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
    >
      <path
        d="M20 6L9 17L4 12"
        stroke="currentColor"
        strokeWidth="2.2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function TrashIcon() {
  return (
    <svg
      width="15"
      height="15"
      viewBox="0 0 24 24"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
    >
      <path d="M3 6h18" stroke="currentColor" strokeWidth="2" />
      <path d="M8 6V4h8v2" stroke="currentColor" strokeWidth="2" />
      <path d="M6 6l1 14h10l1-14" stroke="currentColor" strokeWidth="2" />
    </svg>
  );
}

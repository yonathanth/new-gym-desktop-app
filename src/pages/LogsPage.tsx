import { useEffect, useState } from "react";
import {
  getRecentLogs,
  getErrorLogs,
  searchLogsByErrorId,
  getLogStats,
  clearOldLogs,
  type LogEntry,
  type LogStatsResponse,
} from "../api/tauri";

export default function LogsPage() {
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [errorLogs, setErrorLogs] = useState<LogEntry[]>([]);
  const [stats, setStats] = useState<LogStatsResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [activeTab, setActiveTab] = useState<"recent" | "errors" | "stats">(
    "recent"
  );
  const [searchErrorId, setSearchErrorId] = useState("");
  const [searchResults, setSearchResults] = useState<LogEntry[]>([]);
  const [logLevelFilter, setLogLevelFilter] = useState<string>("all");

  useEffect(() => {
    loadLogs();
    loadStats();
  }, []);

  const loadLogs = async () => {
    setLoading(true);
    try {
      const [recentResponse, errorResponse] = await Promise.all([
        getRecentLogs({ limit: 100 }),
        getErrorLogs({ limit: 50 }),
      ]);
      setLogs(recentResponse.logs);
      setErrorLogs(errorResponse.logs);
    } catch (e) {
      console.error("Failed to load logs:", e);
    } finally {
      setLoading(false);
    }
  };

  const loadStats = async () => {
    try {
      const statsResponse = await getLogStats();
      setStats(statsResponse);
    } catch (e) {
      console.error("Failed to load log stats:", e);
    }
  };

  const searchByErrorId = async () => {
    if (!searchErrorId.trim()) return;

    try {
      const response = await searchLogsByErrorId(searchErrorId.trim());
      setSearchResults(response.logs);
    } catch (e) {
      console.error("Failed to search logs:", e);
    }
  };

  const clearOldLogsHandler = async () => {
    try {
      const result = await clearOldLogs(30);
      alert(result);
      loadStats();
    } catch (e) {
      console.error("Failed to clear old logs:", e);
      alert("Failed to clear old logs");
    }
  };

  const formatTimestamp = (timestamp: string) => {
    try {
      return new Date(timestamp).toLocaleString();
    } catch {
      return timestamp;
    }
  };

  const getLevelColor = (level: string) => {
    switch (level.toLowerCase()) {
      case "error":
        return "var(--c-dc2626)"; // Red-600 - more vibrant
      case "warn":
        return "var(--c-d97706)"; // Amber-600 - more vibrant
      case "info":
        return "var(--c-2563eb)"; // Blue-600 - more vibrant
      case "debug":
        return "var(--c-6b7280)"; // Gray-500 - better contrast
      default:
        return "var(--c-374151)"; // Gray-700 - better contrast
    }
  };

  const filterLogsByLevel = (logs: LogEntry[], level: string) => {
    if (level === "all") return logs;
    return logs.filter(
      (log) => log.level.toLowerCase() === level.toLowerCase()
    );
  };

  const renderLogEntry = (log: LogEntry, index: number) => (
    <div
      key={`${log.timestamp}-${index}`}
      style={{
        marginBottom: "12px",
        padding: "12px",
        border: "1px solid var(--c-374151)",
        borderRadius: "6px",
        backgroundColor:
          log.level.toLowerCase() === "error" ? "var(--c-450a0a)" : "var(--c-1f2937)",
        boxShadow:
          "0 1px 3px 0 rgba(var(--rgb-shade), calc(0.3 * var(--shade-k))), 0 1px 2px 0 rgba(var(--rgb-shade), calc(0.2 * var(--shade-k)))",
      }}
    >
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          marginBottom: "8px",
        }}
      >
        <div>
          <span
            style={{
              padding: "2px 6px",
              borderRadius: "3px",
              color: "white",
              fontSize: "12px",
              backgroundColor: getLevelColor(log.level),
              marginRight: "8px",
            }}
          >
            {log.level.toUpperCase()}
          </span>
          <span
            style={{ fontWeight: "600", marginRight: "8px", color: "var(--c-f3f4f6)" }}
          >
            {log.component}
          </span>
          <span style={{ color: "var(--c-9ca3af)", marginRight: "8px" }}>
            → {log.operation}
          </span>
          {log.member_id && (
            <span
              style={{
                color: "var(--c-2563eb)",
                fontSize: "12px",
                marginRight: "8px",
                fontWeight: "500",
              }}
            >
              Member: {log.member_id}
            </span>
          )}
          {log.service_id && (
            <span
              style={{
                color: "var(--c-d97706)",
                fontSize: "12px",
                marginRight: "8px",
                fontWeight: "500",
              }}
            >
              Service: {log.service_id}
            </span>
          )}
        </div>
        <span style={{ fontSize: "12px", color: "var(--c-9ca3af)", fontWeight: "500" }}>
          {formatTimestamp(log.timestamp)}
        </span>
      </div>

      <div style={{ marginBottom: "8px", color: "var(--c-d1d5db)", lineHeight: "1.5" }}>
        {log.message}
      </div>

      {log.error_id && (
        <div
          style={{ fontSize: "12px", color: "var(--c-9ca3af)", marginBottom: "4px" }}
        >
          Error ID:{" "}
          <code
            style={{
              backgroundColor: "var(--c-374151)",
              padding: "2px 4px",
              borderRadius: "3px",
              fontFamily: "monospace",
              color: "var(--c-f3f4f6)",
            }}
          >
            {log.error_id}
          </code>
        </div>
      )}

      {log.error_type && (
        <div
          style={{ fontSize: "12px", color: "var(--c-9ca3af)", marginBottom: "4px" }}
        >
          Type:{" "}
          <span style={{ fontWeight: "600", color: "var(--c-f3f4f6)" }}>
            {log.error_type}
          </span>
        </div>
      )}

      {log.additional_data && log.additional_data !== null && (
        <details style={{ fontSize: "12px", color: "var(--c-9ca3af)" }}>
          <summary
            style={{ cursor: "pointer", fontWeight: "500", color: "var(--c-d1d5db)" }}
          >
            Additional Data
          </summary>
          <pre
            style={{
              margin: "4px 0",
              padding: "8px",
              backgroundColor: "var(--c-111827)",
              borderRadius: "4px",
              overflow: "auto",
              border: "1px solid var(--c-374151)",
              fontSize: "11px",
              lineHeight: "1.4",
              color: "var(--c-e5e7eb)",
            }}
          >
            {JSON.stringify(log.additional_data, null, 2)}
          </pre>
        </details>
      )}
    </div>
  );

  return (
    <div className="panel">
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          marginBottom: "16px",
        }}
      >
        <h2 style={{ margin: 0 }}>System Logs</h2>
        <div style={{ display: "flex", gap: "8px" }}>
          <button className="button ghost" onClick={loadLogs}>
            Refresh
          </button>
          <button className="button danger" onClick={clearOldLogsHandler}>
            Clear Old Logs (30 days)
          </button>
          <button
            className="button danger"
            onClick={() => {
              if (
                confirm("This will clear ALL logs older than 7 days. Continue?")
              ) {
                clearOldLogs(7);
              }
            }}
            style={{ backgroundColor: "var(--c-dc2626)" }}
          >
            Clear Old Logs (7 days)
          </button>
        </div>
      </div>

      {/* Tab Navigation */}
      <div
        style={{
          display: "flex",
          gap: "8px",
          marginBottom: "16px",
          borderBottom: "1px solid var(--c-374151)",
        }}
      >
        <button
          className={`button ${activeTab === "recent" ? "" : "ghost"}`}
          onClick={() => setActiveTab("recent")}
        >
          Recent Logs ({logs.length})
        </button>
        <button
          className={`button ${activeTab === "errors" ? "" : "ghost"}`}
          onClick={() => setActiveTab("errors")}
        >
          Error Logs ({errorLogs.length})
        </button>
        <button
          className={`button ${activeTab === "stats" ? "" : "ghost"}`}
          onClick={() => setActiveTab("stats")}
        >
          Statistics
        </button>
      </div>

      {loading ? (
        <div>Loading logs...</div>
      ) : (
        <>
          {/* Filters */}
          {activeTab !== "stats" && (
            <div
              className="search-card"
              style={{
                marginBottom: "16px",
                padding: "12px",
                borderRadius: "6px",
                backgroundColor: "var(--c-1f2937)",
                border: "1px solid var(--c-374151)",
              }}
            >
              <div
                style={{
                  display: "flex",
                  gap: "12px",
                  alignItems: "center",
                  flexWrap: "wrap",
                }}
              >
                <div
                  style={{ display: "flex", gap: "8px", alignItems: "center" }}
                >
                  <label
                    style={{
                      fontSize: "14px",
                      fontWeight: "600",
                      color: "var(--c-f3f4f6)",
                    }}
                  >
                    Log Level:
                  </label>
                  <select
                    value={logLevelFilter}
                    onChange={(e) => setLogLevelFilter(e.target.value)}
                    style={{
                      padding: "6px 10px",
                      border: "1px solid var(--c-374151)",
                      borderRadius: "6px",
                      fontSize: "14px",
                      backgroundColor: "var(--c-1f2937)",
                      color: "var(--c-f3f4f6)",
                    }}
                  >
                    <option value="all">All Levels</option>
                    <option value="error">Error Only</option>
                    <option value="warn">Warning & Above</option>
                    <option value="info">Info & Above</option>
                    <option value="debug">Debug & Above</option>
                  </select>
                </div>

                <div
                  style={{
                    display: "flex",
                    gap: "8px",
                    alignItems: "center",
                    flex: 1,
                  }}
                >
                  <label
                    style={{
                      fontSize: "14px",
                      fontWeight: "600",
                      color: "var(--c-f3f4f6)",
                    }}
                  >
                    Search by Error ID:
                  </label>
                  <input
                    type="text"
                    value={searchErrorId}
                    onChange={(e) => setSearchErrorId(e.target.value)}
                    placeholder="Enter error ID..."
                    style={{
                      padding: "8px 12px",
                      border: "1px solid var(--c-374151)",
                      borderRadius: "6px",
                      flex: 1,
                      fontSize: "14px",
                      backgroundColor: "var(--c-1f2937)",
                      boxShadow: "0 1px 2px 0 rgba(var(--rgb-shade), calc(0.2 * var(--shade-k)))",
                      color: "var(--c-f3f4f6)",
                    }}
                  />
                  <button className="button" onClick={searchByErrorId}>
                    Search
                  </button>
                </div>
              </div>
              {searchResults.length > 0 && (
                <div style={{ marginTop: "12px" }}>
                  <strong style={{ color: "var(--c-f3f4f6)" }}>
                    Search Results ({searchResults.length}):
                  </strong>
                  <div
                    style={{
                      maxHeight: "300px",
                      overflowY: "auto",
                      marginTop: "8px",
                    }}
                  >
                    {searchResults.map(renderLogEntry)}
                  </div>
                </div>
              )}
            </div>
          )}

          {/* Tab Content */}
          {activeTab === "recent" && (
            <div>
              <h3>
                Recent Logs ({filterLogsByLevel(logs, logLevelFilter).length})
              </h3>
              <div style={{ maxHeight: "600px", overflowY: "auto" }}>
                {filterLogsByLevel(logs, logLevelFilter).map(renderLogEntry)}
              </div>
            </div>
          )}

          {activeTab === "errors" && (
            <div>
              <h3>
                Error Logs (
                {filterLogsByLevel(errorLogs, logLevelFilter).length})
              </h3>
              <div style={{ maxHeight: "600px", overflowY: "auto" }}>
                {filterLogsByLevel(errorLogs, logLevelFilter).map(
                  renderLogEntry
                )}
              </div>
            </div>
          )}

          {activeTab === "stats" && stats && (
            <div>
              <h3>Log Statistics</h3>
              <div
                style={{
                  display: "grid",
                  gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))",
                  gap: "16px",
                  marginBottom: "24px",
                }}
              >
                <div className="card">
                  <h4>Total Logs</h4>
                  <div
                    style={{
                      fontSize: "24px",
                      fontWeight: "bold",
                      color: "var(--c-3498db)",
                    }}
                  >
                    {stats.total_logs}
                  </div>
                </div>
                <div className="card">
                  <h4>Error Logs</h4>
                  <div
                    style={{
                      fontSize: "24px",
                      fontWeight: "bold",
                      color: "var(--c-e74c3c)",
                    }}
                  >
                    {stats.error_logs}
                  </div>
                </div>
                <div className="card">
                  <h4>Log Directory</h4>
                  <div style={{ fontSize: "12px", wordBreak: "break-all" }}>
                    {stats.log_directory}
                  </div>
                </div>
              </div>

              {/* Comprehensive Logging Info */}
              <div
                style={{
                  backgroundColor: "var(--c-eff6ff)",
                  border: "1px solid var(--c-3b82f6)",
                  borderRadius: "6px",
                  padding: "12px",
                  marginBottom: "16px",
                }}
              >
                <h4 style={{ color: "var(--c-1e40af)", margin: "0 0 8px 0" }}>
                  Comprehensive Debugging Mode
                </h4>
                <p style={{ color: "var(--c-1e40af)", margin: 0, fontSize: "14px" }}>
                  All log levels (DEBUG, INFO, WARN, ERROR) are being captured
                  to help you catch every issue. Current log count:{" "}
                  <strong>{stats.total_logs.toLocaleString()}</strong>
                </p>
              </div>

              {/* Performance Warning for very high log counts */}
              {stats.total_logs > 50000 && (
                <div
                  style={{
                    backgroundColor: "var(--c-fef3c7)",
                    border: "1px solid var(--c-f59e0b)",
                    borderRadius: "6px",
                    padding: "12px",
                    marginBottom: "16px",
                  }}
                >
                  <h4 style={{ color: "var(--c-92400e)", margin: "0 0 8px 0" }}>
                    High Log Volume
                  </h4>
                  <p style={{ color: "var(--c-92400e)", margin: 0, fontSize: "14px" }}>
                    You have {stats.total_logs.toLocaleString()} logs. Consider
                    clearing old logs to improve performance.
                  </p>
                </div>
              )}

              {stats.recent_errors.length > 0 && (
                <div>
                  <h4>Recent Errors</h4>
                  <div style={{ maxHeight: "400px", overflowY: "auto" }}>
                    {stats.recent_errors.map(renderLogEntry)}
                  </div>
                </div>
              )}
            </div>
          )}
        </>
      )}
    </div>
  );
}

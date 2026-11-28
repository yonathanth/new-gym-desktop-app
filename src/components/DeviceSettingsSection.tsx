import { useCallback, useEffect, useState } from "react";
import {
  deviceConfigGet,
  deviceConfigUpdate,
  deviceTestConnection,
  deviceActivityLog,
  deviceListenerPort,
  deviceHostIp,
  deviceRawCaptureStart,
  deviceRawCaptureStop,
  devicePairingOpen,
  deviceRawCaptureRunning,
  deviceClearQueue,
  deviceSetSyncPaused,
  deviceBlockedSubjects,
  deviceRetrySubject,
  deviceDriftList,
  deviceDriftDismiss,
  deviceReconcile,
  type DeviceConfig,
  type DeviceKind,
  type DeviceTransport,
  type DeviceDriftDto,
  type DeviceLogEntry,
  type DeviceBlockedSubjectDto,
} from "../api/tauri";
import { notifyAccessDeviceChanged } from "../utils/accessDevice";
import Dsf881TerminalsPanel from "./Dsf881TerminalsPanel";

const CARD_STYLE: React.CSSProperties = {
  background: "var(--c-141417)",
  borderRadius: 10,
  padding: "20px 24px",
  border: "1px solid var(--c-27272e)",
  display: "grid",
  gap: 16,
  boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
};

const HINT_STYLE: React.CSSProperties = {
  fontSize: 12,
  color: "var(--c-94a3b8)",
  marginTop: 6,
  lineHeight: 1.5,
};

const DEVICE_KINDS: { value: DeviceKind; label: string; blurb: string }[] = [
  {
    value: "senseface7a",
    label: "ZKTeco SenseFace 7A",
    blurb:
      "Networked face/fingerprint terminal. Matches on the device and drives the magnetic lock itself, so the door keeps working when this computer is off.",
  },
  {
    value: "dsf881",
    label: "Daosafe DS-F881 (one or more terminals)",
    blurb:
      "Networked face/fingerprint terminals. Each matches on the device and drives its own door, and everyone registered is written to every terminal.",
  },
  {
    value: "zk9500",
    label: "ZKTeco ZK9500 (USB reader)",
    blurb:
      "USB fingerprint reader. This computer does the matching, and there is no door relay — attendance only.",
  },
];


function getErrorMessage(e: unknown, fallback: string): string {
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && "message" in e) {
    const m = (e as { message?: unknown }).message;
    if (typeof m === "string" && m) return m;
  }
  return fallback;
}

function formatTimestamp(value: string | null): string | null {
  if (!value) return null;
  const parsed = new Date(value);
  return Number.isNaN(parsed.getTime()) ? value : parsed.toLocaleString();
}

export default function DeviceSettingsSection({
  onShowToast,
}: {
  onShowToast: (msg: string) => void;
}) {
  const [config, setConfig] = useState<DeviceConfig | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [testResult, setTestResult] = useState<string | null>(null);
  const [drift, setDrift] = useState<DeviceDriftDto[]>([]);
  const [activity, setActivity] = useState<DeviceLogEntry[]>([]);
  const [listenerPort, setListenerPort] = useState<number | null>(null);
  const [hostIp, setHostIp] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [capturing, setCapturing] = useState(false);
  const [reconciling, setReconciling] = useState(false);
  const [blocked, setBlocked] = useState<DeviceBlockedSubjectDto[]>([]);
  const [pausing, setPausing] = useState(false);

  // Form state, kept separate from the persisted config so an unsaved edit
  // never looks like a stored setting.
  const [name, setName] = useState("");
  const [kind, setKind] = useState<DeviceKind>("senseface7a");
  const [enabled, setEnabled] = useState(false);
  // Fixed: the app is always the server and the terminal always dials in.
  const transport: DeviceTransport = "push";
  const [ipAddress, setIpAddress] = useState("");
  const [port, setPort] = useState("4370");
  const [serialNumber, setSerialNumber] = useState("");
  const [commKey, setCommKey] = useState("");
  const [pushServerPort, setPushServerPort] = useState("8090");
  const [unlockMs, setUnlockMs] = useState("5000");

  const applyConfig = useCallback((cfg: DeviceConfig) => {
    setConfig(cfg);
    setName(cfg.name);
    setKind(cfg.kind);
    setEnabled(cfg.enabled);
    setIpAddress(cfg.ip_address);
    setPort(String(cfg.port));
    setSerialNumber(cfg.serial_number);
    setCommKey(cfg.comm_key);
    setPushServerPort(String(cfg.push_server_port));
    setUnlockMs(String(cfg.unlock_duration_ms));
  }, []);

  const loadDrift = useCallback(async () => {
    try {
      setDrift(await deviceDriftList());
      setBlocked(await deviceBlockedSubjects());
    } catch {
      /* findings are advisory; a failed fetch must not block the settings screen */
    }
  }, []);

  const loadActivity = useCallback(async () => {
    try {
      const [log, portBound, ip, capture] = await Promise.all([
        deviceActivityLog(150),
        deviceListenerPort(),
        deviceHostIp(),
        deviceRawCaptureRunning(),
      ]);
      setActivity(log);
      setListenerPort(portBound);
      setHostIp(ip);
      setCapturing(capture);
    } catch {
      /* diagnostics only */
    }
  }, []);

  // Commissioning is a back-and-forth with another machine, so this polls rather
  // than waiting for the operator to hit refresh after every change on the device.
  useEffect(() => {
    loadActivity();
    const timer = window.setInterval(loadActivity, 3000);
    return () => window.clearInterval(timer);
  }, [loadActivity]);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const cfg = await deviceConfigGet();
        if (!cancelled) applyConfig(cfg);
      } catch (e: unknown) {
        if (!cancelled) setError(getErrorMessage(e, "Failed to load device settings"));
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();
    loadDrift();
    return () => {
      cancelled = true;
    };
  }, [applyConfig, loadDrift]);

  const persist = useCallback(async (overrides?: { enabled?: boolean }): Promise<DeviceConfig> => {
    const saved = await deviceConfigUpdate({
      name: name.trim(),
      kind,
      enabled: overrides?.enabled ?? enabled,
      transport,
      ipAddress: ipAddress.trim(),
      port: Number(port) || 0,
      serialNumber: serialNumber.trim(),
      commKey: commKey.trim(),
      pushServerPort: Number(pushServerPort) || 0,
      unlockDurationMs: Number(unlockMs) || 0,
    });
    applyConfig(saved);
    return saved;
  }, [
    name,
    kind,
    enabled,
    transport,
    ipAddress,
    port,
    serialNumber,
    commKey,
    pushServerPort,
    unlockMs,
    applyConfig,
  ]);

  const handleSave = async () => {
    const wasDsf881 = config?.kind === "dsf881";
    setSaving(true);
    setError(null);
    setTestResult(null);
    try {
      const saved = await persist();
      // Other open screens branch on which device is active, so tell them rather
      // than leaving the member modal offering the wrong enrollment flow.
      notifyAccessDeviceChanged();
      onShowToast(
        // DS-F881 terminals pick up the switch live; changing the device type still
        // needs a restart, because that decides what starts at launch.
        saved.enabled && !(saved.kind === "dsf881" && wasDsf881)
          ? "Device settings saved — restart the app to apply the change"
          : "Device settings saved"
      );
    } catch (e: unknown) {
      setError(getErrorMessage(e, "Failed to save device settings"));
    } finally {
      setSaving(false);
    }
  };

  const handleTest = async () => {
    setTesting(true);
    setError(null);
    setTestResult(null);
    try {
      // Save first so the probe tests what is on screen, matching the Cloud Sync tab.
      await persist();
      const result = await deviceTestConnection();
      setTestResult(result.message);
      if (result.ok) onShowToast("Device reachable");
    } catch (e: unknown) {
      setError(getErrorMessage(e, "Connection test failed"));
    } finally {
      setTesting(false);
    }
  };

  // DS-F881 terminals start and stop without a restart, so their switch saves at once.
  // Otherwise it is easy to flip it, miss the Save button below the terminal list, and
  // find it off again on return.
  const handleEnabledChange = async (next: boolean) => {
    setEnabled(next);
    if (!(kind === "dsf881" && config?.kind === "dsf881")) return;
    setError(null);
    try {
      await persist({ enabled: next });
      notifyAccessDeviceChanged();
      onShowToast(next ? "Terminals switched on" : "Terminals switched off");
    } catch (e: unknown) {
      setEnabled(!next);
      setError(getErrorMessage(e, "Could not save the setting"));
    }
  };

  if (loading) {
    return <div style={{ color: "var(--c-94a3b8)", fontSize: 13 }}>Loading device settings...</div>;
  }

  // Same-/24 heuristic, mirroring the backend check. Only a warning: the real mask
  // is unknown, and an unusual but valid setup should not be blocked.
  const subnetMismatch = (() => {
    const device = ipAddress.trim();
    if (!hostIp || !device) return false;
    const octets = (v: string) => {
      const parts = v.split(".");
      if (parts.length !== 4) return null;
      const nums = parts.map((p) => Number(p));
      return nums.every((n) => Number.isInteger(n) && n >= 0 && n <= 255) ? nums : null;
    };
    const a = octets(hostIp);
    const b = octets(device);
    if (!a || !b) return false;
    return a[0] !== b[0] || a[1] !== b[1] || a[2] !== b[2];
  })();

  const lastSeen = formatTimestamp(config?.last_seen_at ?? null);
  const isTerminal = kind === "senseface7a";
  const isDsf881 = kind === "dsf881";
  // Terminals hang off the saved device type, so the list appears once DS-F881 is saved.
  const dsf881Saved = config?.kind === "dsf881";
  const statusColor = !enabled ? "var(--c-6b7280)" : config?.last_error ? "var(--c-ef4444)" : lastSeen ? "var(--c-22c55e)" : "var(--c-f59e0b)";
  const statusLabel = !enabled
    ? "Device Disabled"
    : config?.last_error
    ? "Connection Error"
    : lastSeen
    ? "Connected"
    : "Waiting for Device";

  return (
    <div style={{ display: "grid", gap: 18 }}>
      {error && (
        <div
          style={{
            background: "rgba(239, 68, 68, 0.12)",
            border: "1px solid var(--c-ef4444)",
            borderRadius: 8,
            padding: "10px 14px",
            color: "var(--c-fca5a5)",
            fontSize: 13,
          }}
        >
          {error}
        </div>
      )}

      {/* Status banner */}
      <div style={{ ...CARD_STYLE, gap: 14 }}>
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            flexWrap: "wrap",
            gap: 16,
          }}
        >
          <div>
            <div style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>Access Control Device</div>
            <div style={{ display: "flex", alignItems: "center", gap: 10, marginTop: 4 }}>
              <span
                style={{
                  width: 10,
                  height: 10,
                  borderRadius: "50%",
                  background: statusColor,
                  boxShadow: enabled ? `0 0 8px color-mix(in srgb, ${statusColor} 60%, transparent)` : "none",
                }}
              />
              <span style={{ fontWeight: 600, fontSize: 16, color: "var(--c-ffffff)" }}>{statusLabel}</span>
            </div>
          </div>

          <label
            style={{
              display: "flex",
              alignItems: "center",
              gap: 10,
              cursor: "pointer",
              background: "var(--c-0c0c0e)",
              padding: "10px 16px",
              borderRadius: 6,
              border: "1px solid var(--c-27272e)",
            }}
          >
            <input
              type="checkbox"
              checked={enabled}
              onChange={(e) => handleEnabledChange(e.target.checked)}
              style={{ width: 18, height: 18, cursor: "pointer", accentColor: "var(--c-ffffff)" }}
            />
            <span style={{ fontWeight: 600, fontSize: 13, color: "var(--c-ffffff)" }}>
              {enabled ? "Enabled" : "Disabled"}
            </span>
          </label>
        </div>

        <div style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>
          {lastSeen ? (
            <>
              Last contact: <strong style={{ color: "var(--c-f1f5f9)" }}>{lastSeen}</strong>
            </>
          ) : (
            "This computer has not heard from the device yet."
          )}
        </div>

        {config?.last_error && (
          <div
            style={{
              background: "rgba(239, 68, 68, 0.12)",
              border: "1px solid var(--c-ef4444)",
              borderRadius: 8,
              padding: "10px 14px",
              color: "var(--c-fca5a5)",
              fontSize: 13,
            }}
          >
            <strong>Last error: </strong>
            {config.last_error}
          </div>
        )}
      </div>

      {/* Device identity */}
      <div style={CARD_STYLE}>
        <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>Device</h4>

        <div>
          <label className="label" style={{ margin: "0 0 6px" }}>
            Name
          </label>
          <input
            className="input"
            type="text"
            placeholder="Main Entrance"
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          <div style={HINT_STYLE}>Shown wherever this door is referenced, such as attendance logs.</div>
        </div>

        <div>
          <label className="label" style={{ margin: "0 0 6px" }}>
            Device type
          </label>
          <select className="input" value={kind} onChange={(e) => setKind(e.target.value as DeviceKind)}>
            {DEVICE_KINDS.map((k) => (
              <option key={k.value} value={k.value}>
                {k.label}
              </option>
            ))}
          </select>
          <div style={HINT_STYLE}>{DEVICE_KINDS.find((k) => k.value === kind)?.blurb}</div>
        </div>
      </div>

      {isDsf881 && !dsf881Saved && (
        <div style={{ ...CARD_STYLE, gap: 8 }}>
          <div style={{ ...HINT_STYLE, marginTop: 0 }}>
            Save Settings to switch this gym to DS-F881 terminals, then add each terminal by its IP address.
          </div>
        </div>
      )}

      {isDsf881 && dsf881Saved && (
        <Dsf881TerminalsPanel
          enabled={config?.enabled ?? false}
          onShowToast={onShowToast}
          onChanged={async () => {
            // The first terminal is the main device row; keep this form in step with it
            // so a later Save Settings does not write back stale values.
            try {
              applyConfig(await deviceConfigGet());
            } catch {
              /* the panel already reported its own result */
            }
          }}
        />
      )}

      {/* Network — only meaningful for the networked terminal */}
      {isTerminal && (
        <div style={CARD_STYLE}>
          <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>Connection</h4>

          <div style={{ ...HINT_STYLE, marginTop: 0 }}>
            The terminal connects to this computer. Nothing outbound is needed, so only
            the listening port below has to be reachable.
          </div>

          <div style={{ display: "grid", gridTemplateColumns: "2fr 1fr", gap: 12 }}>
            <div>
              <label className="label" style={{ margin: "0 0 6px" }}>
                Device IP address
              </label>
              <input
                className="input"
                type="text"
                placeholder="192.168.1.201"
                value={ipAddress}
                onChange={(e) => setIpAddress(e.target.value)}
              />
            </div>
            <div>
              <label className="label" style={{ margin: "0 0 6px" }}>
                Device port
              </label>
              <input
                className="input"
                type="number"
                placeholder="4370"
                value={port}
                onChange={(e) => setPort(e.target.value)}
              />
            </div>
          </div>
          <div style={{ ...HINT_STYLE, marginTop: -6 }}>
            Optional — the terminal dials in to this computer, so its address is used only
            to check reachability and to work out which network adapter to advertise.
          </div>

          <div>
            <label className="label" style={{ margin: "0 0 6px" }}>
              Listening port on this computer
            </label>
            <input
              className="input"
              type="number"
              placeholder="8090"
              value={pushServerPort}
              onChange={(e) => setPushServerPort(e.target.value)}
            />
            <div style={HINT_STYLE}>
              On the terminal, set the server address to this computer's IP and this port. Allow
              the port through Windows Firewall or the terminal will not be able to reach the app.
            </div>
          </div>

          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
            <div>
              <label className="label" style={{ margin: "0 0 6px" }}>
                Serial number
              </label>
              <div style={{ display: "flex", gap: 8 }}>
                <input
                  className="input"
                  type="text"
                  placeholder="Read from the device menu"
                  value={serialNumber}
                  onChange={(e) => setSerialNumber(e.target.value)}
                  style={{ flex: 1, minWidth: 0 }}
                />
                {!serialNumber.trim() && (
                  <button
                    type="button"
                    className="button ghost"
                    style={{ whiteSpace: "nowrap" }}
                    onClick={async () => {
                      setError(null);
                      try {
                        const secs = await devicePairingOpen();
                        onShowToast(
                          `Pairing open for ${Math.round(secs / 60)} minutes. The next terminal that connects will be adopted.`
                        );
                      } catch (e) {
                        setError(getErrorMessage(e, "Could not open pairing"));
                      }
                    }}
                  >
                    Pair terminal
                  </button>
                )}
              </div>
            </div>
            <div>
              <label className="label" style={{ margin: "0 0 6px" }}>
                Communication key
              </label>
              <input
                className="input"
                type="password"
                placeholder="Leave blank if unset"
                value={commKey}
                onChange={(e) => setCommKey(e.target.value)}
              />
            </div>
          </div>
          <div style={{ ...HINT_STYLE, marginTop: -6 }}>
            The serial number identifies which terminal is this gym's. Type it in, or press Pair
            terminal and connect the device within 5 minutes to adopt it.
          </div>
        </div>
      )}

      {/* Door control */}
      {isTerminal && (
        <div style={CARD_STYLE}>
          <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>Door</h4>
          <div>
            <label className="label" style={{ margin: "0 0 6px" }}>
              Release time (milliseconds)
            </label>
            <input
              className="input"
              type="number"
              placeholder="5000"
              value={unlockMs}
              onChange={(e) => setUnlockMs(e.target.value)}
            />
            <div style={HINT_STYLE}>
              How long the magnetic lock stays released after a granted scan. Between 500 and 30000 ms.
            </div>
          </div>
        </div>
      )}

      {/* Actions */}
      <div style={{ display: "flex", gap: 12, flexWrap: "wrap" }}>
        <button
          className="button"
          disabled={saving || testing}
          onClick={handleSave}
          style={{ padding: "9px 18px", fontSize: 13 }}
        >
          {saving ? "Saving..." : "Save Settings"}
        </button>
        {isTerminal && (
          <button
            className="button ghost"
            disabled={saving || testing}
            onClick={handleTest}
            style={{ padding: "9px 18px", fontSize: 13 }}
          >
            {testing ? "Testing..." : "Test Connection"}
          </button>
        )}
      </div>

      {testResult && (
        <div
          style={{
            background: "var(--c-141417)",
            border: "1px solid var(--c-27272e)",
            borderRadius: 8,
            padding: "10px 14px",
            color: "var(--c-cbd5e1)",
            fontSize: 13,
          }}
        >
          {testResult}
        </div>
      )}

      {/*
        Device activity. The first question when commissioning a terminal is always
        "did anything arrive at all", and answering it from rotating log files is
        slow — especially under `tauri dev`, where the output scrolls past in a
        terminal. Every inbound request lands here within seconds.
      */}
      {isTerminal && (
        <div style={CARD_STYLE}>
          <div style={{ display: "flex", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
            <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>
              Device Activity
            </h4>
            <span
              style={{
                fontSize: 11,
                padding: "3px 8px",
                borderRadius: 999,
                background: listenerPort ? "rgba(34,197,94,0.14)" : "rgba(239,68,68,0.14)",
                border: `1px solid ${listenerPort ? "rgba(34,197,94,0.4)" : "rgba(239,68,68,0.4)"}`,
                color: listenerPort ? "var(--c-4ade80)" : "var(--c-fca5a5)",
              }}
            >
              {listenerPort ? `Listening on ${listenerPort}` : "Listener not running"}
            </span>

            <button
              className="button ghost"
              onClick={async () => {
                const text = activity
                  .slice()
                  .reverse()
                  .map((e) => `${e.at} [${e.level}] ${e.message}`)
                  .join("\n");
                try {
                  await navigator.clipboard.writeText(text || "(no activity)");
                  setCopied(true);
                  window.setTimeout(() => setCopied(false), 2000);
                } catch {
                  setError("Could not copy to the clipboard");
                }
              }}
              style={{ marginLeft: "auto", fontSize: 12, padding: "6px 14px" }}
            >
              {copied ? "Copied" : "Copy log"}
            </button>

            {/*
              When the log stays empty, this separates "nothing reaches this machine"
              from "something reaches it but the HTTP layer rejects it" — the two look
              identical from the activity log alone.
            */}
            <button
              className="button ghost"
              onClick={async () => {
                try {
                  if (capturing) {
                    await deviceRawCaptureStop();
                    setCapturing(false);
                  } else {
                    await deviceRawCaptureStart(8091);
                    setCapturing(true);
                  }
                  loadActivity();
                } catch (e: unknown) {
                  setError(getErrorMessage(e, "Could not toggle raw capture"));
                }
              }}
              style={{ fontSize: 12, padding: "6px 14px", color: capturing ? "var(--c-fbbf24)" : undefined }}
            >
              {capturing ? "Stop raw capture" : "Raw capture"}
            </button>

            <button
              className="button ghost"
              onClick={async () => {
                try {
                  const n = await deviceClearQueue();
                  onShowToast(`Cleared ${n} queued command(s)`);
                  loadActivity();
                } catch (e: unknown) {
                  setError(getErrorMessage(e, "Could not clear the queue"));
                }
              }}
              style={{ fontSize: 12, padding: "6px 14px", color: "var(--c-f87171)" }}
              title="Drop every undelivered command - use if the terminal is stuck repeating an action"
            >
              Clear queue
            </button>
          </div>

          {capturing && (
            <div style={{ ...HINT_STYLE, color: "var(--c-fbbf24)", marginTop: 0 }}>
              Raw capture is listening on port <strong>8091</strong>. Temporarily change
              the terminal's server port to 8091 and save. Any connection at all will be
              logged below with the bytes it sent, before any parsing.
            </div>
          )}

          {!listenerPort && enabled && (
            <div style={{ ...HINT_STYLE, color: "var(--c-fbbf24)", marginTop: 0 }}>
              The listener is not running. Save your settings and restart the app — it
              only starts at launch.
            </div>
          )}

          {/*
            The single most common setup mistake is entering the wrong address on the
            terminal — often the terminal's own IP rather than this computer's. Showing
            the exact value removes the guess.
          */}
          {listenerPort && (
            <div
              style={{
                background: "var(--c-0c0c0e)",
                border: "1px solid var(--c-27272e)",
                borderRadius: 6,
                padding: "10px 12px",
                fontSize: 12,
                color: "var(--c-cbd5e1)",
                lineHeight: 1.7,
              }}
            >
              On the terminal, set <strong>Comm → Cloud Server Setting</strong> to:
              <div style={{ marginTop: 6, display: "grid", gap: 2 }}>
                <div>
                  Server address:{" "}
                  <code style={{ color: "var(--c-4ade80)", fontSize: 13 }}>
                    {hostIp ?? "unknown — check ipconfig"}
                  </code>
                </div>
                <div>
                  Server port: <code style={{ color: "var(--c-4ade80)", fontSize: 13 }}>{listenerPort}</code>
                </div>
                <div style={{ color: "var(--c-94a3b8)" }}>Domain name: off · HTTPS: off</div>
              </div>
              {/*
                The address shown is the one that routes to the terminal, which on a
                machine with both WiFi and a wired link to the door is not the same as
                the internet-facing address. If the terminal's address is on a different
                network, nothing will ever arrive and there is no error anywhere to say
                so — hence the explicit warning.
              */}
              {subnetMismatch && (
                <div
                  style={{
                    marginTop: 10,
                    background: "rgba(239, 68, 68, 0.12)",
                    border: "1px solid rgba(239, 68, 68, 0.45)",
                    borderRadius: 6,
                    padding: "8px 12px",
                    color: "var(--c-fca5a5)",
                    fontSize: 12,
                    lineHeight: 1.6,
                  }}
                >
                  The terminal address you entered ({ipAddress.trim()}) is on a different
                  network from this computer ({hostIp}). They cannot reach each other.
                  Put both on the same network, or correct the terminal's address above.
                </div>
              )}

              <div style={{ ...HINT_STYLE, marginTop: 8 }}>
                To prove the path without touching the device, run this on any other
                machine on the {hostIp ? `${hostIp.split(".").slice(0, 3).join(".")}.x` : "same"}{" "}
                network:{" "}
                <code>
                  http://{hostIp ?? "<this-pc>"}:{listenerPort}/iclock/cdata?SN=TEST
                </code>
                . The request appears below within seconds. If the terminal is cabled
                straight to this computer there is no third machine on that link, so skip
                this and configure the device directly.
              </div>
            </div>
          )}

          <div
            style={{
              display: "grid",
              gap: 2,
              maxHeight: 260,
              overflowY: "auto",
              background: "var(--c-0c0c0e)",
              border: "1px solid var(--c-1f1f25)",
              borderRadius: 6,
              padding: "8px 10px",
              fontFamily: "ui-monospace, Menlo, Consolas, monospace",
              fontSize: 11.5,
              lineHeight: 1.6,
            }}
          >
            {activity.length === 0 ? (
              <span style={{ color: "var(--c-64748b)" }}>
                No device activity yet. Nothing has reached this computer.
              </span>
            ) : (
              activity.map((e, i) => (
                <div key={`${e.at}-${i}`} style={{ display: "flex", gap: 8 }}>
                  <span style={{ color: "var(--c-52525b)", flexShrink: 0 }}>{e.at}</span>
                  <span
                    style={{
                      color:
                        e.level === "error"
                          ? "var(--c-f87171)"
                          : e.level === "warn"
                          ? "var(--c-fbbf24)"
                          : "var(--c-cbd5e1)",
                      wordBreak: "break-word",
                    }}
                  >
                    {e.message}
                  </span>
                </div>
              ))
            )}
          </div>
        </div>
      )}

      {/*
        Reconciliation findings. Nothing is ever removed from the terminal
        automatically — staff enrol people directly at the device often enough that
        silently wiping them would be worse than the disagreement — so these are
        surfaced for a person to decide on.
      */}
      {isTerminal && enabled && (
        <div style={CARD_STYLE}>
          <div style={{ display: "flex", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
            <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>
              Terminal status
            </h4>
            <button
              className="button ghost"
              disabled={reconciling}
              onClick={async () => {
                setReconciling(true);
                setError(null);
                try {
                  await deviceReconcile();
                  // No longer a push: this asks the terminal for its user list and
                  // sets its clock. Saying "re-synced N users" would promise something
                  // that deliberately no longer happens.
                  onShowToast(
                    "Asked the terminal for its user list and set its clock"
                  );
                  // The terminal answers the roster query over the next few seconds.
                  window.setTimeout(loadDrift, 6000);
                } catch (e: unknown) {
                  setError(getErrorMessage(e, "Could not reach the terminal"));
                } finally {
                  setReconciling(false);
                }
              }}
              style={{ marginLeft: "auto", fontSize: 12, padding: "6px 14px" }}
            >
              {/*
                Not "Sync Now": this sends nobody. It asks the terminal what it holds
                and sets its clock. The old name promised a push, which is the
                expectation that put 955 records on a 500-user device.
              */}
              {reconciling ? "Refreshing..." : "Refresh from terminal"}
            </button>
          </div>

          {/*
            Automatic retrying is bounded on purpose. A record the terminal always
            refuses would otherwise be re-sent every sweep for ever, and clearing
            the queue would not help because the next sweep re-adds it.
          */}
          <label
            style={{
              display: "flex", alignItems: "center", gap: 10, cursor: "pointer",
              background: config?.sync_paused ? "rgba(var(--rgb-amber), 0.1)" : "var(--c-0c0c0e)",
              border: config?.sync_paused ? "1px solid rgba(var(--rgb-amber), 0.4)" : "1px solid var(--c-27272e)",
              borderRadius: 6, padding: "10px 14px",
            }}
          >
            <input
              type="checkbox"
              checked={Boolean(config?.sync_paused)}
              disabled={pausing}
              onChange={async (e) => {
                setPausing(true);
                try {
                  await deviceSetSyncPaused(e.target.checked);
                  const cfg = await deviceConfigGet();
                  applyConfig(cfg);
                  onShowToast(e.target.checked ? "Device sync paused" : "Device sync resumed");
                } catch (err: unknown) {
                  setError(getErrorMessage(err, "Could not change sync state"));
                } finally {
                  setPausing(false);
                }
              }}
              style={{ width: 16, height: 16, accentColor: "var(--c-fbbf24)", cursor: "pointer" }}
            />
            <span>
              <span style={{ fontSize: 13, fontWeight: 600, color: config?.sync_paused ? "var(--c-fbbf24)" : "var(--c-ffffff)" }}>
                Pause sending changes to the terminal
              </span>
              <span style={{ ...HINT_STYLE, display: "block", marginTop: 2 }}>
                Use while servicing a faulty device. Scans are still recorded, and the
                terminal keeps deciding entry on its own.
              </span>
            </span>
          </label>

          {blocked.length > 0 && (
            <div style={{ display: "grid", gap: 8 }}>
              <div style={{ fontSize: 12, color: "var(--c-f87171)", fontWeight: 600 }}>
                Stopped retrying ({blocked.length})
              </div>
              {blocked.map((b) => (
                <div
                  key={b.subject_type + "-" + b.subject_id}
                  style={{
                    display: "flex", alignItems: "center", gap: 10, padding: "10px 12px",
                    borderRadius: 6, background: "rgba(239,68,68,0.08)",
                    border: "1px solid rgba(239,68,68,0.3)",
                  }}
                >
                  <div style={{ flex: 1 }}>
                    <div style={{ fontSize: 12, color: "var(--c-fca5a5)", fontWeight: 600 }}>
                      {b.subject_type} #{b.subject_id} (PIN {b.device_pin})
                    </div>
                    <div style={{ ...HINT_STYLE, marginTop: 2 }}>
                      Refused {b.failures} times
                      {b.last_error ? ` — ${b.last_error}` : ""}. Not retried
                      automatically until you say so.
                    </div>
                  </div>
                  <button
                    className="button ghost"
                    onClick={async () => {
                      try {
                        await deviceRetrySubject(b.subject_type as "member" | "staff", b.subject_id);
                        onShowToast("Retrying");
                        loadDrift();
                      } catch (err: unknown) {
                        setError(getErrorMessage(err, "Could not retry"));
                      }
                    }}
                    style={{ fontSize: 11, padding: "4px 12px" }}
                  >
                    Retry
                  </button>
                </div>
              ))}
            </div>
          )}

          {drift.length === 0 ? (
            <div style={HINT_STYLE}>
              No disagreements found between this app and the terminal.
            </div>
          ) : (
            <div style={{ display: "grid", gap: 8 }}>
              {drift.map((d) => (
                <div
                  key={d.id}
                  style={{
                    display: "flex",
                    alignItems: "flex-start",
                    gap: 10,
                    padding: "10px 12px",
                    borderRadius: 6,
                    background: "rgba(var(--rgb-amber), 0.08)",
                    border: "1px solid rgba(var(--rgb-amber), 0.3)",
                  }}
                >
                  <div style={{ flex: 1 }}>
                    <div style={{ fontSize: 12, color: "var(--c-fbbf24)", fontWeight: 600 }}>
                      {d.kind === "unknown_on_device"
                        ? "Unknown user on the terminal"
                        : d.kind === "missing_on_device"
                        ? "Missing from the terminal"
                        : "State mismatch"}
                    </div>
                    <div style={{ ...HINT_STYLE, marginTop: 2 }}>{d.detail}</div>
                  </div>
                  <button
                    className="button ghost"
                    onClick={async () => {
                      try {
                        await deviceDriftDismiss(d.id);
                        setDrift((prev) => prev.filter((x) => x.id !== d.id));
                      } catch (e: unknown) {
                        setError(getErrorMessage(e, "Could not dismiss"));
                      }
                    }}
                    style={{ fontSize: 11, padding: "4px 10px" }}
                  >
                    Dismiss
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}

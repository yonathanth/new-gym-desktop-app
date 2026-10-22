import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  deviceListCredentials,
  deviceRemoveCredential,
  deviceGrantAccessMethods,
  type DeviceCredentialDto,
  type AccessMethodKind,
} from "../api/tauri";
import { accessMethodLabel, generatePin, TERMINAL_ACCESS_METHODS } from "../utils/accessDevice";

const HINT: React.CSSProperties = { fontSize: 11, color: "var(--c-94a3b8)", lineHeight: 1.5 };

function errText(e: unknown, fallback: string): string {
  if (e && typeof e === "object" && "message" in e) {
    const m = (e as { message?: unknown }).message;
    if (typeof m === "string" && m) return m;
  }
  return typeof e === "string" ? e : fallback;
}

/**
 * The access methods an existing member holds on the terminal, with add and remove.
 *
 * Removing a credential re-pushes the user record, so a revoked card or PIN stops
 * working at the door rather than lingering until the next renewal.
 */
export default function AccessMethodsPanel({
  subjectType,
  subjectId,
}: {
  subjectType: "member" | "staff";
  subjectId: number;
}) {
  const [credentials, setCredentials] = useState<DeviceCredentialDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [addValue, setAddValue] = useState("");
  const [addMethod, setAddMethod] = useState<AccessMethodKind | "">("");

  const load = useCallback(async () => {
    try {
      const list = await deviceListCredentials(subjectType, subjectId);
      setCredentials(list);
    } catch (e: unknown) {
      setError(errText(e, "Could not load access methods"));
    } finally {
      setLoading(false);
    }
  }, [subjectType, subjectId]);

  useEffect(() => {
    load();
  }, [load]);

  // The terminal confirms a capture asynchronously, so refresh when it does rather
  // than leaving a credential showing "waiting" until the page is reopened.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    (async () => {
      try {
        unlisten = await listen<{ subject_type: string | null; subject_id: number | null }>(
          "device:enroll_result",
          (ev) => {
            if (ev.payload.subject_id === subjectId && ev.payload.subject_type === subjectType) {
              load();
            }
          }
        );
      } catch (e) {
        console.error("Failed to listen for enrollment results", e);
      }
    })();
    return () => {
      if (unlisten) unlisten();
    };
  }, [subjectType, subjectId, load]);

  const nextFingerIndex = () => {
    const used = credentials.filter((c) => c.method === "finger").map((c) => c.finger_index);
    for (let i = 0; i < 10; i++) if (!used.includes(i)) return i;
    return 0;
  };

  const handleAdd = async () => {
    if (!addMethod) return;
    const def = TERMINAL_ACCESS_METHODS.find((m) => m.key === addMethod)!;
    if (!def.capturedAtTerminal && !addValue.trim()) {
      setError(`Enter a value for ${def.label}`);
      return;
    }

    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const plan = await deviceGrantAccessMethods(subjectType, subjectId, [
        {
          method: addMethod,
          finger_index: addMethod === "finger" ? nextFingerIndex() : undefined,
          value: def.capturedAtTerminal ? undefined : addValue.trim(),
        },
      ]);
      setNotice(
        plan.terminal_steps.length > 0
          ? `Ask them to present their ${def.label.toLowerCase()} at the terminal (user ${plan.device_pin}).`
          : `${def.label} set.`
      );
      setAddMethod("");
      setAddValue("");
      await load();
    } catch (e: unknown) {
      setError(errText(e, "Could not add the access method"));
    } finally {
      setBusy(false);
    }
  };

  const handleRemove = async (c: DeviceCredentialDto) => {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await deviceRemoveCredential(subjectType, subjectId, c.method, c.finger_index);
      setNotice(`${accessMethodLabel(c.method, c.finger_index)} removed.`);
      await load();
    } catch (e: unknown) {
      setError(errText(e, "Could not remove the access method"));
    } finally {
      setBusy(false);
    }
  };

  const available = TERMINAL_ACCESS_METHODS.filter((m) => {
    if (m.key === "finger") return credentials.filter((c) => c.method === "finger").length < 3;
    return !credentials.some((c) => c.method === m.key);
  });

  if (loading) {
    return <div style={HINT}>Loading access methods...</div>;
  }

  return (
    <div style={{ display: "grid", gap: 12 }}>
      {error && (
        <div style={{ fontSize: 12, color: "var(--c-fca5a5)" }}>{error}</div>
      )}
      {notice && <div style={{ fontSize: 12, color: "var(--c-4ade80)" }}>{notice}</div>}

      {credentials.length === 0 ? (
        <div style={HINT}>No access methods registered yet.</div>
      ) : (
        <div style={{ display: "grid", gap: 6 }}>
          {credentials.map((c) => {
            const enrolled = c.state === "enrolled";
            return (
              <div
                key={c.id}
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 10,
                  padding: "8px 12px",
                  borderRadius: 6,
                  background: "var(--c-0c0c0e)",
                  border: "1px solid var(--c-27272e)",
                }}
              >
                <span style={{ fontSize: 13, color: "var(--c-ffffff)", fontWeight: 600 }}>
                  {accessMethodLabel(c.method, c.finger_index)}
                </span>
                {c.method === "card" && c.value && (
                  <span style={{ ...HINT, fontFamily: "monospace" }}>{c.value}</span>
                )}
                {c.method === "password" && c.has_value && (
                  <span style={HINT}>PIN set</span>
                )}
                <span
                  style={{
                    marginLeft: "auto",
                    fontSize: 11,
                    color: enrolled ? "var(--c-4ade80)" : "var(--c-fbbf24)",
                  }}
                >
                  {enrolled ? "Active" : "Waiting at terminal"}
                </span>
                <button
                  type="button"
                  className="button ghost"
                  disabled={busy}
                  onClick={() => handleRemove(c)}
                  style={{ fontSize: 11, padding: "4px 10px", color: "var(--c-f87171)" }}
                >
                  Remove
                </button>
              </div>
            );
          })}
        </div>
      )}

      {available.length > 0 && (
        <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
          <select
            className="input"
            value={addMethod}
            disabled={busy}
            onChange={(e) => {
              const next = e.target.value as AccessMethodKind | "";
              setAddMethod(next);
              setAddValue(next === "password" ? generatePin() : "");
            }}
            style={{ width: 150, fontSize: 12, padding: "6px 10px" }}
          >
            <option value="">Add method...</option>
            {available.map((m) => (
              <option key={m.key} value={m.key}>
                {m.label}
              </option>
            ))}
          </select>

          {addMethod && !TERMINAL_ACCESS_METHODS.find((m) => m.key === addMethod)!.capturedAtTerminal && (
            <input
              className="input"
              disabled={busy}
              placeholder={addMethod === "card" ? "Card number" : "4-6 digits"}
              value={addValue}
              onChange={(e) =>
                setAddValue(
                  addMethod === "password"
                    ? e.target.value.replace(/[^0-9]/g, "").slice(0, 6)
                    : e.target.value
                )
              }
              style={{ width: 140, fontSize: 12, padding: "6px 10px" }}
            />
          )}

          {addMethod && (
            <button
              type="button"
              className="button"
              disabled={busy}
              onClick={handleAdd}
              style={{ fontSize: 12, padding: "6px 14px" }}
            >
              {busy ? "Working..." : "Add"}
            </button>
          )}
        </div>
      )}
    </div>
  );
}

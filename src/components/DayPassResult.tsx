import { useState } from "react";
import { dsf881Enroll, smsSendSingle, type ServiceUsageDto } from "../api/tauri";
import { useAuth } from "../AuthContext";
import { useCalendar } from "../CalendarContext";
import { formatDate, GYM_TIME_ZONE } from "../utils/date";
import { ModalShell, UI } from "./ui/PageKit";

const timeAtGym = new Intl.DateTimeFormat("en-GB", { timeZone: GYM_TIME_ZONE, hour: "2-digit", minute: "2-digit" });

type Capture = { state: "waiting" | "done" | "failed"; message: string };

/**
 * Shown after a door-opening drop-in is sold. A walk-in's face or fingerprint is taken
 * at the terminal here, onto the pass, so they just walk in; the PIN stays as a backup
 * for when capture fails or the terminal is out of reach. A member is told when their
 * own face or fingerprint stops opening the door. The terminals enforce the end time
 * themselves and drop the visitor (and what was captured) afterwards.
 */
export default function DayPassResult({ passes, onClose }: { passes: ServiceUsageDto[]; onClose: () => void }) {
  const { can } = useAuth();
  const { mode } = useCalendar();
  const [sms, setSms] = useState<Record<number, string>>({});
  const [capture, setCapture] = useState<Record<number, Capture>>({});

  async function enroll(p: ServiceUsageDto, method: "face" | "finger") {
    setCapture((c) => ({
      ...c,
      [p.id]: {
        state: "waiting",
        message: method === "face" ? "Ask them to look at the terminal…" : "Ask them to place a finger on the terminal…",
      },
    }));
    try {
      const outcome = await dsf881Enroll({ subjectType: "day_pass", subjectId: p.id, method });
      setCapture((c) => ({ ...c, [p.id]: { state: outcome.ok ? "done" : "failed", message: outcome.message } }));
    } catch (e) {
      setCapture((c) => ({
        ...c,
        [p.id]: { state: "failed", message: (e as { message?: string })?.message || "Could not capture" },
      }));
    }
  }

  const until = (iso: string) => {
    const d = new Date(iso);
    return `${timeAtGym.format(d)} on ${formatDate(d, { calendar: mode as "gc" | "et" })}`;
  };

  async function send(p: ServiceUsageDto) {
    const access = p.door_access;
    if (!access?.pin || !p.customer_phone) return;
    setSms((s) => ({ ...s, [p.id]: "Sending..." }));
    try {
      await smsSendSingle(
        p.customer_phone,
        `Your day pass PIN is ${access.pin}. Enter it at the door. It works until ${until(access.until)}.`
      );
      setSms((s) => ({ ...s, [p.id]: "Sent" }));
    } catch (e) {
      setSms((s) => ({ ...s, [p.id]: (e as { message?: string })?.message || "Could not send" }));
    }
  }

  return (
    <ModalShell
      title="Door pass ready"
      onClose={onClose}
      width={440}
      footer={
        <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
          {/* Closing never undoes the sale or the PIN. A capture still waiting at the
              terminal just times out there; Door pass on the drop-in brings this back. */}
          <button className="button ghost" onClick={onClose} style={{ fontSize: 13, padding: "8px 16px" }}>
            Skip for now
          </button>
          <button className="button" onClick={onClose} style={{ fontSize: 13, padding: "8px 22px", fontWeight: 600 }}>
            Done
          </button>
        </div>
      }
    >
      {passes.map((p) => (
        <div key={p.id} style={{ display: "grid", gap: 8, textAlign: "center" }}>
          <div style={{ fontSize: 14, fontWeight: 600, color: UI.text }}>{p.customer_name}</div>
          {p.door_access_error ? (
            <div style={{ fontSize: 13, color: UI.red, lineHeight: 1.5 }}>
              The door was not opened for this pass: {p.door_access_error}. The sale is recorded; let them in by hand.
            </div>
          ) : p.door_access?.pin ? (
            <>
              <div style={{ fontSize: 13, color: UI.text2 }}>Opens the door until {until(p.door_access.until)}</div>
              <div style={{ display: "flex", justifyContent: "center", gap: 8, flexWrap: "wrap" }}>
                <button
                  className="button"
                  onClick={() => enroll(p, "face")}
                  disabled={capture[p.id]?.state === "waiting"}
                  style={{ fontSize: 13, padding: "7px 14px", fontWeight: 600 }}
                >
                  Capture face
                </button>
                <button
                  className="button"
                  onClick={() => enroll(p, "finger")}
                  disabled={capture[p.id]?.state === "waiting"}
                  style={{ fontSize: 13, padding: "7px 14px", fontWeight: 600 }}
                >
                  Capture fingerprint
                </button>
              </div>
              {capture[p.id] && (
                <div
                  role="status"
                  style={{
                    fontSize: 12.5,
                    lineHeight: 1.45,
                    color: capture[p.id].state === "done" ? UI.green : capture[p.id].state === "failed" ? UI.red : UI.muted,
                  }}
                >
                  {capture[p.id].message}
                  {capture[p.id].state === "failed" && " They can still use the PIN below."}
                </div>
              )}
              <div style={{ fontSize: 12, color: UI.muted, marginTop: 4 }}>Backup PIN for the door</div>
              <div
                style={{
                  fontFamily: "monospace",
                  fontSize: 40,
                  fontWeight: 800,
                  letterSpacing: "0.25em",
                  color: UI.text,
                }}
              >
                {p.door_access.pin}
              </div>
              {p.customer_phone && can("sms.send") && (
                <div style={{ display: "flex", justifyContent: "center", alignItems: "center", gap: 8 }}>
                  <button
                    className="button ghost"
                    onClick={() => send(p)}
                    disabled={sms[p.id] === "Sending..." || sms[p.id] === "Sent"}
                    style={{ fontSize: 12, padding: "5px 12px" }}
                  >
                    Send PIN by SMS to {p.customer_phone}
                  </button>
                  {sms[p.id] && <span style={{ fontSize: 12, color: sms[p.id] === "Sent" ? UI.green : UI.muted }}>{sms[p.id]}</span>}
                </div>
              )}
            </>
          ) : p.door_access ? (
            <div style={{ fontSize: 13, color: UI.text2, lineHeight: 1.5 }}>
              Their own face, fingerprint or card opens the door until {until(p.door_access.until)}.
            </div>
          ) : null}
        </div>
      ))}
      <div style={{ fontSize: 12, color: UI.muted, textAlign: "center" }}>
        You can come back to this later from the drop-in's details (Door pass).
      </div>
    </ModalShell>
  );
}

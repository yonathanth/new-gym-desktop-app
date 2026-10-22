import { useEffect, useMemo, useRef, useState } from "react";
import {
  clockCheck,
  clockConfirmCorrect,
  clockOpenSettings,
  clockTrustNow,
  clockWarningIgnored,
  type ClockCheck,
} from "../api/tauri";
import { useCalendar } from "../CalendarContext";
import { formatDate } from "../utils/date";
import { ModalShell, UI } from "./ui/PageKit";

/** How often a running app moves its trusted time forward while the date looks right. */
const TRUST_EVERY_MS = 10 * 60 * 1000;

/**
 * Warns once at start-up when the computer's date looks wrong.
 *
 * Offline there is no true time to compare with, so the reference is the last time the
 * app trusted: more than a day before it, or more than a week after it, looks wrong.
 * It only warns. Ignoring asks once more, then the app carries on as normal, but the
 * suspicious date is never stored as the new reference.
 */
export default function ClockCheckDialog() {
  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);
  const [check, setCheck] = useState<ClockCheck | null>(null);
  const [step, setStep] = useState<"warn" | "confirm" | null>(null);
  const [busy, setBusy] = useState(false);
  const [stillWrong, setStillWrong] = useState(false);
  const timer = useRef<number | null>(null);

  const startTrusting = () => {
    clockTrustNow().catch(() => {});
    if (timer.current == null) {
      timer.current = window.setInterval(() => clockTrustNow().catch(() => {}), TRUST_EVERY_MS);
    }
  };

  useEffect(() => {
    let alive = true;
    let attempt = 0;
    // The database may still be opening when the window first draws.
    const run = () => {
      clockCheck()
        .then((c) => {
          if (!alive) return;
          setCheck(c);
          if (c.status === "behind" || c.status === "ahead") setStep("warn");
          else startTrusting();
        })
        .catch(() => {
          if (alive && ++attempt < 15) window.setTimeout(run, 2000);
        });
    };
    run();
    return () => {
      alive = false;
      if (timer.current != null) window.clearInterval(timer.current);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  if (!step || !check) return null;

  const fmt = (d: string) => {
    const t = new Date(d);
    return `${formatDate(t, calendar)} ${t.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`;
  };

  const recheck = async () => {
    setBusy(true);
    try {
      const c = await clockCheck();
      setCheck(c);
      if (c.status === "behind" || c.status === "ahead") {
        setStillWrong(true);
      } else {
        setStep(null);
        startTrusting();
      }
    } finally {
      setBusy(false);
    }
  };

  const confirmCorrect = async () => {
    await clockConfirmCorrect().catch(() => {});
    setStep(null);
    startTrusting();
  };

  const carryOn = () => {
    clockWarningIgnored().catch(() => {});
    setStep(null);
  };

  if (step === "confirm") {
    return (
      <div style={{ position: "fixed", inset: 0, zIndex: 20000 }}>
        <ModalShell
          title="Are you sure?"
          onClose={() => setStep("warn")}
          width={460}
          footer={
            <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
              <button type="button" className="button ghost" onClick={() => setStep("warn")}>
                Go back
              </button>
              <button type="button" className="button danger" onClick={carryOn}>
                Continue anyway
              </button>
            </div>
          }
        >
          <div style={{ fontSize: 13.5, color: UI.text2, lineHeight: 1.55 }}>
            Payments, subscriptions, check-ins and freezes will be saved with the date this computer shows:{" "}
            <strong style={{ color: UI.text }}>{fmt(check.now)}</strong>.
          </div>
          <div style={{ fontSize: 12.5, color: UI.muted, lineHeight: 1.5 }}>
            If that date is wrong, those records will be wrong too, and expiry dates will be calculated from it.
          </div>
        </ModalShell>
      </div>
    );
  }

  const behind = check.status === "behind";
  return (
    <div style={{ position: "fixed", inset: 0, zIndex: 20000 }}>
      <ModalShell
        title="The computer's date may not be correct"
        onClose={() => setStep("confirm")}
        width={500}
        footer={
          <div style={{ display: "flex", justifyContent: "space-between", gap: 8, flexWrap: "wrap" }}>
            <button type="button" className="button ghost" onClick={() => setStep("confirm")}>
              Ignore
            </button>
            <div style={{ display: "flex", gap: 8 }}>
              <button type="button" className="button ghost" onClick={recheck} disabled={busy}>
                {busy ? "Checking..." : "Check again"}
              </button>
              <button type="button" className="button" onClick={() => clockOpenSettings().catch(() => {})}>
                Open date settings
              </button>
            </div>
          </div>
        }
      >
        <div
          style={{
            display: "grid",
            gridTemplateColumns: "auto 1fr",
            gap: "8px 16px",
            padding: "14px 16px",
            background: UI.surfaceRaised,
            border: `1px solid ${UI.border}`,
            borderRadius: 8,
            fontSize: 13,
          }}
        >
          <span style={{ color: UI.muted }}>This computer says</span>
          <strong style={{ color: UI.text }}>{fmt(check.now)}</strong>
          <span style={{ color: UI.muted }}>App last used</span>
          <strong style={{ color: UI.text }}>{check.last_trusted_at ? fmt(check.last_trusted_at) : "—"}</strong>
        </div>
        <div style={{ fontSize: 13.5, color: UI.text2, lineHeight: 1.55 }}>
          {behind
            ? "The date is earlier than the last time this app was used, so the clock has probably been set back."
            : "The date is more than a week after the last time this app was used. If the gym was not closed that long, the clock has probably been set forward."}{" "}
          Please correct the date and time in Windows, then choose <strong>Check again</strong>.
        </div>
        <button
          type="button"
          onClick={confirmCorrect}
          style={{
            alignSelf: "flex-start",
            background: "none",
            border: "none",
            padding: 0,
            fontSize: 12.5,
            color: UI.muted,
            textDecoration: "underline",
            cursor: "pointer",
          }}
        >
          {behind
            ? "The date shown is correct; the last-used date was wrong"
            : "The date shown is correct; the gym was closed"}
        </button>
        {stillWrong && (
          <div style={{ fontSize: 12.5, color: "var(--c-fca5a5)" }}>
            The date still looks wrong. Check the date, the time and the time zone.
          </div>
        )}
      </ModalShell>
    </div>
  );
}

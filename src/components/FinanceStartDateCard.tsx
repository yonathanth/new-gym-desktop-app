import { useEffect, useState } from "react";
import { financeStartDateGet, financeStartDateSet } from "../api/tauri";
import { notifyFinanceStartDateChanged } from "../hooks/useFinanceStartDate";

/**
 * Settings → Finance: count finances from a date. Earlier records are left out of
 * every financial screen but never deleted; clearing the date brings them back. The
 * website has its own, separate setting.
 */
export default function FinanceStartDateCard({
  onShowToast,
  onError,
}: {
  onShowToast: (msg: string) => void;
  onError: (msg: string | null) => void;
}) {
  const [saved, setSaved] = useState<string | null>(null);
  const [value, setValue] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    financeStartDateGet()
      .then((d) => {
        setSaved(d);
        setValue(d ?? "");
      })
      .catch(() => undefined);
  }, []);

  const save = async (date: string | null) => {
    onError(null);
    setBusy(true);
    try {
      const result = await financeStartDateSet(date);
      setSaved(result);
      setValue(result ?? "");
      notifyFinanceStartDateChanged();
      onShowToast(result ? `Finances are now counted from ${result}` : "Finances count every record again");
    } catch (e) {
      onError((e as { message?: string })?.message || "Could not save the date");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      style={{
        background: "var(--c-141417)",
        borderRadius: 10,
        padding: "20px 24px",
        border: "1px solid var(--c-27272e)",
        boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
      }}
    >
      <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>Count finances from</h4>
      <p style={{ margin: "4px 0 14px", fontSize: 13, color: "var(--c-94a3b8)", lineHeight: 1.45, maxWidth: 640 }}>
        For example the day the app really started being used. Payments and expenses before this date are left out of
        every financial screen, report, history and total. Nothing is deleted: clear the date to see everything again.
        The website has its own setting.
      </p>
      <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
        <input
          className="input"
          type="date"
          value={value}
          onChange={(e) => setValue(e.target.value)}
          style={{ maxWidth: 200, background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
        />
        <button className="button" disabled={busy || !value || value === saved} onClick={() => save(value)}>
          {busy ? "Saving…" : "Save"}
        </button>
        {saved && (
          <button className="button ghost" disabled={busy} onClick={() => save(null)}>
            Clear (count everything)
          </button>
        )}
        <span style={{ fontSize: 12.5, color: saved ? "var(--c-fbbf24)" : "var(--c-94a3b8)" }}>
          {saved ? `Now counting from ${saved}` : "Now counting every record"}
        </span>
      </div>
    </div>
  );
}

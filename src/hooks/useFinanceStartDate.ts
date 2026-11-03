import { useEffect, useState } from "react";
import { financeStartDateGet } from "../api/tauri";

const EVENT = "finance-start-date-changed";

/** Tells every screen showing finances that the start date changed. */
export function notifyFinanceStartDateChanged(): void {
  window.dispatchEvent(new Event(EVENT));
}

/**
 * The date finances are counted from (YYYY-MM-DD), or null when everything counts.
 * Records before it are left out of every financial screen.
 */
export function useFinanceStartDate(): string | null {
  const [date, setDate] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    const load = () =>
      financeStartDateGet()
        .then((d) => alive && setDate(d))
        .catch(() => alive && setDate(null));
    load();
    window.addEventListener(EVENT, load);
    return () => {
      alive = false;
      window.removeEventListener(EVENT, load);
    };
  }, []);
  return date;
}

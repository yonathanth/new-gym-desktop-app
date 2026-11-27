import { createContext, useContext, useEffect, useMemo, useState } from "react";
import { settingsGet, settingsUpdateCalendar } from "./api/tauri";

type CalendarMode = "gc" | "et";

interface CalendarState {
  mode: CalendarMode;
  setMode: (m: CalendarMode) => Promise<void>;
  loading: boolean;
}

const Ctx = createContext<CalendarState | null>(null);

export function CalendarProvider({ children }: { children: any }) {
  const [mode, setModeState] = useState<CalendarMode>("gc");
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    (async () => {
      try {
        const s = await settingsGet();
        setModeState(s.calendar_system);
      } catch {}
      setLoading(false);
    })();
  }, []);

  const setMode = async (m: CalendarMode) => {
    if (m !== "gc" && m !== "et") return;
    // optimistic update
    setModeState(m);
    try {
      await settingsUpdateCalendar(m);
      window.dispatchEvent(
        new CustomEvent("calendar:changed", { detail: { mode: m } })
      );
    } catch (e) {
      // Revert, and tell the caller so it doesn't report a change that didn't stick.
      try {
        const s = await settingsGet();
        setModeState(s.calendar_system);
      } catch {}
      throw e;
    }
  };

  const value = useMemo(() => ({ mode, setMode, loading }), [mode, loading]);
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useCalendar() {
  const v = useContext(Ctx);
  if (!v) throw new Error("useCalendar must be used within CalendarProvider");
  return v;
}

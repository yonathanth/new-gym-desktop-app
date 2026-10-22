import { useEffect, useState } from "react";

/*
 * Light or dark, remembered per computer. The colours themselves live in
 * theme.css; switching only flips data-theme on <html>, so every screen, modal
 * and chart follows at once without a re-render.
 */

export type Theme = "dark" | "light";

const STORAGE_KEY = "gym_theme";
const EVENT = "app:theme";

export function getTheme(): Theme {
  try {
    return localStorage.getItem(STORAGE_KEY) === "light" ? "light" : "dark";
  } catch {
    return "dark";
  }
}

/** Puts the saved theme on the page. Called before the first render. */
export function applyTheme(theme: Theme = getTheme()): void {
  document.documentElement.setAttribute("data-theme", theme);
}

export function setTheme(theme: Theme): void {
  try {
    localStorage.setItem(STORAGE_KEY, theme);
  } catch {
    /* the switch still applies for this session */
  }
  applyTheme(theme);
  window.dispatchEvent(new CustomEvent(EVENT, { detail: theme }));
}

/** The current theme and a setter; every user of the hook stays in step. */
export function useTheme(): [Theme, (t: Theme) => void] {
  const [theme, setLocal] = useState<Theme>(getTheme);
  useEffect(() => {
    const on = (e: Event) => setLocal((e as CustomEvent<Theme>).detail);
    window.addEventListener(EVENT, on);
    return () => window.removeEventListener(EVENT, on);
  }, []);
  return [theme, setTheme];
}

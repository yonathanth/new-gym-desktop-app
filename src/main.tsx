import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/inter/700.css";
import "./index.css";
import "./theme.css";
import { applyTheme } from "./utils/theme";
import App from "./App.tsx";
import { CalendarProvider } from "./CalendarContext";
import { AuthProvider } from "./AuthContext";
import { notificationUnreadCount } from "./api/tauri";
import { testEthiopianConversion } from "./utils/date";
import { listen } from "@tauri-apps/api/event";

// Import Tauri core for dev console testing
import * as tauriCore from "@tauri-apps/api/core";

// Expose Tauri core API for convenient testing in DevTools during development
if (import.meta && (import.meta as any).env && (import.meta as any).env.DEV) {
  // @ts-ignore
  (window as any).__TAURI__ = { core: tauriCore };
  // Optional: (window as any).invoke = tauriCore.invoke;
  console.log("__TAURI__ core attached for dev console testing");

  // Test Ethiopian calendar conversion
  testEthiopianConversion();
}

// Before the first render, so a light-theme user never sees a dark flash.
applyTheme();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <AuthProvider>
      <CalendarProvider>
        <App />
      </CalendarProvider>
    </AuthProvider>
  </StrictMode>
);

// Live unread badge updater
async function updateNotifBadge() {
  try {
    const count = await notificationUnreadCount();
    const el = document.getElementById("notif-badge");
    if (!el) return;
    if (count > 0) {
      el.textContent = String(count > 99 ? "99+" : count);
      el.style.display = "flex";
    } else {
      el.style.display = "none";
    }
  } catch {}
}

// Initialize badge on startup
updateNotifBadge();

// Listen for notification count change events instead of polling
(async () => {
  try {
    await listen<{ count: number }>("notification:count_changed", (event) => {
      const count = event.payload.count;
      const el = document.getElementById("notif-badge");
      if (!el) return;
      if (count > 0) {
        el.textContent = String(count > 99 ? "99+" : count);
        el.style.display = "flex";
      } else {
        el.style.display = "none";
      }
    });
  } catch (e) {
    console.error(
      "Failed to set up notification listener, falling back to polling:",
      e
    );
    // Fallback to polling if event system fails
    setInterval(updateNotifBadge, 10000); // Less frequent polling as fallback
  }
})();

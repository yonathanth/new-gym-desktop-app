import { useEffect, useState } from "react";
import { smsConfigGet } from "../api/tauri";

/**
 * Which SMS the forms offer, as switched in Settings → SMS. A form shows its
 * "send SMS" box only when its message is on (and an API key is saved), and then
 * starts with the box ticked.
 */
export interface SmsOptions {
  welcome: boolean;
  thankYou: boolean;
  progress: boolean;
}

const OFF: SmsOptions = { welcome: false, thankYou: false, progress: false };

/** Re-read whenever `reloadKey` changes, e.g. each time a modal opens. */
export function useSmsOptions(reloadKey?: unknown): SmsOptions {
  const [options, setOptions] = useState<SmsOptions>(OFF);
  useEffect(() => {
    let alive = true;
    smsConfigGet()
      .then((c) => {
        if (!alive) return;
        setOptions({
          welcome: c.has_token && c.welcome_enabled,
          thankYou: c.has_token && c.thank_you_enabled,
          progress: c.has_token && c.progress_enabled,
        });
      })
      .catch(() => alive && setOptions(OFF));
    return () => {
      alive = false;
    };
  }, [reloadKey]);
  return options;
}

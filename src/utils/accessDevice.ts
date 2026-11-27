import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  deviceBiometricSummary,
  deviceConfigGet,
  deviceEnrolledSubjectIds,
  deviceOnDeviceSubjectIds,
  type AccessMethodKind,
  type DeviceBiometricSummary,
  type DeviceKind,
  type DeviceSubjectType,
} from "../api/tauri";

/**
 * Which access device governs this gym.
 *
 * Exactly one is active at a time — the app starts either the USB fingerprint
 * sidecar or the network terminal's listener, never both, because two independent
 * match streams feeding one attendance pipeline would double-record check-ins.
 */
export interface ActiveAccessDevice {
  kind: DeviceKind;
  /**
   * True when the gym has *chosen* a network terminal, whether or not it is
   * switched on yet. Drives which enrollment UI the member form shows, so that
   * access methods can be registered while the hardware is still being installed.
   */
  terminalSelected: boolean;
  /** True when the terminal is also enabled — i.e. the app is talking to it. */
  terminalActive: boolean;
  /** True when the terminal has contacted this computer recently. */
  terminalConnected: boolean;
  /**
   * DS-F881 terminals: several doors, reached over their own API. The member screens
   * use their own access manager for these; everything else treats them like any
   * networked terminal.
   */
  isDsf881: boolean;
  loading: boolean;
}

const EVENT = "access-device-config-updated";

/**
 * Fired in this window when access methods are set, removed or cancelled from the
 * app. Card and PIN take effect without the terminal reporting anything back, so
 * without this the member list would not know until it was reopened.
 */
export const CREDENTIALS_CHANGED_EVENT = "device:credentials-changed";

export function notifyCredentialsChanged(): void {
  window.dispatchEvent(new CustomEvent(CREDENTIALS_CHANGED_EVENT));
}

/** Tells open screens to re-read the device config after it is saved in Settings. */
export function notifyAccessDeviceChanged(): void {
  window.dispatchEvent(new CustomEvent(EVENT));
}

/**
 * Fallback re-read. The backend watchdog announces `device:offline` / `device:online`
 * within seconds of the state flipping, so this only matters if an event is missed.
 */
const REFRESH_INTERVAL_MS = 15_000;

/** Backend events that mean the terminal was just heard from, or just went quiet. */
const LIVE_EVENTS = ["device:online", "device:offline", "device:queue", "attendance:result"];

export function useActiveAccessDevice(): ActiveAccessDevice {
  const [state, setState] = useState<ActiveAccessDevice>({
    kind: "zk9500",
    terminalSelected: false,
    terminalActive: false,
    terminalConnected: false,
    isDsf881: false,
    loading: true,
  });

  useEffect(() => {
    let cancelled = false;

    const load = async () => {
      try {
        const cfg = await deviceConfigGet();
        if (cancelled) return;
        const selected = cfg.kind === "senseface7a" || cfg.kind === "dsf881";
        setState({
          kind: cfg.kind,
          terminalSelected: selected,
          terminalActive: selected && cfg.enabled,
          // The backend owns the connected window, so the flag, the gate and the
          // watchdog all agree.
          terminalConnected: selected && cfg.enabled && cfg.connected,
          isDsf881: cfg.kind === "dsf881",
          loading: false,
        });
      } catch {
        // No device row yet, or the backend is still starting. Fall back to the
        // USB reader, which is the historical behaviour.
        if (!cancelled) {
          setState({
            kind: "zk9500",
            terminalSelected: false,
            terminalActive: false,
            terminalConnected: false,
            isDsf881: false,
            loading: false,
          });
        }
      }
    };

    load();
    window.addEventListener(EVENT, load);

    // A terminal that dies sends nothing, so disconnection can only be noticed by
    // looking again; reconnection is picked up at once from the events below.
    const timer = window.setInterval(load, REFRESH_INTERVAL_MS);
    const unlisteners: Array<() => void> = [];
    for (const evt of LIVE_EVENTS) {
      listen(evt, () => load())
        .then((fn) => {
          if (cancelled) fn();
          else unlisteners.push(fn);
        })
        .catch(() => {
          /* the interval still catches changes */
        });
    }

    return () => {
      cancelled = true;
      window.removeEventListener(EVENT, load);
      window.clearInterval(timer);
      unlisteners.forEach((fn) => fn());
    };
  }, []);

  return state;
}

export interface AccessMethodDefinition {
  key: AccessMethodKind;
  label: string;
  description: string;
  /** True when the member must present themselves at the terminal to register it. */
  capturedAtTerminal: boolean;
}

/**
 * Face and fingerprint are captured at the terminal. Card and PIN are values the
 * app pushes onto the user record, so they take effect without the member ever
 * walking to the device — which also makes them the only methods that can be
 * granted while the terminal is offline.
 */
export const TERMINAL_ACCESS_METHODS: AccessMethodDefinition[] = [
  {
    key: "face",
    label: "Face",
    description: "Member registers their face at the terminal",
    capturedAtTerminal: true,
  },
  {
    key: "finger",
    label: "Fingerprint",
    description: "Member registers a finger at the terminal",
    capturedAtTerminal: true,
  },
  {
    key: "card",
    label: "RFID Card",
    description: "Card number entered here and pushed to the terminal",
    capturedAtTerminal: false,
  },
  {
    key: "password",
    label: "PIN",
    description: "Numeric code entered on the terminal keypad",
    capturedAtTerminal: false,
  },
];

export function accessMethodLabel(method: string, fingerIndex = 0): string {
  const def = TERMINAL_ACCESS_METHODS.find((m) => m.key === method);
  if (!def) return method;
  if (method === "finger") return `${def.label} ${fingerIndex + 1}`;
  return def.label;
}

/** A four-digit PIN, proposed when the method is ticked. Staff can overwrite it. */
export function generatePin(): string {
  const value = Math.floor(Math.random() * 10000);
  return value.toString().padStart(4, "0");
}

/**
 * Who the terminal actually holds credentials for.
 *
 * With a door terminal the templates live on the device, so the local
 * `has_fingerprint` column — which only ever described the USB reader — reports
 * everyone as un-enrolled. Shared by the member and staff lists so the two cannot
 * drift into answering the same question differently.
 */
export function useDeviceEnrolledIds(subjectType: DeviceSubjectType): Set<number> {
  const { terminalSelected } = useActiveAccessDevice();
  const [ids, setIds] = useState<Set<number>>(new Set());

  useEffect(() => {
    if (!terminalSelected) {
      setIds(new Set());
      return;
    }
    let cancelled = false;
    const load = async () => {
      try {
        const found = await deviceEnrolledSubjectIds(subjectType);
        if (!cancelled) setIds(new Set(found));
      } catch {
        /* the badge is advisory; failure should not disturb the list */
      }
    };
    load();

    // Enrolment happens in a modal over these lists, so without this the badge would
    // still read "Not Enrolled" for the person who just finished enrolling.
    const unlisteners: Array<() => void> = [];
    for (const evt of ["device:enroll_result", "device:command_result"]) {
      listen(evt, () => load())
        .then((fn) => (cancelled ? fn() : unlisteners.push(fn)))
        .catch(() => {
          /* live updates are a nicety; the initial load already ran */
        });
    }
    // Card, PIN and removals made in this window.
    window.addEventListener(CREDENTIALS_CHANGED_EVENT, load);

    return () => {
      cancelled = true;
      unlisteners.forEach((fn) => fn());
      window.removeEventListener(CREDENTIALS_CHANGED_EVENT, load);
    };
  }, [terminalSelected, subjectType]);

  return ids;
}

/**
 * Face and fingerprint registrations per person, for the list icons.
 *
 * Cheap by construction: one grouped query when the list opens, then again only when
 * a credential can have changed (an enrolment result, a confirmed command, or a
 * card/PIN/removal made here). Nothing polls. Rows are looked up by id in a Map, so
 * rendering the icons costs nothing per row.
 */
export function useDeviceBiometrics(subjectType: DeviceSubjectType): Map<number, DeviceBiometricSummary> {
  const { terminalSelected } = useActiveAccessDevice();
  const [byId, setById] = useState<Map<number, DeviceBiometricSummary>>(new Map());

  useEffect(() => {
    if (!terminalSelected) {
      setById(new Map());
      return;
    }
    let cancelled = false;
    // Several events can land together (result + confirmation); collapse them into
    // one query instead of one per event.
    let timer: number | undefined;
    const load = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(async () => {
        try {
          const rows = await deviceBiometricSummary(subjectType);
          if (!cancelled) setById(new Map(rows.map((r) => [r.id, r])));
        } catch {
          /* the icons are advisory; failure should not disturb the list */
        }
      }, 150);
    };
    load();

    const unlisteners: Array<() => void> = [];
    for (const evt of ["device:enroll_result", "device:command_result"]) {
      listen(evt, load)
        .then((fn) => (cancelled ? fn() : unlisteners.push(fn)))
        .catch(() => {});
    }
    window.addEventListener(CREDENTIALS_CHANGED_EVENT, load);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
      unlisteners.forEach((fn) => fn());
      window.removeEventListener(CREDENTIALS_CHANGED_EVENT, load);
    };
  }, [terminalSelected, subjectType]);

  return byId;
}

/**
 * Who the terminal has confirmed holding, from the roster it reported.
 *
 * Distinct from [`useDeviceEnrolledIds`]: that answers "has the device captured a
 * face or finger", this answers "does the device know this person exists at all". A
 * member can be on the terminal with no biometrics yet, and one whose record never
 * arrived cannot get in however many credentials the app thinks they have.
 */
export function useDeviceOnDeviceIds(subjectType: DeviceSubjectType): {
  ids: Set<number>;
  known: boolean;
} {
  const { terminalSelected } = useActiveAccessDevice();
  const [ids, setIds] = useState<Set<number>>(new Set());
  // Until the terminal has answered once, absence proves nothing - flagging every
  // member as missing would be alarming and wrong.
  const [known, setKnown] = useState(false);

  useEffect(() => {
    if (!terminalSelected) {
      setIds(new Set());
      setKnown(false);
      return;
    }
    let cancelled = false;
    const load = async () => {
      try {
        const found = await deviceOnDeviceSubjectIds(subjectType);
        if (cancelled) return;
        setIds(new Set(found));
        setKnown(found.length > 0);
      } catch {
        /* the badge is advisory; failure should not disturb the list */
      }
    };
    load();

    // Confirmed commands and roster answers are what change who the terminal holds.
    const unlisteners: Array<() => void> = [];
    for (const evt of ["device:command_result", "device:roster", "device:queue"]) {
      listen(evt, () => load())
        .then((fn) => (cancelled ? fn() : unlisteners.push(fn)))
        .catch(() => {});
    }

    return () => {
      cancelled = true;
      unlisteners.forEach((fn) => fn());
    };
  }, [terminalSelected, subjectType]);

  return { ids, known };
}

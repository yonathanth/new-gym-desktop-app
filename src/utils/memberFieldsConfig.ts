import { auditNote } from "../api/tauri";
export interface OptionalMemberFieldsConfig {
  dateOfBirth: boolean;
  gender: boolean;
  bloodType: boolean;
  age: boolean;
  height: boolean;
  telegramUsername: boolean;
  objective: boolean;
  remark: boolean;
  fingerprint: boolean;
  healthMetrics: boolean;
  trainer: boolean;
  registrationFee: boolean;
  heardFrom: boolean;
}

export type OptionalFieldKey = keyof OptionalMemberFieldsConfig;

export interface FieldDefinition {
  key: OptionalFieldKey;
  label: string;
  category: "Demographics & Profile" | "Biometrics & Health" | "Add-Ons & Messaging";
  description: string;
}

export const OPTIONAL_FIELDS_DEFINITIONS: FieldDefinition[] = [
  {
    key: "dateOfBirth",
    label: "Date of Birth",
    category: "Demographics & Profile",
    description: "Member's birthdate (supports Gregorian & Ethiopian calendar)",
  },
  {
    key: "gender",
    label: "Gender",
    category: "Demographics & Profile",
    description: "Male or Female selection for demographic tracking",
  },
  {
    key: "age",
    label: "Age",
    category: "Demographics & Profile",
    description: "Direct numerical age input",
  },
  {
    key: "height",
    label: "Height",
    category: "Demographics & Profile",
    description: "Member's height in centimeters or feet",
  },
  {
    key: "bloodType",
    label: "Blood Type",
    category: "Demographics & Profile",
    description: "Emergency medical blood group (A+, B+, O+, AB, etc.)",
  },
  {
    key: "telegramUsername",
    label: "Telegram Username",
    category: "Demographics & Profile",
    description: "@handle for direct messaging or social engagement",
  },
  {
    key: "objective",
    label: "Fitness Objective",
    category: "Demographics & Profile",
    description: "Primary gym goal (Weight loss, Muscle gain, Endurance, etc.)",
  },
  {
    key: "remark",
    label: "Notes / Remarks",
    category: "Demographics & Profile",
    description: "Free-form medical notes, injuries, or staff comments",
  },
  {
    key: "heardFrom",
    label: "How They Heard About Us",
    category: "Demographics & Profile",
    description: "TikTok, a friend, walking by… counted in Analytics → Members",
  },
  {
    // The storage key stays "fingerprint" deliberately: it is persisted in
    // localStorage and renaming it would silently reset the setting to off for every
    // gym that already configured it. Only the wording generalises.
    key: "fingerprint",
    label: "Access Methods",
    category: "Biometrics & Health",
    description:
      "Let staff register how a member gets in — face, fingerprint, card or PIN on a door terminal, or fingerprint capture on a USB reader",
  },
  {
    key: "healthMetrics",
    label: "Initial Health Metrics",
    category: "Biometrics & Health",
    description: "Initial body composition (Weight, BMI, Body Fat %, Muscle Mass, etc.)",
  },
  {
    key: "trainer",
    label: "Personal Trainer Add-On",
    category: "Add-Ons & Messaging",
    description: "Personal training package assignment and fee input",
  },
  {
    key: "registrationFee",
    label: "Registration Fee",
    category: "Add-Ons & Messaging",
    description: "One-time registration fee input on activation",
  },
];

/** The sources reception starts with for "How they heard about us"; Settings can change them. */
export const DEFAULT_HEARD_FROM_OPTIONS = [
  "TikTok",
  "Instagram",
  "Facebook",
  "Telegram",
  "Google / Website",
  "Friend or family",
  "Walked by / Signboard",
  "Other",
];

/** By default, all optional fields are false so registration is minimal & fast */
export const DEFAULT_OPTIONAL_FIELDS: OptionalMemberFieldsConfig = {
  dateOfBirth: false,
  gender: false,
  bloodType: false,
  age: false,
  height: false,
  telegramUsername: false,
  objective: false,
  remark: false,
  fingerprint: false,
  healthMetrics: false,
  trainer: false,
  registrationFee: false,
  heardFrom: false,
};

const STORAGE_KEY = "member_optional_fields_config";
const HEARD_FROM_KEY = "member_heard_from_options";

/** What reception can pick for "How they heard about us", in order. */
export function getHeardFromOptions(): string[] {
  try {
    const list: unknown = JSON.parse(localStorage.getItem(HEARD_FROM_KEY) ?? "null");
    if (Array.isArray(list)) {
      const clean = list.filter((o): o is string => typeof o === "string" && o.trim() !== "");
      if (clean.length > 0) return clean;
    }
  } catch {
    // Unreadable: fall back to the defaults.
  }
  return [...DEFAULT_HEARD_FROM_OPTIONS];
}

/** Members keep the answer they were saved with, even when its option is removed. */
export function saveHeardFromOptions(options: string[], change: string): void {
  localStorage.setItem(HEARD_FROM_KEY, JSON.stringify(options));
  auditNote("settings", `"How they heard about us" options: ${change}`);
}

export function getMemberFieldsConfig(): OptionalMemberFieldsConfig {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { ...DEFAULT_OPTIONAL_FIELDS };
    const parsed = JSON.parse(raw);
    return {
      ...DEFAULT_OPTIONAL_FIELDS,
      ...parsed,
    };
  } catch {
    return { ...DEFAULT_OPTIONAL_FIELDS };
  }
}

export function saveMemberFieldsConfig(config: OptionalMemberFieldsConfig): void {
  // Which fields changed, so the audit line is readable.
  const before = getMemberFieldsConfig() as unknown as Record<string, boolean>;
  const after = config as unknown as Record<string, boolean>;
  const changed = Object.keys(after).filter((k) => before[k] !== after[k]);
  localStorage.setItem(STORAGE_KEY, JSON.stringify(config));
  if (changed.length > 0) {
    auditNote(
      "settings",
      `Member form fields: ${changed.map((k) => `${k} ${after[k] ? "on" : "off"}`).join(", ")}`
    );
  }
  window.dispatchEvent(new CustomEvent("member-fields-config-updated", { detail: config }));
}

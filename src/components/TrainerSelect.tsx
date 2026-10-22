import { useEffect, useState } from "react";
import { staffActivePeople, staffTrainers, type PersonRefDto } from "../api/tauri";

/**
 * The trainer list is small and changes rarely, so it is fetched once per app
 * session and shared by every picker, instead of once per form that opens.
 */
const cache: { trainers?: Promise<PersonRefDto[]>; everyone?: Promise<PersonRefDto[]> } = {};

/** Call after staff or roles change so the next picker sees the new list. */
export function invalidateTrainerCache(): void {
  cache.trainers = undefined;
  cache.everyone = undefined;
}

function load(source: "trainers" | "everyone"): Promise<PersonRefDto[]> {
  if (!cache[source]) {
    cache[source] = (source === "trainers" ? staffTrainers() : staffActivePeople()).catch((e) => {
      cache[source] = undefined;
      throw e;
    });
  }
  return cache[source]!;
}

const SELECT_STYLE: React.CSSProperties = {
  background: "var(--c-0c0c0e)",
  borderColor: "var(--c-27272e)",
  fontSize: 13,
};

/**
 * Optional trainer picker.
 *
 * `source="trainers"` offers staff whose role is marked as a trainer role;
 * `source="everyone"` offers all active staff. With `allowCustom`, a name that is
 * not on the staff list can be typed instead (a visiting instructor at a drop-in).
 */
export default function TrainerSelect({
  value,
  onChange,
  source = "trainers",
  allowCustom = false,
  customName = "",
  onCustomNameChange,
  placeholder = "No trainer",
  style,
}: {
  value: number | null;
  onChange: (staffId: number | null) => void;
  source?: "trainers" | "everyone";
  allowCustom?: boolean;
  customName?: string;
  onCustomNameChange?: (name: string) => void;
  placeholder?: string;
  style?: React.CSSProperties;
}) {
  const [people, setPeople] = useState<PersonRefDto[]>([]);
  const [typing, setTyping] = useState(allowCustom && !value && customName.trim() !== "");

  useEffect(() => {
    let cancelled = false;
    load(source)
      .then((list) => !cancelled && setPeople(list))
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [source]);

  if (typing) {
    return (
      <div style={{ display: "flex", gap: 6, ...style }}>
        <input
          className="input"
          autoFocus
          placeholder="Trainer's name"
          value={customName}
          onChange={(e) => onCustomNameChange?.(e.target.value)}
          style={{ ...SELECT_STYLE, flex: 1 }}
        />
        <button
          type="button"
          className="button ghost"
          onClick={() => {
            onCustomNameChange?.("");
            setTyping(false);
          }}
          style={{ fontSize: 12, padding: "4px 10px" }}
          title="Pick from staff instead"
        >
          Staff list
        </button>
      </div>
    );
  }

  // A trainer assigned earlier who has since left is still shown, not silently cleared.
  const missing = value != null && !people.some((p) => p.id === value);

  return (
    <select
      className="select"
      value={value ?? ""}
      onChange={(e) => {
        const v = e.target.value;
        if (v === "__custom__") {
          onChange(null);
          setTyping(true);
          return;
        }
        onChange(v === "" ? null : Number(v));
      }}
      style={{ ...SELECT_STYLE, ...style }}
    >
      <option value="">{placeholder}</option>
      {missing && <option value={value!}>Staff #{value} (no longer listed)</option>}
      {people.map((p) => (
        <option key={p.id} value={p.id}>
          {p.full_name}
          {source === "everyone" && p.role ? ` · ${p.role}` : ""}
        </option>
      ))}
      {allowCustom && <option value="__custom__">Someone else (type a name)…</option>}
    </select>
  );
}

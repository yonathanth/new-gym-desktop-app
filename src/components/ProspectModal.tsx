import { useEffect, useRef, useState } from "react";
import {
  potentialCustomerCreate,
  potentialCustomerUpdate,
  type LeadInput,
  type PotentialCustomerDto,
  type ServiceDto,
} from "../api/tauri";
import { ErrorBanner, ModalShell, UI } from "./ui/PageKit";

const OBJECTIVES = [
  "Weight Loss",
  "Muscle Gain",
  "Weight Gain",
  "Endurance",
  "Speed",
  "Strength / Power",
  "Cardiovascular Development (Strengthening heart & breathing capacity)",
  "Others",
];

const label: React.CSSProperties = { display: "block", fontSize: 12.5, fontWeight: 600, color: UI.text3, marginBottom: 6 };

/**
 * Adds a prospect at the desk, or edits one. "Save & convert" hands the saved
 * prospect straight to the member form, for walk-ins who decide on the spot.
 */
export default function ProspectModal({
  prospect,
  services,
  onClose,
  onSaved,
}: {
  /** Omit to add a new prospect. */
  prospect?: PotentialCustomerDto | null;
  services: ServiceDto[];
  onClose: () => void;
  onSaved: (saved: PotentialCustomerDto, then: "close" | "convert") => void;
}) {
  const editing = Boolean(prospect);
  const [name, setName] = useState(prospect?.full_name ?? "");
  const [phone, setPhone] = useState(prospect?.phone_number ?? "");
  const [email, setEmail] = useState(prospect?.email ?? "");
  const [serviceId, setServiceId] = useState<number | "">(prospect?.service_id ?? "");
  const [age, setAge] = useState(prospect?.age != null ? String(prospect.age) : "");
  const [height, setHeight] = useState(prospect?.height ?? "");
  const [telegram, setTelegram] = useState(prospect?.telegram_username ?? "");
  const [objective, setObjective] = useState(prospect?.objective ?? "");
  const [notes, setNotes] = useState(prospect?.notes ?? "");
  const [more, setMore] = useState(Boolean(prospect?.age || prospect?.height || prospect?.telegram_username || prospect?.email));
  const [saving, setSaving] = useState<null | "close" | "convert">(null);
  const [error, setError] = useState<string | null>(null);
  const nameRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    nameRef.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onClose]);

  const activeServices = services.filter((s) => s.status === "active" || s.id === prospect?.service_id);

  const submit = async (then: "close" | "convert") => {
    if (!name.trim()) return setError("Enter the prospect's name.");
    if (!phone.trim()) return setError("Enter a phone number so the desk can follow up.");
    const ageNum = age.trim() ? parseInt(age, 10) : null;
    if (ageNum != null && (!Number.isFinite(ageNum) || ageNum < 1 || ageNum > 120)) return setError("Age must be between 1 and 120.");
    const input: LeadInput = {
      full_name: name.trim(),
      phone_number: phone.trim(),
      email: email.trim() || null,
      service_id: serviceId === "" ? null : serviceId,
      notes: notes.trim() || null,
      age: ageNum,
      height: height.trim() || null,
      telegram_username: telegram.trim() || null,
      remark: prospect?.remark ?? null,
      objective: objective || null,
    };
    setSaving(then);
    setError(null);
    try {
      const saved = prospect ? await potentialCustomerUpdate(prospect.id, input) : await potentialCustomerCreate(input);
      onSaved(saved, then);
    } catch (e: any) {
      setError(e?.message || (typeof e === "string" ? e : "Could not save the prospect"));
      setSaving(null);
    }
  };

  return (
    <ModalShell
      title={editing ? "Edit Prospect" : "Add Prospect"}
      sub={editing ? prospect!.full_name : "Someone who showed interest but hasn't joined yet"}
      onClose={onClose}
      width={540}
      footer={
        <>
          <button type="button" className="button ghost" onClick={onClose} disabled={saving !== null} style={{ padding: "8px 16px" }}>
            Cancel
          </button>
          <button type="button" className="button ghost" onClick={() => submit("close")} disabled={saving !== null} style={{ padding: "8px 16px" }}>
            {saving === "close" ? "Saving…" : editing ? "Save changes" : "Save prospect"}
          </button>
          <button type="button" className="button" onClick={() => submit("convert")} disabled={saving !== null} style={{ padding: "8px 18px", fontWeight: 700 }}>
            {saving === "convert" ? "Saving…" : "Save & convert to member"}
          </button>
        </>
      }
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          submit("close");
        }}
        style={{ display: "grid", gap: 14 }}
      >
        {error && <ErrorBanner>{error}</ErrorBanner>}

        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))", gap: 12 }}>
          <div>
            <label style={label}>Full name *</label>
            <input ref={nameRef} className="input" value={name} onChange={(e) => setName(e.target.value)} placeholder="e.g. Abebe Kebede" />
          </div>
          <div>
            <label style={label}>Phone number *</label>
            <input className="input" value={phone} onChange={(e) => setPhone(e.target.value)} placeholder="e.g. 0911 234 567" inputMode="tel" />
          </div>
        </div>

        <div>
          <label style={label}>Interested in</label>
          <select className="select" value={serviceId} onChange={(e) => setServiceId(e.target.value ? Number(e.target.value) : "")}>
            <option value="">Not decided yet</option>
            {activeServices.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name} · {s.period} days · {Number(s.price).toLocaleString()} ETB
              </option>
            ))}
          </select>
          <div style={{ fontSize: 11.5, color: UI.faint, marginTop: 4 }}>Pre-selects the plan when they convert.</div>
        </div>

        <div>
          <label style={label}>Notes</label>
          <textarea
            className="textarea"
            value={notes}
            onChange={(e) => setNotes(e.target.value)}
            rows={2}
            placeholder="e.g. Came in with a friend, wants to start next month, call after 5pm"
            style={{ resize: "vertical" }}
          />
        </div>

        <button
          type="button"
          onClick={() => setMore((v) => !v)}
          style={{ background: "none", border: "none", padding: 0, textAlign: "left", cursor: "pointer", fontSize: 12.5, fontWeight: 600, color: UI.text3 }}
        >
          {more ? "▾" : "▸"} More details <span style={{ color: UI.faint, fontWeight: 500 }}>(email, age, goal…)</span>
        </button>

        {more && (
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(150px, 1fr))", gap: 12 }}>
            <div style={{ gridColumn: "1 / -1" }}>
              <label style={label}>Email</label>
              <input className="input" type="email" value={email} onChange={(e) => setEmail(e.target.value)} placeholder="name@example.com" />
            </div>
            <div>
              <label style={label}>Age</label>
              <input className="input" type="number" min={1} max={120} value={age} onChange={(e) => setAge(e.target.value)} />
            </div>
            <div>
              <label style={label}>Height</label>
              <input className="input" value={height} onChange={(e) => setHeight(e.target.value)} placeholder="e.g. 175 cm" />
            </div>
            <div>
              <label style={label}>Telegram</label>
              <input className="input" value={telegram} onChange={(e) => setTelegram(e.target.value)} placeholder="@username" />
            </div>
            <div style={{ gridColumn: "1 / -1" }}>
              <label style={label}>Goal</label>
              <select className="select" value={objective} onChange={(e) => setObjective(e.target.value)}>
                <option value="">Not given</option>
                {OBJECTIVES.map((o) => (
                  <option key={o} value={o}>
                    {o}
                  </option>
                ))}
              </select>
            </div>
          </div>
        )}
        {/* Enter submits as a plain save. */}
        <button type="submit" style={{ display: "none" }} />
      </form>
    </ModalShell>
  );
}

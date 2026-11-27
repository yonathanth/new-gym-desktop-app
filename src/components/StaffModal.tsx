import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  staffCreate,
  staffUpdate,
  staffSetStatus,
  fingerprintEnrollRequest,
  fingerprintReloadTemplates,
  type StaffDto,
  type CreateStaffInput,
  type UpdateStaffInput,
  type StaffStatus,
} from "../api/tauri";
import AccessMethodsManager from "./AccessMethodsManager";
import PersonPhoto from "./PersonPhoto";

function staffInitials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  if (parts.length >= 2) return (parts[0][0] + parts[1][0]).toUpperCase();
  return (parts[0] ?? "S").slice(0, 2).toUpperCase();
}
import { invalidateTrainerCache } from "./TrainerSelect";
import { staffRoleList, type StaffRoleDto } from "../api/tauri";
import { useActiveAccessDevice } from "../utils/accessDevice";

export default function StaffModal({
  open,
  onClose,
  initial,
  onSaved,
}: {
  open: boolean;
  onClose: () => void;
  initial?: StaffDto | null;
  onSaved?: (s: StaffDto) => void;
}) {
  const [fullName, setFullName] = useState("");
  const [phoneNumber, setPhoneNumber] = useState("");
  const [role, setRole] = useState("");
  const [roles, setRoles] = useState<StaffRoleDto[]>([]);

  useEffect(() => {
    if (!open) return;
    staffRoleList().then(setRoles).catch(() => setRoles([]));
  }, [open]);
  const [expectedCheckInBy, setExpectedCheckInBy] = useState("");
  const { terminalSelected } = useActiveAccessDevice();
  // Registration first, enrolment second - the device user record needs the staff
  // id before the terminal has anything to attach a face to.
  const [enrollTarget, setEnrollTarget] = useState<{ id: number; name: string } | null>(null);
  const [staffStatus, setStaffStatus] = useState<StaffStatus>("active");
  const [statusSaving, setStatusSaving] = useState(false);
  const [fingerprintTemplate, setFingerprintTemplate] = useState<string | null>(null);
  const [enrollingFingerprint, setEnrollingFingerprint] = useState(false);
  const [enrollmentStatus, setEnrollmentStatus] = useState("");
  const [enrollmentError, setEnrollmentError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (open && initial) {
      setFullName(initial.full_name);
      setPhoneNumber(initial.phone_number ?? "");
      setRole(initial.role ?? "");
      setExpectedCheckInBy(initial.expected_check_in_by ?? "");
      setStaffStatus(initial.status ?? "active");
      setFingerprintTemplate(null);
    } else if (open && !initial) {
      setFullName("");
      setPhoneNumber("");
      setRole("");
      setExpectedCheckInBy("");
      setStaffStatus("active");
      setFingerprintTemplate(null);
    }
    setEnrollmentStatus("");
    setEnrollmentError(null);
    setError(null);
  }, [open, initial]);

  useEffect(() => {
    if (!open) return;
    let unlistenEnrollResult: (() => void) | null = null;
    let unlistenEnrollError: (() => void) | null = null;
    let unlistenEnrollProgress: (() => void) | null = null;

    (async () => {
      try {
        unlistenEnrollResult = await listen<{ template: string; quality?: number }>(
          "fingerprint:enroll_result",
          (event) => {
            setFingerprintTemplate(event.payload.template);
            setEnrollmentStatus("Fingerprint enrolled successfully.");
            setEnrollingFingerprint(false);
            setEnrollmentError(null);
          }
        );
        unlistenEnrollError = await listen<{ message: string }>(
          "fingerprint:enroll_error",
          (event) => {
            setEnrollmentError(event.payload.message);
            setEnrollingFingerprint(false);
            setEnrollmentStatus("");
          }
        );
        unlistenEnrollProgress = await listen<{ step: number; total: number }>(
          "fingerprint:enroll_progress",
          (event) => {
            setEnrollmentStatus(`Scanning step ${event.payload.step} of ${event.payload.total}...`);
            setEnrollmentError(null);
          }
        );
      } catch (e) {
        console.error("StaffModal fingerprint listeners:", e);
      }
    })();

    return () => {
      unlistenEnrollResult?.();
      unlistenEnrollError?.();
      unlistenEnrollProgress?.();
    };
  }, [open]);

  async function handleFingerprintEnroll() {
    setEnrollingFingerprint(true);
    setEnrollmentError(null);
    setEnrollmentStatus("Starting fingerprint enrollment...");
    try {
      const success = await fingerprintEnrollRequest();
      if (!success) {
        setEnrollmentError("Failed to start enrollment. Check if the scanner is connected.");
        setEnrollingFingerprint(false);
        setEnrollmentStatus("");
      }
    } catch (e: unknown) {
      setEnrollmentError(e instanceof Error ? e.message : "Failed to start fingerprint enrollment");
      setEnrollingFingerprint(false);
      setEnrollmentStatus("");
    }
  }

  async function handleSave() {
    const name = fullName.trim();
    if (!name) {
      setError("Full name is required");
      return;
    }
    // Required for new staff; an older record without one can still be saved.
    if (!initial && !role.trim()) {
      setError("Choose a role or position");
      return;
    }
    setSaving(true);
    setError(null);
    try {
      const templateBytes =
        fingerprintTemplate != null
          ? Array.from(atob(fingerprintTemplate), (c) => c.charCodeAt(0))
          : null;

      if (initial) {
        const input: UpdateStaffInput = {
          full_name: name,
          phone_number: phoneNumber.trim() || null,
          role: role.trim() || null,
          ...(templateBytes !== null && { fingerprint_template: templateBytes }),
          expected_check_in_by: expectedCheckInBy.trim() || null,
        };
        const updated = await staffUpdate(initial.id, input);
        invalidateTrainerCache();
        onSaved?.(updated);
        if (terminalSelected) {
          setEnrollTarget({ id: updated.id, name: updated.full_name });
          setSaving(false);
          return;
        }
      } else {
        const input: CreateStaffInput = {
          full_name: name,
          phone_number: phoneNumber.trim() || null,
          role: role.trim() || null,
          fingerprint_template: templateBytes,
          expected_check_in_by: expectedCheckInBy.trim() || null,
        };
        const created = await staffCreate(input);
        invalidateTrainerCache();
        onSaved?.(created);
        if (terminalSelected) {
          setEnrollTarget({ id: created.id, name: created.full_name });
          setSaving(false);
          return;
        }
      }
      try {
        await fingerprintReloadTemplates();
      } catch {
        // best effort
      }
      onClose();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Failed to save staff");
    } finally {
      setSaving(false);
    }
  }

  if (!open) return null;

  // The staff row now exists, so enrolment can run — same flow members get, rather
  // than asking the operator to save, close and reopen.
  if (enrollTarget) {
    return (
      <div className="modal-backdrop">
        <div
          className="modal"
          onClick={(e) => e.stopPropagation()}
          style={{
            background: "var(--c-141417)",
            borderRadius: 12,
            border: "1px solid var(--c-27272e)",
            padding: 24,
            maxWidth: 560,
            width: "90%",
            maxHeight: "90vh",
            overflowY: "auto",
            boxShadow: "0 16px 40px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
          }}
        >
          <h3 style={{ margin: "0 0 6px", fontSize: 17, fontWeight: 700, color: "var(--c-ffffff)" }}>
            {enrollTarget.name} saved
          </h3>
          <p style={{ margin: "0 0 16px", fontSize: 12, color: "var(--c-94a3b8)", lineHeight: 1.6 }}>
            Register access methods one at a time. Press Enroll, send them to the
            terminal, and wait for the tick before starting the next.
          </p>

          <AccessMethodsManager
            subjectType="staff"
            subjectId={enrollTarget.id}
            personName={enrollTarget.name}
          />

          <div style={{ display: "flex", justifyContent: "flex-end", marginTop: 20 }}>
            <button
              type="button"
              className="button"
              onClick={() => {
                setEnrollTarget(null);
                onClose();
              }}
              style={{ fontSize: 13 }}
            >
              Done
            </button>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal"
        onClick={(e) => e.stopPropagation()}
        style={{
          background: "var(--c-141417)",
          borderRadius: 12,
          border: "1px solid var(--c-27272e)",
          padding: 24,
          maxWidth: 460,
          width: "90%",
          boxShadow: "0 16px 40px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 12, margin: "0 0 16px 0" }}>
          {initial && (
            <PersonPhoto
              subjectType="staff"
              subjectId={initial.id}
              fallback={staffInitials(initial.full_name)}
              size={44}
            />
          )}
          <h3 style={{ margin: 0, fontSize: 17, fontWeight: 700, color: "var(--c-ffffff)" }}>
            {initial ? "Edit Staff Member" : "Add Staff Member"}
          </h3>
        </div>

        <div style={{ display: "flex", flexDirection: "column", gap: 12, marginBottom: 20 }}>
          <div>
            <label className="label" style={{ display: "block", marginBottom: 4 }}>
              Full Name *
            </label>
            <input
              className="input"
              value={fullName}
              onChange={(e) => setFullName(e.target.value)}
              placeholder="Full name"
              style={{ width: "100%", background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
            />
          </div>
          <div>
            <label className="label" style={{ display: "block", marginBottom: 4 }}>
              Phone Number (optional)
            </label>
            <input
              className="input"
              value={phoneNumber}
              onChange={(e) => setPhoneNumber(e.target.value)}
              placeholder="09xxxxxxxx"
              style={{ width: "100%", background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
            />
          </div>
          {/*
            Employment status revokes door access without deleting the person.
            Deleting was previously the only way to stop someone getting in, and it
            takes their attendance history and the audit trail with it.
          */}
          {initial && (
            <div>
              <label className="label" style={{ display: "block", marginBottom: 4 }}>
                Employment Status
              </label>
              <select
                className="input"
                value={staffStatus}
                disabled={statusSaving}
                onChange={async (e) => {
                  const next = e.target.value as StaffStatus;
                  const previous = staffStatus;
                  setStaffStatus(next);
                  setStatusSaving(true);
                  setError(null);
                  try {
                    const updated = await staffSetStatus(initial.id, next);
                    onSaved?.(updated);
                  } catch (err: unknown) {
                    setStaffStatus(previous);
                    setError(
                      err instanceof Error ? err.message : "Could not change status"
                    );
                  } finally {
                    setStatusSaving(false);
                  }
                }}
                style={{ width: "100%", background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
              >
                <option value="active">Active</option>
                <option value="suspended">Suspended — cannot enter</option>
                <option value="terminated">Terminated — cannot enter</option>
              </select>
              <div style={{ fontSize: 11, color: "var(--c-94a3b8)", marginTop: 4 }}>
                {staffStatus === "active"
                  ? "Can enter using any registered access method."
                  : "Access revoked at the terminal. Attendance history is kept."}
              </div>
            </div>
          )}

          <div>
            <label className="label" style={{ display: "block", marginBottom: 4 }}>
              Role / Position{!initial && " *"}
            </label>
            {(() => {
              // An older record may hold a role typed before the list existed; it stays
              // selectable so saving an edit never changes it by accident.
              const known = roles.some((r) => r.name.toLowerCase() === role.trim().toLowerCase());
              const legacy = role.trim() !== "" && !known;
              return (
                <select
                  className="select"
                  value={legacy ? role : roles.find((r) => r.name.toLowerCase() === role.trim().toLowerCase())?.name ?? ""}
                  onChange={(e) => setRole(e.target.value)}
                  style={{ width: "100%", background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                >
                  <option value="">{initial ? "No role" : "Choose a role…"}</option>
                  {legacy && <option value={role}>{role} (not in the list)</option>}
                  {roles.map((r) => (
                    <option key={r.id} value={r.name}>
                      {r.name}
                      {r.is_trainer ? " · trainer" : ""}
                    </option>
                  ))}
                </select>
              );
            })()}
            <div style={{ fontSize: 11, color: "var(--c-64748b)", marginTop: 4 }}>
              A fixed list. Only Trainers can be assigned to members.
            </div>
          </div>
          <div>
            <label className="label" style={{ display: "block", marginBottom: 4 }}>
              Expected Check-in By (optional)
            </label>
            <input
              type="time"
              className="input"
              value={expectedCheckInBy}
              onChange={(e) => setExpectedCheckInBy(e.target.value)}
              style={{ width: "100%", background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
            />
            <div style={{ fontSize: 11, color: "var(--c-94a3b8)", marginTop: 4 }}>
              Scanning after this scheduled time marks the attendance as late.
            </div>
          </div>

          {/*
            With a door terminal the credentials live on the device, exactly as for
            members. Enrolment needs the staff row to exist first — it supplies the
            device PIN — so a new staff member gets the post-save step, while an
            existing one is enrolled right here without editing anything else.
          */}
          {terminalSelected && (
            <div
              style={{
                padding: 14,
                background: "var(--c-0c0c0e)",
                borderRadius: 8,
                border: "1px solid var(--c-27272e)",
              }}
            >
              <div style={{ fontWeight: 600, fontSize: 13, color: "var(--c-ffffff)", marginBottom: 8 }}>
                Access Methods
              </div>
              {initial ? (
                <AccessMethodsManager
                  subjectType="staff"
                  subjectId={initial.id}
                  personName={initial.full_name}
                />
              ) : (
                <div style={{ fontSize: 12, color: "var(--c-94a3b8)", lineHeight: 1.6 }}>
                  Face, fingerprints, card and PIN are registered after saving, one at a
                  time, so you can confirm each one worked before moving on.
                </div>
              )}
            </div>
          )}

          <div
            style={{
              padding: 14,
              background: "var(--c-0c0c0e)",
              borderRadius: 8,
              border: "1px solid var(--c-27272e)",
              display: terminalSelected ? "none" : undefined,
            }}
          >
            <div style={{ fontWeight: 600, fontSize: 13, color: "var(--c-ffffff)", marginBottom: 8 }}>Biometric Fingerprint</div>
            {initial?.has_fingerprint && !fingerprintTemplate ? (
              <div style={{ fontSize: 12, color: "var(--c-94a3b8)", marginBottom: 8 }}>
                Staff member already has a fingerprint on file. Re-register to overwrite.
              </div>
            ) : null}
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
              <button
                className="button"
                onClick={handleFingerprintEnroll}
                disabled={enrollingFingerprint}
                style={{ fontSize: 12, padding: "7px 14px" }}
              >
                {fingerprintTemplate ? "Re-register Fingerprint" : "Register Fingerprint"}
              </button>
              {fingerprintTemplate && (
                <button
                  className="button ghost"
                  onClick={() => {
                    setFingerprintTemplate(null);
                    setEnrollmentStatus("");
                    setEnrollmentError(null);
                  }}
                  style={{ fontSize: 12, padding: "7px 12px" }}
                >
                  Clear
                </button>
              )}
            </div>
            {enrollmentStatus && (
              <div style={{ fontSize: 12, marginTop: 8, color: "var(--c-fbbf24)" }}>
                {enrollmentStatus}
              </div>
            )}
            {enrollmentError && (
              <div style={{ fontSize: 12, marginTop: 8, color: "var(--c-f87171)" }}>
                {enrollmentError}
              </div>
            )}
            {fingerprintTemplate && !enrollmentError && (
              <div style={{ fontSize: 12, marginTop: 8, color: "var(--c-4ade80)", fontWeight: 600 }}>
                Fingerprint captured successfully. Click Save to apply.
              </div>
            )}
          </div>
        </div>

        {error && (
          <div style={{ marginBottom: 12, padding: "8px 12px", background: "rgba(239, 68, 68, 0.1)", border: "1px solid rgba(239, 68, 68, 0.3)", borderRadius: 6, color: "var(--c-f87171)", fontSize: 13 }}>
            {error}
          </div>
        )}

        <div style={{ display: "flex", gap: 10, justifyContent: "flex-end", marginTop: 16 }}>
          <button className="button ghost" onClick={onClose} style={{ fontSize: 13, padding: "8px 16px" }}>
            Cancel
          </button>
          <button className="button" onClick={handleSave} disabled={saving} style={{ fontSize: 13, padding: "8px 18px", fontWeight: 600 }}>
            {saving ? "Saving..." : "Save Staff"}
          </button>
        </div>
      </div>
    </div>
  );
}

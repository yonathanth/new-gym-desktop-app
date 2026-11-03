import PlanChangePolicyCard from "../components/PlanChangePolicyCard";
import UserPermissionsModal from "../components/UserPermissionsModal";
import SettingToggleCard from "../components/SettingToggleCard";
import { clockCheck, clockCheckSetEnabled, settingsUpdateGroupAssign, settingsUpdateRelink } from "../api/tauri";
import { useCallback, useEffect, useState } from "react";
import { useCalendar } from "../CalendarContext";
import { useAuth } from "../AuthContext";
import {
  licenseStatus,
  userList,
  userCreate,
  userUpdate,
  userDelete,
  userUpdateSelf,
  isDefaultAccount,
  isDefaultAdmin,
  type UserDto,
  exportData,
  importData,
  paymentMethodList,
  paymentMethodCreate,
  paymentMethodUpdate,
  paymentMethodDelete,
  incomeCategoryList,
  incomeCategoryCreate,
  incomeCategoryUpdate,
  incomeCategoryDelete,
  expenseCategoryList,
  expenseCategoryCreate,
  expenseCategoryUpdate,
  expenseCategoryDelete,
  syncConfigGet,
  syncConfigUpdate,
  syncTestConnection,
  syncTrigger,
  syncResendAll,
  syncStatus,
  smsConfigGet,
  smsConfigUpdate,
  settingsGet,
  settingsUpdateAttendanceSessionTimeout,
  settingsUpdateTrainerAddOnDefault,
  settingsUpdateRegistrationFeeDefault,
  type ExportBundleV1,
  type PaymentMethodDto,
  type IncomeCategoryDto,
  type ExpenseCategoryDto,
  type SyncStatus,
} from "../api/tauri";
import { save, open } from "@tauri-apps/plugin-dialog";
import { writeTextFile, readTextFile } from "@tauri-apps/plugin-fs";
import FinancialSettingsSection from "../components/FinancialSettingsSection";
import FinanceCutsSettingsSection from "../components/FinanceCutsSettingsSection";
import FinanceResetSection from "../components/FinanceResetSection";
import HealthMetricsSettingsSection from "../components/HealthMetricsSettingsSection";
import MemberFieldsSettingsSection from "../components/MemberFieldsSettingsSection";
import DeviceSettingsSection from "../components/DeviceSettingsSection";
import {
  setAttendanceSessionTrackingEnabled,
  useAttendanceSessionTracking,
} from "../utils/attendanceSessionConfig";
import {
  setAddonSubscriptionsEnabled,
  useAddonSubscriptions,
} from "../utils/addonSubscriptionsConfig";



type SettingsTab =
  | "general"
  | "finance"
  | "sms"
  | "sync"
  | "device"
  | "account"
  | "security"
  | "health_metrics";

interface TabItem {
  id: SettingsTab;
  label: string;
}

/** How each role is named and coloured wherever it is shown to a person. */
const ROLE_LABEL: Record<string, string> = {
  admin: "Manager",
  supervisor: "Supervisor",
  staff: "Staff",
  root: "Developer",
};

const ROLE_COLOUR: Record<string, string> = {
  admin: "var(--c-4ade80)",
  supervisor: "var(--c-fbbf24)",
  staff: "var(--c-38bdf8)",
  root: "var(--c-f87171)",
};

export default function SettingsPage({ initialTab }: { initialTab?: SettingsTab }) {
  const { mode, setMode, loading: calendarLoading } = useCalendar();
  const { currentUser, isManager, can, setCurrentUser } = useAuth();
  const canManageStaff = can("users.manage");

  // Active Tab
  const [activeTab, setActiveTab] = useState<SettingsTab>(initialTab || "general");
  const [toastMessage, setToastMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<boolean>(false);

  // Self account state
  const [selfUsername, setSelfUsername] = useState<string>("");
  const [selfOldPin, setSelfOldPin] = useState<string>("");
  const [selfPin, setSelfPin] = useState<string>("");
  const [selfSaving, setSelfSaving] = useState<boolean>(false);
  const [showEditSelfModal, setShowEditSelfModal] = useState<boolean>(false);
  const [selfModalError, setSelfModalError] = useState<string | null>(null);
  const [showSelfOldPinInput, setShowSelfOldPinInput] = useState<boolean>(false);
  const [showSelfNewPinInput, setShowSelfNewPinInput] = useState<boolean>(false);

  // Manager user management state
  const [users, setUsers] = useState<UserDto[]>([]);
  const [usersLoading, setUsersLoading] = useState<boolean>(false);
  const [showUserModal, setShowUserModal] = useState<boolean>(false);
  const [editingUser, setEditingUser] = useState<UserDto | null>(null);
  const [userFormUsername, setUserFormUsername] = useState<string>("");
  const [userFormRole, setUserFormRole] = useState<"admin" | "supervisor" | "staff">("staff");
  const [userFormPin, setUserFormPin] = useState<string>("");
  const [showUserFormPinInput, setShowUserFormPinInput] = useState<boolean>(false);
  const [userModalError, setUserModalError] = useState<string | null>(null);
  const [userSaving, setUserSaving] = useState<boolean>(false);
  const [deletingUser, setDeletingUser] = useState<UserDto | null>(null);
  const [deleteModalError, setDeleteModalError] = useState<string | null>(null);
  const [deleteSaving, setDeleteSaving] = useState<boolean>(false);
  const [permissionsUser, setPermissionsUser] = useState<UserDto | null>(null);

  const loadUsers = useCallback(async () => {
    if (!canManageStaff) return;
    setUsersLoading(true);
    try {
      const list = await userList();
      // A supervisor manages the floor, not the people who manage them. Admins are
      // filtered out rather than shown-and-disabled, so a supervisor is never
      // presented with a control they are not allowed to use.
      setUsers(isManager ? list : list.filter((u) => u.role !== "admin"));
    } catch (e: any) {
      console.error("Failed to load users", e);
    } finally {
      setUsersLoading(false);
    }
  }, [canManageStaff, isManager]);

  useEffect(() => {
    if (initialTab) {
      setActiveTab(initialTab);
    }
  }, [initialTab]);

  useEffect(() => {
    if (activeTab === "account") {
      if (currentUser) {
        setSelfUsername(currentUser.username);
        setSelfOldPin("");
        setSelfPin("");
      }
      if (canManageStaff) {
        loadUsers();
      }
    }
  }, [activeTab, currentUser, canManageStaff, loadUsers]);

  // Tabs follow the permissions their changes need; the backend refuses the changes
  // themselves too. General and Account stay for everyone (Account holds your own PIN).
  const tabs: TabItem[] = [
    { id: "general", label: "General" },
    can("finance.settings") || can("finance.reset") ? { id: "finance", label: "Finance" } : null,
    can("settings.manage") ? { id: "sms", label: "SMS & Messaging" } : null,
    can("settings.sync") ? { id: "sync", label: "Cloud Sync" } : null,
    can("devices.configure") || can("devices.queue.manage") ? { id: "device", label: "Access Device" } : null,
    { id: "account", label: canManageStaff ? "Accounts" : "Account" },
    isManager ? { id: "security", label: "License & System" } : null,
    can("settings.manage") ? { id: "health_metrics", label: "Health Standards" } : null,
  ].filter((t): t is TabItem => t !== null);

  useEffect(() => {
    if (!tabs.some((t) => t.id === activeTab)) setActiveTab("general");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeTab, tabs.length]);

  // License & System info
  const [installCode, setInstallCode] = useState<string>("");
  const [gymName, setGymName] = useState<string>("");
  const [licensed, setLicensed] = useState<boolean>(false);
  const [expiresAt, setExpiresAt] = useState<string | null>(null);

  // Operational settings state
  const sessionTrackingEnabled = useAttendanceSessionTracking();
  const addonSubscriptionsEnabled = useAddonSubscriptions();
  const [attendanceSessionMinutes, setAttendanceSessionMinutes] = useState<string>("150");
  const [attendanceSessionSaving, setAttendanceSessionSaving] = useState<boolean>(false);

  const [trainerAddOnDefault, setTrainerAddOnDefault] = useState<string>("0");
  const [trainerAddOnSaving, setTrainerAddOnSaving] = useState<boolean>(false);

  const [registrationFeeDefault, setRegistrationFeeDefault] = useState<string>("200");
  const [registrationFeeSaving, setRegistrationFeeSaving] = useState<boolean>(false);

  // Financial settings state
  const [financeSubTab, setFinanceSubTab] = useState<"payment" | "income" | "expense" | "cuts">("payment");
  const [paymentMethods, setPaymentMethods] = useState<PaymentMethodDto[]>([]);
  const [incomeCategories, setIncomeCategories] = useState<IncomeCategoryDto[]>([]);
  const [expenseCategories, setExpenseCategories] = useState<ExpenseCategoryDto[]>([]);

  // Cloud Sync state
  const [syncEnabled, setSyncEnabled] = useState<boolean>(false);
  const [syncApiUrl, setSyncApiUrl] = useState<string>("");
  const [syncApiKey, setSyncApiKey] = useState<string>("");
  const [syncStatusData, setSyncStatusData] = useState<SyncStatus | null>(null);
  const [syncTesting, setSyncTesting] = useState<boolean>(false);
  const [syncTriggering, setSyncTriggering] = useState<boolean>(false);

  // SMS settings state
  const [smsTab, setSmsTab] = useState<"renewal" | "registration" | "thankyou" | "metrics">("renewal");
  const [, setSmsReminderDays] = useState<number[]>([]);
  const [smsReminderDaysInput, setSmsReminderDaysInput] = useState<string>("");
  const [smsToken, setSmsToken] = useState<string>("");
  const [smsSenderName, setSmsSenderName] = useState<string>("");
  const [smsIdentifierId, setSmsIdentifierId] = useState<string>("");
  const [smsAutoSendEnabled, setSmsAutoSendEnabled] = useState<boolean>(false);
  const [smsRenewalTemplate, setSmsRenewalTemplate] = useState<string>("");
  const [smsRegistrationTemplate, setSmsRegistrationTemplate] = useState<string>("");
  const [smsRenewalThankYouTemplate, setSmsRenewalThankYouTemplate] = useState<string>("");
  const [smsMeasurementProgressTemplate, setSmsMeasurementProgressTemplate] = useState<string>("");
  const [smsSaving, setSmsSaving] = useState<boolean>(false);

  const showToast = (msg: string) => {
    setToastMessage(msg);
    setTimeout(() => setToastMessage((prev) => (prev === msg ? null : prev)), 4000);
  };

  const getErrorMessage = (e: unknown, fallback: string): string => {
    if (e instanceof Error && e.message) return e.message;
    if (typeof e === "string" && e.trim()) return e;
    if (e && typeof e === "object" && "message" in e) {
      const message = String((e as { message: unknown }).message);
      if (message.trim()) return message;
    }
    return fallback;
  };

  const loadSyncStatus = useCallback(async () => {
    try {
      const status = await syncStatus();
      setSyncStatusData(status);
    } catch (e) {
      console.error("Failed to load sync status:", e);
    }
  }, []);

  // Initial data loading
  useEffect(() => {
    (async () => {
      try {
        const ls = await licenseStatus();
        setInstallCode(ls.installation_code);
        setGymName(ls.gym_name || "");
        setLicensed(ls.licensed);
        setExpiresAt(ls.expires_at ?? null);
      } catch {}
      try {
        const config = await syncConfigGet();
        setSyncEnabled(config.enabled);
        setSyncApiUrl(config.api_url || "");
        setSyncApiKey(config.api_key || "");
      } catch {}
      try {
        const sys = await settingsGet();
        setAttendanceSessionMinutes(
          String(sys.attendance_session_timeout_minutes ?? 150)
        );
        setTrainerAddOnDefault(
          String(
            sys.trainer_add_on_default_amount != null
              ? sys.trainer_add_on_default_amount
              : 0
          )
        );
        setRegistrationFeeDefault(
          String(sys.registration_fee_default_amount ?? 200)
        );
      } catch {}
      try {
        const sms = await smsConfigGet();
        setSmsReminderDays(sms.reminder_days);
        setSmsReminderDaysInput(sms.reminder_days.join(", "));
        setSmsSenderName(sms.sender_name || "");
        setSmsIdentifierId(sms.identifier_id || "");
        setSmsAutoSendEnabled(sms.auto_send_enabled);
        setSmsRenewalTemplate(sms.renewal_template ?? "");
        setSmsRegistrationTemplate(sms.registration_template ?? "");
        setSmsRenewalThankYouTemplate(sms.renewal_thank_you_template ?? "");
        setSmsMeasurementProgressTemplate(sms.measurement_progress_template ?? "");
      } catch {}
      loadSyncStatus();
    })();
  }, [loadSyncStatus]);

  // Refresh sync status periodically
  useEffect(() => {
    const interval = setInterval(loadSyncStatus, 10000);
    return () => clearInterval(interval);
  }, [loadSyncStatus]);

  // Financial settings loaders
  const loadPaymentMethods = useCallback(async () => {
    try {
      const list = await paymentMethodList(true);
      setPaymentMethods(list);
    } catch (e) {
      console.error("Failed to load payment methods:", e);
    }
  }, []);

  const loadIncomeCategories = useCallback(async () => {
    try {
      const list = await incomeCategoryList(true);
      setIncomeCategories(list);
    } catch (e) {
      console.error("Failed to load income categories:", e);
    }
  }, []);

  const loadExpenseCategories = useCallback(async () => {
    try {
      const list = await expenseCategoryList(true);
      setExpenseCategories(list);
    } catch (e) {
      console.error("Failed to load expense categories:", e);
    }
  }, []);

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 0, minHeight: "100%", width: "100%", maxWidth: "100%", minWidth: 0 }}>
      {/* Toast Notification */}
      {toastMessage && (
        <div
          style={{
            position: "fixed",
            top: 64,
            right: 28,
            zIndex: 100,
            background: "var(--c-ffffff)",
            color: "var(--c-09090b)",
            padding: "11px 20px",
            borderRadius: 8,
            boxShadow: "0 12px 32px rgba(var(--rgb-shade), calc(0.7 * var(--shade-k)))",
            fontSize: 13,
            fontWeight: 600,
            display: "flex",
            alignItems: "center",
            gap: 10,
          }}
        >
          <span>{toastMessage}</span>
        </div>
      )}

      {/* Segmented Pill Tabs */}
      <div
        style={{
          display: "inline-flex",
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 8,
          padding: 3,
          gap: 4,
          marginBottom: 22,
          width: "fit-content",
        }}
      >
        {tabs.map((tab) => {
          const isActive = activeTab === tab.id;
          return (
            <button
              key={tab.id}
              onClick={() => setActiveTab(tab.id)}
              style={{
                background: isActive ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
                border: isActive ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
                color: isActive ? "var(--c-ffffff)" : "var(--c-94a3b8)",
                borderRadius: 6,
                padding: "6px 14px",
                fontSize: 13,
                fontWeight: isActive ? 600 : 500,
                cursor: "pointer",
                transition: "all 120ms ease",
                whiteSpace: "nowrap",
              }}
            >
              {tab.label}
            </button>
          );
        })}
      </div>

      {/* Error alert banner */}
      {error && (
        <div
          style={{
            background: "rgba(239, 68, 68, 0.12)",
            border: "1px solid rgba(239, 68, 68, 0.4)",
            borderRadius: 8,
            padding: "12px 16px",
            color: "var(--c-fca5a5)",
            fontSize: 13,
            marginBottom: 18,
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
          }}
        >
          <span>{error}</span>
          <button
            onClick={() => setError(null)}
            style={{
              background: "transparent",
              border: "none",
              color: "var(--c-fca5a5)",
              cursor: "pointer",
              fontWeight: 600,
            }}
          >
            Dismiss
          </button>
        </div>
      )}

      {/* Tab Content Panes */}
      <div style={{ flex: 1, minHeight: 0 }}>
        {/* 1. GENERAL TAB */}
        {activeTab === "general" && (
          <div style={{ display: "grid", gap: 18 }}>
            {/* Calendar System */}
            <div
              style={{
                background: "var(--c-141417)",
                borderRadius: 10,
                padding: "20px 24px",
                border: "1px solid var(--c-27272e)",
                boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
              }}
            >
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 16 }}>
                <div>
                  <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>Calendar System</h4>
                  <div style={{ fontSize: 13, color: "var(--c-94a3b8)", marginTop: 4, lineHeight: 1.4 }}>
                    Choose the primary calendar system used for dates, dues, and reporting.
                  </div>
                </div>
                <div style={{ display: "flex", gap: 6, background: "var(--c-0c0c0e)", padding: 4, borderRadius: 8, border: "1px solid var(--c-27272e)" }}>
                  <button
                    className={`button ${mode === "gc" ? "" : "ghost"}`}
                    onClick={() => {
                      setMode("gc");
                      showToast("Calendar switched to Gregorian (GC)");
                    }}
                    disabled={calendarLoading}
                    style={{
                      padding: "8px 16px",
                      fontSize: 13,
                      borderRadius: 6,
                      fontWeight: mode === "gc" ? 600 : 500,
                    }}
                  >
                    Gregorian (GC)
                  </button>
                  <button
                    className={`button ${mode === "et" ? "" : "ghost"}`}
                    onClick={() => {
                      setMode("et");
                      showToast("Calendar switched to Ethiopian (EC)");
                    }}
                    disabled={calendarLoading}
                    style={{
                      padding: "8px 16px",
                      fontSize: 13,
                      borderRadius: 6,
                      fontWeight: mode === "et" ? 600 : 500,
                    }}
                  >
                    Ethiopian (EC)
                  </button>
                </div>
              </div>
            </div>

            {/* Attendance Timeout */}
            <div
              style={{
                background: "var(--c-141417)",
                borderRadius: 10,
                padding: "20px 24px",
                border: "1px solid var(--c-27272e)",
                boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
              }}
            >
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 16 }}>
                <div style={{ flex: 1, minWidth: 260 }}>
                  <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>
                    Attendance Session Tracking
                  </h4>
                  <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)", lineHeight: 1.4 }}>
                    Track whether checked-in members are currently active on the gym floor or have completed their workout session.
                  </p>
                </div>

                {/* Toggle Switch */}
                <div
                  onClick={() => {
                    const next = !sessionTrackingEnabled;
                    setAttendanceSessionTrackingEnabled(next);
                    showToast(next ? "Session tracking enabled" : "Session tracking disabled");
                  }}
                  style={{
                    display: "flex",
                    alignItems: "center",
                    gap: 10,
                    cursor: "pointer",
                    userSelect: "none",
                  }}
                >
                  <span
                    style={{
                      fontSize: 12.5,
                      fontWeight: 600,
                      color: sessionTrackingEnabled ? "var(--c-4ade80)" : "var(--c-94a3b8)",
                    }}
                  >
                    {sessionTrackingEnabled ? "Enabled" : "Disabled"}
                  </span>
                  <div
                    style={{
                      width: 44,
                      height: 24,
                      borderRadius: 12,
                      background: sessionTrackingEnabled ? "var(--c-22c55e)" : "var(--c-27272e)",
                      position: "relative",
                      transition: "background 0.2s ease",
                      border: "1px solid rgba(var(--rgb-ov), 0.12)",
                    }}
                  >
                    <div
                      style={{
                        width: 18,
                        height: 18,
                        borderRadius: "50%",
                        background: "var(--c-ffffff)",
                        position: "absolute",
                        top: 2,
                        left: sessionTrackingEnabled ? 22 : 3,
                        transition: "left 0.2s ease",
                        boxShadow: "0 1px 3px rgba(var(--rgb-shade), calc(0.4 * var(--shade-k)))",
                      }}
                    />
                  </div>
                </div>
              </div>

              {sessionTrackingEnabled ? (
                <div
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "flex-start",
                    flexWrap: "wrap",
                    gap: 16,
                    paddingTop: 16,
                    marginTop: 16,
                    borderTop: "1px solid var(--c-222228)",
                  }}
                >
                  <div style={{ flex: 1, minWidth: 260 }}>
                    <div style={{ fontSize: 13, fontWeight: 600, color: "var(--c-ffffff)", marginBottom: 2 }}>
                      Session Timeout Duration
                    </div>
                    <p style={{ margin: "2px 0 14px", fontSize: 12.5, color: "var(--c-94a3b8)", lineHeight: 1.4 }}>
                      After this duration since check-in, a visit automatically transitions from active to completed.
                    </p>
                    <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                      {[90, 120, 150, 180].map((mins) => {
                        const isSelected = attendanceSessionMinutes === String(mins);
                        return (
                          <button
                            key={mins}
                            type="button"
                            className="button ghost"
                            onClick={() => setAttendanceSessionMinutes(String(mins))}
                            style={{
                              fontSize: 12,
                              padding: "5px 12px",
                              borderRadius: 6,
                              border: isSelected ? "1px solid var(--c-ffffff)" : "1px solid var(--c-2e2e38)",
                              background: isSelected ? "rgba(var(--rgb-ov), 0.12)" : "rgba(var(--rgb-ov), 0.03)",
                              color: isSelected ? "var(--c-ffffff)" : "var(--c-94a3b8)",
                              fontWeight: isSelected ? 600 : 500,
                            }}
                          >
                            {mins} min ({Math.floor(mins / 60)}h {mins % 60 ? `${mins % 60}m` : ""})
                          </button>
                        );
                      })}
                    </div>
                  </div>

                  <div style={{ display: "flex", gap: 10, alignItems: "center" }}>
                    <div style={{ position: "relative" }}>
                      <input
                        id="attendance-session-minutes"
                        className="input"
                        type="number"
                        min={1}
                        max={10080}
                        value={attendanceSessionMinutes}
                        onChange={(e) => setAttendanceSessionMinutes(e.target.value)}
                        style={{ width: 110, paddingRight: 36, fontWeight: 600, fontSize: 14 }}
                      />
                      <span
                        style={{
                          position: "absolute",
                          right: 10,
                          top: "50%",
                          transform: "translateY(-50%)",
                          fontSize: 12,
                          color: "var(--c-94a3b8)",
                          fontWeight: 600,
                        }}
                      >
                        min
                      </span>
                    </div>
                    <button
                      className="button"
                      disabled={attendanceSessionSaving}
                      onClick={async () => {
                        const n = Number(attendanceSessionMinutes.trim());
                        if (!Number.isFinite(n) || n < 1 || n > 10080) {
                          setError("Session timeout must be between 1 and 10080 minutes.");
                          return;
                        }
                        setError(null);
                        setAttendanceSessionSaving(true);
                        try {
                          const s = await settingsUpdateAttendanceSessionTimeout(n);
                          setAttendanceSessionMinutes(String(s.attendance_session_timeout_minutes));
                          showToast("Attendance timeout saved");
                        } catch (e: any) {
                          setError(e?.message || "Failed to save attendance setting");
                        } finally {
                          setAttendanceSessionSaving(false);
                        }
                      }}
                      style={{ padding: "9px 18px", fontSize: 13 }}
                    >
                      {attendanceSessionSaving ? "Saving..." : "Save"}
                    </button>
                  </div>
                </div>
              ) : (
                <div
                  style={{
                    paddingTop: 14,
                    marginTop: 14,
                    borderTop: "1px solid var(--c-222228)",
                    fontSize: 12.5,
                    color: "var(--c-94a3b8)",
                  }}
                >
                  Session tracking is turned off. Check-in logs will record entrance timestamps without tracking active floor sessions or showing session filters.
                </div>
              )}
            </div>

            {/* Additional Services & Add-On Subscriptions Toggle */}
            <div
              style={{
                background: "var(--c-141417)",
                borderRadius: 10,
                padding: "20px 24px",
                border: "1px solid var(--c-27272e)",
                boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
              }}
            >
              <div
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "flex-start",
                  gap: 16,
                  flexWrap: "wrap",
                }}
              >
                <div style={{ flex: 1, minWidth: 260 }}>
                  <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>
                    Additional Services & Add-On Subscriptions
                  </h4>
                  <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)", lineHeight: 1.45 }}>
                    Allow members to subscribe to secondary add-on services (Classes, Personal Trainer, Recovery & Wellness, Beauty Services, Others) alongside their primary membership.
                  </p>
                </div>

                <div
                  onClick={() => {
                    const next = !addonSubscriptionsEnabled;
                    setAddonSubscriptionsEnabled(next);
                    showToast(next ? "Add-On Subscriptions enabled" : "Add-On Subscriptions disabled");
                  }}
                  style={{
                    display: "flex",
                    alignItems: "center",
                    gap: 10,
                    cursor: "pointer",
                    userSelect: "none",
                    padding: "4px 8px",
                    borderRadius: 6,
                  }}
                  title={addonSubscriptionsEnabled ? "Click to disable add-on subscriptions" : "Click to enable add-on subscriptions"}
                >
                  <span
                    style={{
                      fontSize: 12.5,
                      fontWeight: 600,
                      color: addonSubscriptionsEnabled ? "var(--c-4ade80)" : "var(--c-94a3b8)",
                    }}
                  >
                    {addonSubscriptionsEnabled ? "Enabled" : "Disabled"}
                  </span>
                  <div
                    style={{
                      width: 44,
                      height: 24,
                      borderRadius: 12,
                      background: addonSubscriptionsEnabled ? "var(--c-22c55e)" : "var(--c-27272e)",
                      position: "relative",
                      transition: "background 0.2s ease",
                      border: "1px solid rgba(var(--rgb-ov), 0.12)",
                    }}
                  >
                    <div
                      style={{
                        width: 18,
                        height: 18,
                        borderRadius: "50%",
                        background: "var(--c-ffffff)",
                        position: "absolute",
                        top: 2,
                        left: addonSubscriptionsEnabled ? 22 : 3,
                        transition: "left 0.2s ease",
                        boxShadow: "0 1px 3px rgba(var(--rgb-shade), calc(0.4 * var(--shade-k)))",
                      }}
                    />
                  </div>
                </div>
              </div>
            </div>

            {/* Default Fee Amounts */}
            <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(280px, 1fr))", gap: 18 }}>
              {/* Trainer Add-On Default */}
              <div
                style={{
                  background: "var(--c-141417)",
                  borderRadius: 10,
                  padding: "20px 24px",
                  border: "1px solid var(--c-27272e)",
                  boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
                }}
              >
                <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>Trainer Add-On Default</h4>
                <p style={{ margin: "4px 0 14px", fontSize: 13, color: "var(--c-94a3b8)", lineHeight: 1.4 }}>
                  Default personal trainer fee prefilled when activating or renewing members.
                </p>
                <div style={{ display: "flex", gap: 10, alignItems: "center" }}>
                  <div style={{ position: "relative", flex: 1 }}>
                    <input
                      id="trainer-add-on-default"
                      className="input"
                      type="number"
                      min={0}
                      step={0.01}
                      value={trainerAddOnDefault}
                      onChange={(e) => setTrainerAddOnDefault(e.target.value)}
                      style={{ paddingRight: 46, fontWeight: 600, fontSize: 14 }}
                    />
                    <span
                      style={{
                        position: "absolute",
                        right: 12,
                        top: "50%",
                        transform: "translateY(-50%)",
                        fontSize: 12,
                        color: "var(--c-94a3b8)",
                        fontWeight: 600,
                      }}
                    >
                      ETB
                    </span>
                  </div>
                  <button
                    className="button"
                    disabled={trainerAddOnSaving}
                    onClick={async () => {
                      const n = Number(trainerAddOnDefault.trim());
                      if (!Number.isFinite(n) || n < 0) {
                        setError("Trainer default must be a number >= 0.");
                        return;
                      }
                      setError(null);
                      setTrainerAddOnSaving(true);
                      try {
                        const s = await settingsUpdateTrainerAddOnDefault(n);
                        setTrainerAddOnDefault(String(s.trainer_add_on_default_amount));
                        showToast("Trainer add-on default saved");
                      } catch (e: any) {
                        setError(e?.message || "Failed to save trainer default");
                      } finally {
                        setTrainerAddOnSaving(false);
                      }
                    }}
                    style={{ padding: "9px 18px", fontSize: 13 }}
                  >
                    {trainerAddOnSaving ? "Saving..." : "Save"}
                  </button>
                </div>
              </div>

              {/* Registration Fee Default */}
              <div
                style={{
                  background: "var(--c-141417)",
                  borderRadius: 10,
                  padding: "20px 24px",
                  border: "1px solid var(--c-27272e)",
                  boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
                }}
              >
                <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>Registration Fee Default</h4>
                <p style={{ margin: "4px 0 14px", fontSize: 13, color: "var(--c-94a3b8)", lineHeight: 1.4 }}>
                  Default one-time new member registration fee prefilled on member registration.
                </p>
                <div style={{ display: "flex", gap: 10, alignItems: "center" }}>
                  <div style={{ position: "relative", flex: 1 }}>
                    <input
                      id="registration-fee-default"
                      className="input"
                      type="number"
                      min={0}
                      step={0.01}
                      value={registrationFeeDefault}
                      onChange={(e) => setRegistrationFeeDefault(e.target.value)}
                      style={{ paddingRight: 46, fontWeight: 600, fontSize: 14 }}
                    />
                    <span
                      style={{
                        position: "absolute",
                        right: 12,
                        top: "50%",
                        transform: "translateY(-50%)",
                        fontSize: 12,
                        color: "var(--c-94a3b8)",
                        fontWeight: 600,
                      }}
                    >
                      ETB
                    </span>
                  </div>
                  <button
                    className="button"
                    disabled={registrationFeeSaving}
                    onClick={async () => {
                      const n = Number(registrationFeeDefault.trim());
                      if (!Number.isFinite(n) || n < 0) {
                        setError("Registration fee default must be a number >= 0.");
                        return;
                      }
                      setError(null);
                      setRegistrationFeeSaving(true);
                      try {
                        const s = await settingsUpdateRegistrationFeeDefault(n);
                        setRegistrationFeeDefault(String(s.registration_fee_default_amount));
                        showToast("Registration fee default saved");
                      } catch (e: any) {
                        setError(e?.message || "Failed to save registration fee default");
                      } finally {
                        setRegistrationFeeSaving(false);
                      }
                    }}
                    style={{ padding: "9px 18px", fontSize: 13 }}
                  >
                    {registrationFeeSaving ? "Saving..." : "Save"}
                  </button>
                </div>
              </div>
            </div>

            {isManager && (
              <SettingToggleCard
                title="Group existing members"
                description="Lets any account put members who are already registered into a group on the Groups page. Their subscription dates move to the start date chosen, and no payment is recorded. Every use is in the activity log."
                read={(s) => Boolean(s.group_assign_enabled)}
                save={settingsUpdateGroupAssign}
                onShowToast={showToast}
              />
            )}

            {isManager && <PlanChangePolicyCard onShowToast={showToast} />}

            {/* Member Form Fields Customization */}
            <MemberFieldsSettingsSection onShowToast={showToast} />
          </div>
        )}

        {/* 2. FINANCE TAB */}
        {activeTab === "finance" && (
          <div style={{ display: "grid", gap: 18 }}>
            {/* Sub-tab switcher */}
            <div
              style={{
                display: "flex",
                gap: 8,
                background: "var(--c-141417)",
                padding: 4,
                borderRadius: 8,
                border: "1px solid var(--c-27272e)",
                width: "fit-content",
              }}
            >
              <button
                className={`button ${financeSubTab === "payment" ? "" : "ghost"}`}
                onClick={() => setFinanceSubTab("payment")}
                style={{ fontSize: 13, padding: "7px 16px", borderRadius: 6 }}
              >
                Payment Methods ({paymentMethods.length})
              </button>
              <button
                className={`button ${financeSubTab === "income" ? "" : "ghost"}`}
                onClick={() => setFinanceSubTab("income")}
                style={{ fontSize: 13, padding: "7px 16px", borderRadius: 6 }}
              >
                Income Categories ({incomeCategories.length})
              </button>
              <button
                className={`button ${financeSubTab === "expense" ? "" : "ghost"}`}
                onClick={() => setFinanceSubTab("expense")}
                style={{ fontSize: 13, padding: "7px 16px", borderRadius: 6 }}
              >
                Expense Categories ({expenseCategories.length})
              </button>
              <button
                className={`button ${financeSubTab === "cuts" ? "" : "ghost"}`}
                onClick={() => setFinanceSubTab("cuts")}
                style={{ fontSize: 13, padding: "7px 16px", borderRadius: 6 }}
              >
                Finance Cuts & Deductions
              </button>
            </div>

            {financeSubTab === "payment" && (
              <FinancialSettingsSection
                title="Payment Methods"
                description="Channels used by members to pay for subscriptions and fees (e.g. Cash, CBE Birr, Telebirr, Bank Transfer)."
                items={paymentMethods}
                onLoad={loadPaymentMethods}
                onCreate={async (name, description) => {
                  await paymentMethodCreate({ name, description });
                  showToast("Payment method created");
                }}
                onUpdate={async (id, name, description, isActive) => {
                  await paymentMethodUpdate(id, { name, description, is_active: isActive });
                  showToast("Payment method updated");
                }}
                onDelete={async (id) => {
                  await paymentMethodDelete(id);
                  showToast("Payment method deleted");
                }}
              />
            )}

            {financeSubTab === "income" && (
              <FinancialSettingsSection
                title="Income Categories"
                description="Revenue sources for reporting (e.g. Memberships, Personal Training, Drinks, Lockers)."
                items={incomeCategories}
                onLoad={loadIncomeCategories}
                onCreate={async (name, description) => {
                  await incomeCategoryCreate({ name, description });
                  showToast("Income category created");
                }}
                onUpdate={async (id, name, description, isActive) => {
                  await incomeCategoryUpdate(id, { name, description, is_active: isActive });
                  showToast("Income category updated");
                }}
                onDelete={async (id) => {
                  await incomeCategoryDelete(id);
                  showToast("Income category deleted");
                }}
              />
            )}

            {financeSubTab === "expense" && (
              <FinancialSettingsSection
                title="Expense Categories"
                description="Operational gym expenses (e.g. Rent, Electricity, Staff Salaries, Maintenance, Cleaning Supplies)."
                items={expenseCategories}
                onLoad={loadExpenseCategories}
                onCreate={async (name, description) => {
                  await expenseCategoryCreate({ name, description });
                  showToast("Expense category created");
                }}
                onUpdate={async (id, name, description, isActive) => {
                  await expenseCategoryUpdate(id, { name, description, is_active: isActive });
                  showToast("Expense category updated");
                }}
                onDelete={async (id) => {
                  await expenseCategoryDelete(id);
                  showToast("Expense category deleted");
                }}
              />
            )}

            {financeSubTab === "cuts" && (
              <FinanceCutsSettingsSection />
            )}

            {/* Admins only; the backend refuses the reset for anyone else too. */}
            {isManager && <FinanceResetSection />}
          </div>
        )}

        {/* 3. SMS & MESSAGING TAB */}
        {activeTab === "sms" && (
          <div style={{ display: "grid", gap: 18 }}>
            {/* Gateway Credentials */}
            <div
              style={{
                background: "var(--c-141417)",
                borderRadius: 10,
                padding: "20px 24px",
                border: "1px solid var(--c-27272e)",
                boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
              }}
            >
              <h4 style={{ margin: "0 0 14px", fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>AfroMessage Gateway Credentials</h4>
              <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(220px, 1fr))", gap: 14 }}>
                <div>
                  <label className="label" style={{ margin: "0 0 6px" }}>API Token / Key</label>
                  <input
                    className="input"
                    type="password"
                    placeholder="Enter AfroMessage API token"
                    value={smsToken}
                    onChange={(e) => setSmsToken(e.target.value)}
                  />
                  <span style={{ fontSize: 12, color: "var(--c-94a3b8)", marginTop: 4, display: "block" }}>
                    Standard API key from AfroMessage Dashboard.
                  </span>
                </div>
                <div>
                  <label className="label" style={{ margin: "0 0 6px" }}>Sender Name (Optional)</label>
                  <input
                    className="input"
                    type="text"
                    placeholder="e.g. TATEK GYM"
                    value={smsSenderName}
                    onChange={(e) => setSmsSenderName(e.target.value)}
                  />
                </div>
                <div>
                  <label className="label" style={{ margin: "0 0 6px" }}>Identifier ID / Short Code (Optional)</label>
                  <input
                    className="input"
                    type="text"
                    placeholder="Short code / identifier"
                    value={smsIdentifierId}
                    onChange={(e) => setSmsIdentifierId(e.target.value)}
                  />
                </div>
              </div>

              <div style={{ marginTop: 16, paddingTop: 16, borderTop: "1px solid var(--c-27272e)", display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 14 }}>
                <div style={{ flex: 1, minWidth: 220 }}>
                  <label className="label" style={{ margin: "0 0 6px" }}>Expiry Reminder Days (comma-separated, 0-30)</label>
                  <input
                    className="input"
                    type="text"
                    placeholder="e.g. 0, 3, 7"
                    value={smsReminderDaysInput}
                    onChange={(e) => setSmsReminderDaysInput(e.target.value)}
                    style={{ maxWidth: 280 }}
                  />
                  <span style={{ fontSize: 12, color: "var(--c-94a3b8)", marginTop: 4, display: "block" }}>
                    Days before expiry when renewal reminder messages will trigger (e.g. 7, 3, and 0 on expiry day).
                  </span>
                </div>

                <label style={{ display: "flex", alignItems: "center", gap: 12, cursor: "pointer", background: "var(--c-0c0c0e)", padding: "12px 18px", borderRadius: 8, border: "1px solid var(--c-27272e)" }}>
                  <input
                    type="checkbox"
                    checked={smsAutoSendEnabled}
                    onChange={(e) => setSmsAutoSendEnabled(e.target.checked)}
                    style={{ width: 18, height: 18, cursor: "pointer", accentColor: "var(--c-ffffff)" }}
                  />
                  <div>
                    <div style={{ fontWeight: 600, fontSize: 13, color: "var(--c-ffffff)" }}>Automatic Daily Renewal SMS</div>
                    <div style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>Runs daily at 9:00 AM while app is open</div>
                  </div>
                </label>
              </div>
            </div>

            {/* Template Studio */}
            <div
              style={{
                background: "var(--c-141417)",
                borderRadius: 10,
                padding: "20px 24px",
                border: "1px solid var(--c-27272e)",
                boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
              }}
            >
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 16, flexWrap: "wrap", gap: 10 }}>
                <div>
                  <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>Message Templates</h4>
                  <div style={{ fontSize: 13, color: "var(--c-94a3b8)", marginTop: 2 }}>
                    Click tags below to insert placeholders directly into the active template.
                  </div>
                </div>

                {/* Template Switcher */}
                <div style={{ display: "flex", gap: 6, background: "var(--c-0c0c0e)", padding: 4, borderRadius: 6, border: "1px solid var(--c-27272e)" }}>
                  <button
                    className={`button ${smsTab === "renewal" ? "" : "ghost"}`}
                    onClick={() => setSmsTab("renewal")}
                    style={{ fontSize: 12, padding: "6px 12px", borderRadius: 4 }}
                  >
                    Renewal Reminder
                  </button>
                  <button
                    className={`button ${smsTab === "registration" ? "" : "ghost"}`}
                    onClick={() => setSmsTab("registration")}
                    style={{ fontSize: 12, padding: "6px 12px", borderRadius: 4 }}
                  >
                    Welcome
                  </button>
                  <button
                    className={`button ${smsTab === "thankyou" ? "" : "ghost"}`}
                    onClick={() => setSmsTab("thankyou")}
                    style={{ fontSize: 12, padding: "6px 12px", borderRadius: 4 }}
                  >
                    Thank You
                  </button>
                  <button
                    className={`button ${smsTab === "metrics" ? "" : "ghost"}`}
                    onClick={() => setSmsTab("metrics")}
                    style={{ fontSize: 12, padding: "6px 12px", borderRadius: 4 }}
                  >
                    Health Metrics
                  </button>
                </div>
              </div>

              {/* Renewal Reminder Template */}
              {smsTab === "renewal" && (
                <div style={{ display: "grid", gap: 12 }}>
                  <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
                    <span style={{ fontSize: 12, color: "var(--c-e2e8f0)", fontWeight: 600 }}>Insert Tag:</span>
                    {["{name}", "{expiry_date}", "{days_left}", "{service}"].map((tag) => (
                      <button
                        key={tag}
                        type="button"
                        className="button ghost"
                        onClick={() => setSmsRenewalTemplate((prev) => prev + " " + tag)}
                        style={{ fontSize: 12, padding: "4px 10px", borderRadius: 4, background: "rgba(var(--rgb-ov), 0.08)", color: "var(--c-ffffff)", borderColor: "rgba(var(--rgb-ov), 0.2)", fontWeight: 600 }}
                      >
                        +{tag}
                      </button>
                    ))}
                  </div>
                  <textarea
                    className="input"
                    rows={3}
                    placeholder="Hi {name}, your subscription expires on {expiry_date}. You have {days_left} day(s) left. Please renew to continue enjoying {service}!"
                    value={smsRenewalTemplate}
                    onChange={(e) => setSmsRenewalTemplate(e.target.value)}
                    style={{ resize: "vertical", minHeight: 74, fontFamily: "inherit", fontSize: 14, lineHeight: 1.5 }}
                  />
                  <div style={{ background: "rgba(var(--rgb-shade), calc(0.35 * var(--shade-k)))", padding: "12px 16px", borderRadius: 8, border: "1px dashed var(--c-3f3f4e)", fontSize: 13 }}>
                    <span style={{ color: "var(--c-ffffff)", fontWeight: 600 }}>Preview: </span>
                    <span style={{ color: "var(--c-e2e8f0)" }}>
                      {(smsRenewalTemplate || "Hi {name}, your subscription expires on {expiry_date}. You have {days_left} day(s) left. Please renew to continue enjoying {service}!")
                        .replace("{name}", "Abebe")
                        .replace("{expiry_date}", "2026-09-15")
                        .replace("{days_left}", "3")
                        .replace("{service}", "Monthly Gym Package")}
                    </span>
                  </div>
                </div>
              )}

              {/* Welcome Template */}
              {smsTab === "registration" && (
                <div style={{ display: "grid", gap: 12 }}>
                  <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
                    <span style={{ fontSize: 12, color: "var(--c-e2e8f0)", fontWeight: 600 }}>Insert Tag:</span>
                    {["{name}"].map((tag) => (
                      <button
                        key={tag}
                        type="button"
                        className="button ghost"
                        onClick={() => setSmsRegistrationTemplate((prev) => prev + " " + tag)}
                        style={{ fontSize: 12, padding: "4px 10px", borderRadius: 4, background: "rgba(var(--rgb-ov), 0.08)", color: "var(--c-ffffff)", borderColor: "rgba(var(--rgb-ov), 0.2)", fontWeight: 600 }}
                      >
                        +{tag}
                      </button>
                    ))}
                  </div>
                  <textarea
                    className="input"
                    rows={2}
                    placeholder="Welcome {name}! Thank you for joining us."
                    value={smsRegistrationTemplate}
                    onChange={(e) => setSmsRegistrationTemplate(e.target.value)}
                    style={{ resize: "vertical", minHeight: 64, fontSize: 14, lineHeight: 1.5 }}
                  />
                  <div style={{ background: "rgba(var(--rgb-shade), calc(0.35 * var(--shade-k)))", padding: "12px 16px", borderRadius: 8, border: "1px dashed var(--c-3f3f4e)", fontSize: 13 }}>
                    <span style={{ color: "var(--c-ffffff)", fontWeight: 600 }}>Preview: </span>
                    <span style={{ color: "var(--c-e2e8f0)" }}>
                      {(smsRegistrationTemplate || "Welcome {name}! Thank you for joining us.").replace("{name}", "Abebe")}
                    </span>
                  </div>
                </div>
              )}

              {/* Thank You Template */}
              {smsTab === "thankyou" && (
                <div style={{ display: "grid", gap: 12 }}>
                  <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
                    <span style={{ fontSize: 12, color: "var(--c-e2e8f0)", fontWeight: 600 }}>Insert Tag:</span>
                    {["{name}", "{service}"].map((tag) => (
                      <button
                        key={tag}
                        type="button"
                        className="button ghost"
                        onClick={() => setSmsRenewalThankYouTemplate((prev) => prev + " " + tag)}
                        style={{ fontSize: 12, padding: "4px 10px", borderRadius: 4, background: "rgba(var(--rgb-ov), 0.08)", color: "var(--c-ffffff)", borderColor: "rgba(var(--rgb-ov), 0.2)", fontWeight: 600 }}
                      >
                        +{tag}
                      </button>
                    ))}
                  </div>
                  <textarea
                    className="input"
                    rows={2}
                    placeholder="Hi {name}, thank you for renewing! Enjoy {service}!"
                    value={smsRenewalThankYouTemplate}
                    onChange={(e) => setSmsRenewalThankYouTemplate(e.target.value)}
                    style={{ resize: "vertical", minHeight: 64, fontSize: 14, lineHeight: 1.5 }}
                  />
                  <div style={{ background: "rgba(var(--rgb-shade), calc(0.35 * var(--shade-k)))", padding: "12px 16px", borderRadius: 8, border: "1px dashed var(--c-3f3f4e)", fontSize: 13 }}>
                    <span style={{ color: "var(--c-ffffff)", fontWeight: 600 }}>Preview: </span>
                    <span style={{ color: "var(--c-e2e8f0)" }}>
                      {(smsRenewalThankYouTemplate || "Hi {name}, thank you for renewing! Enjoy {service}!")
                        .replace("{name}", "Abebe")
                        .replace("{service}", "3 Months All-Access")}
                    </span>
                  </div>
                </div>
              )}

              {/* Health Metrics Template */}
              {smsTab === "metrics" && (
                <div style={{ display: "grid", gap: 12 }}>
                  <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
                    <span style={{ fontSize: 12, color: "var(--c-e2e8f0)", fontWeight: 600 }}>Insert Tag:</span>
                    {[
                      "{name}",
                      "{weight_change}",
                      "{bmi_change}",
                      "{body_fat_change}",
                      "{muscle_mass_change}",
                      "{bmr_change}",
                      "{visceral_fat_change}",
                      "{protein_change}",
                      "{subcutaneous_fat_change}",
                    ].map((tag) => (
                      <button
                        key={tag}
                        type="button"
                        className="button ghost"
                        onClick={() => setSmsMeasurementProgressTemplate((prev) => prev + " " + tag)}
                        style={{ fontSize: 12, padding: "4px 10px", borderRadius: 4, background: "rgba(var(--rgb-ov), 0.08)", color: "var(--c-ffffff)", borderColor: "rgba(var(--rgb-ov), 0.2)", fontWeight: 600 }}
                      >
                        +{tag}
                      </button>
                    ))}
                  </div>
                  <textarea
                    className="input"
                    rows={3}
                    placeholder="Hi {name}, your measurement progress: Weight {weight_change}, BMI {bmi_change}, Body fat {body_fat_change}, Muscle mass {muscle_mass_change}."
                    value={smsMeasurementProgressTemplate}
                    onChange={(e) => setSmsMeasurementProgressTemplate(e.target.value)}
                    style={{ resize: "vertical", minHeight: 74, fontSize: 14, lineHeight: 1.5 }}
                  />
                  <div style={{ background: "rgba(var(--rgb-shade), calc(0.35 * var(--shade-k)))", padding: "12px 16px", borderRadius: 8, border: "1px dashed var(--c-3f3f4e)", fontSize: 13 }}>
                    <span style={{ color: "var(--c-ffffff)", fontWeight: 600 }}>Preview: </span>
                    <span style={{ color: "var(--c-e2e8f0)" }}>
                      {(smsMeasurementProgressTemplate || "Hi {name}, progress: Weight {weight_change}, BMI {bmi_change}.")
                        .replace("{name}", "Abebe")
                        .replace("{weight_change}", "74 kg -> 71 kg")
                        .replace("{bmi_change}", "24.5 -> 23.2")
                        .replace("{body_fat_change}", "18% -> 15%")
                        .replace("{muscle_mass_change}", "58 kg -> 60 kg")}
                    </span>
                  </div>
                </div>
              )}

              {/* Save SMS Settings Action */}
              <div style={{ display: "flex", justifyContent: "flex-end", marginTop: 16 }}>
                <button
                  className="button"
                  disabled={smsSaving}
                  onClick={async () => {
                    setError(null);
                    setSmsSaving(true);
                    try {
                      const parsed = smsReminderDaysInput
                        .split(/[\s,]+/)
                        .map((s) => parseInt(s.trim(), 10))
                        .filter((n) => !isNaN(n) && n >= 0 && n <= 30);
                      await smsConfigUpdate({
                        token: smsToken.trim() || undefined,
                        sender_name: smsSenderName.trim() || undefined,
                        identifier_id: smsIdentifierId.trim() || undefined,
                        auto_send_enabled: smsAutoSendEnabled,
                        reminder_days: parsed,
                        renewal_template: smsRenewalTemplate.trim() || null,
                        registration_template: smsRegistrationTemplate.trim() || null,
                        renewal_thank_you_template: smsRenewalThankYouTemplate.trim() || null,
                        measurement_progress_template: smsMeasurementProgressTemplate.trim() || null,
                      });
                      setSmsReminderDays(parsed);
                      if (smsToken) setSmsToken("");
                      showToast("SMS settings saved successfully");
                    } catch (e: unknown) {
                      const err = e as { message?: string; type?: string; data?: unknown };
                      const message =
                        err?.message ??
                        (typeof err?.data === "string" ? err.data : null) ??
                        (err && typeof err === "object" && "message" in err ? String((err as { message: unknown }).message) : null) ??
                        String(e);
                      setError(message || "Failed to save SMS settings");
                    } finally {
                      setSmsSaving(false);
                    }
                  }}
                  style={{ padding: "10px 22px", fontSize: 13, fontWeight: 600 }}
                >
                  {smsSaving ? "Saving..." : "Save SMS Settings"}
                </button>
              </div>
            </div>
          </div>
        )}

        {/* 4. CLOUD SYNC TAB */}
        {activeTab === "sync" && (
          <div style={{ display: "grid", gap: 18 }}>
            {/* Live Sync Status Banner */}
            <div
              style={{
                background: "var(--c-141417)",
                borderRadius: 10,
                padding: "20px 24px",
                border: "1px solid var(--c-27272e)",
                display: "grid",
                gap: 14,
                boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
              }}
            >
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 16 }}>
                <div>
                  <div style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>Cloud Sync Engine</div>
                  <div style={{ display: "flex", alignItems: "center", gap: 10, marginTop: 4 }}>
                    <span
                      style={{
                        width: 10,
                        height: 10,
                        borderRadius: "50%",
                        background: syncStatusData?.sync_in_progress
                          ? "var(--c-f59e0b)"
                          : syncStatusData?.last_error
                          ? "var(--c-ef4444)"
                          : syncEnabled
                          ? "var(--c-22c55e)"
                          : "var(--c-6b7280)",
                        boxShadow: syncEnabled ? "0 0 8px rgba(34, 197, 94, 0.6)" : "none",
                      }}
                    />
                    <span style={{ fontWeight: 600, fontSize: 16, color: "var(--c-ffffff)" }}>
                      {syncStatusData?.sync_in_progress
                        ? "Syncing in background..."
                        : syncStatusData?.last_error
                        ? "Sync Error"
                        : syncEnabled
                        ? "Connected & Ready"
                        : "Sync Disabled"}
                    </span>
                  </div>
                </div>

                <div style={{ display: "flex", gap: 8 }}>
                  <label
                    style={{
                      display: "flex",
                      alignItems: "center",
                      gap: 10,
                      cursor: "pointer",
                      background: "var(--c-0c0c0e)",
                      padding: "10px 16px",
                      borderRadius: 6,
                      border: "1px solid var(--c-27272e)",
                    }}
                  >
                    <input
                      type="checkbox"
                      checked={syncEnabled}
                      onChange={async (e) => {
                        const enabled = e.target.checked;
                        setError(null);
                        if (enabled) {
                          const url = syncApiUrl.trim();
                          const key = syncApiKey.trim();
                          if (!url) {
                            setError("Please enter Sync API URL before enabling sync.");
                            return;
                          }
                          if (!key) {
                            setError("Please enter Sync API key before enabling sync.");
                            return;
                          }
                        }
                        setSyncEnabled(enabled);
                        try {
                          await syncConfigUpdate(
                            enabled,
                            syncApiUrl.trim() || undefined,
                            syncApiKey.trim() || undefined
                          );
                          showToast(enabled ? "Cloud Sync enabled" : "Cloud Sync disabled");
                        } catch (err: any) {
                          setError(err?.message || "Failed to update sync settings");
                          setSyncEnabled(!enabled);
                        }
                      }}
                      style={{ width: 18, height: 18, cursor: "pointer", accentColor: "var(--c-ffffff)" }}
                    />
                    <span style={{ fontWeight: 600, fontSize: 13, color: "var(--c-ffffff)" }}>
                      {syncEnabled ? "Sync Enabled" : "Sync Disabled"}
                    </span>
                  </label>
                </div>
              </div>

              {syncStatusData?.last_successful_sync && (
                <div style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>
                  Last successful sync:{" "}
                  <strong style={{ color: "var(--c-f1f5f9)" }}>
                    {new Date(syncStatusData.last_successful_sync).toLocaleString()}
                  </strong>
                </div>
              )}

              {syncStatusData?.last_error && (
                <div
                  style={{
                    background: "rgba(239, 68, 68, 0.12)",
                    border: "1px solid var(--c-ef4444)",
                    borderRadius: 8,
                    padding: "10px 14px",
                    color: "var(--c-fca5a5)",
                    fontSize: 13,
                  }}
                >
                  <strong>Last Sync Error: </strong> {syncStatusData.last_error}
                </div>
              )}
            </div>

            {/* Cloud Connection Endpoints */}
            <div
              style={{
                background: "var(--c-141417)",
                borderRadius: 10,
                padding: "20px 24px",
                border: "1px solid var(--c-27272e)",
                display: "grid",
                gap: 16,
                boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
              }}
            >
              <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>API Configuration</h4>

              <div>
                <label className="label" style={{ margin: "0 0 6px" }}>API URL</label>
                <input
                  className="input"
                  type="text"
                  placeholder="https://api.yourgymportal.com/api"
                  value={syncApiUrl}
                  onChange={(e) => setSyncApiUrl(e.target.value)}
                  onBlur={async () => {
                    try {
                      await syncConfigUpdate(
                        syncEnabled,
                        syncApiUrl.trim() || undefined,
                        syncApiKey.trim() || undefined
                      );
                    } catch (e: any) {
                      setError(e?.message || "Failed to update API URL");
                    }
                  }}
                />
              </div>

              <div>
                <label className="label" style={{ margin: "0 0 6px" }}>API Key / Secret Token</label>
                <input
                  className="input"
                  type="password"
                  placeholder="Enter API key"
                  value={syncApiKey}
                  onChange={(e) => setSyncApiKey(e.target.value)}
                  onBlur={async () => {
                    try {
                      await syncConfigUpdate(
                        syncEnabled,
                        syncApiUrl.trim() || undefined,
                        syncApiKey.trim() || undefined
                      );
                    } catch (e: any) {
                      setError(e?.message || "Failed to update API key");
                    }
                  }}
                />
              </div>

              {/* Action Buttons */}
              <div style={{ display: "flex", gap: 12, flexWrap: "wrap", marginTop: 4 }}>
                <button
                  className="button ghost"
                  disabled={syncTesting || !syncApiUrl.trim() || !syncApiKey.trim()}
                  onClick={async () => {
                    const startMs = Date.now();
                    setSyncTesting(true);
                    setError(null);
                    try {
                      await syncConfigUpdate(
                        syncEnabled,
                        syncApiUrl.trim() || undefined,
                        syncApiKey.trim() || undefined
                      );
                      const result = await syncTestConnection();
                      const elapsedSec = ((Date.now() - startMs) / 1000).toFixed(1);
                      if (result.success) {
                        showToast(`Connection test successful (${elapsedSec}s)`);
                      } else {
                        setError(result.message || "Connection test failed");
                      }
                      await loadSyncStatus();
                    } catch (e: unknown) {
                      setError(getErrorMessage(e, "Connection test failed"));
                    } finally {
                      setSyncTesting(false);
                    }
                  }}
                  style={{ padding: "9px 18px", fontSize: 13 }}
                >
                  {syncTesting ? "Testing Connection..." : "Test Connection"}
                </button>

                <button
                  className="button"
                  disabled={syncTriggering || !syncApiUrl.trim() || !syncApiKey.trim()}
                  onClick={async () => {
                    if (!syncEnabled) {
                      setError("Please enable sync before running manual sync.");
                      return;
                    }
                    const startMs = Date.now();
                    setSyncTriggering(true);
                    setError(null);
                    try {
                      await syncConfigUpdate(
                        true,
                        syncApiUrl.trim() || undefined,
                        syncApiKey.trim() || undefined
                      );
                      const result = await syncTrigger();
                      const elapsedSec = ((Date.now() - startMs) / 1000).toFixed(1);
                      if (result.success) {
                        showToast(
                          `Sync complete (${elapsedSec}s)! Synced: ${result.services_synced} services, ${result.members_synced} members, ${result.attendance_synced} attendance.`
                        );
                      } else {
                        const msg = result.errors?.join(", ") || "Sync failed";
                        setError(msg);
                      }
                      await loadSyncStatus();
                    } catch (e: unknown) {
                      setError(getErrorMessage(e, "Sync failed"));
                    } finally {
                      setSyncTriggering(false);
                    }
                  }}
                  style={{ padding: "9px 20px", fontSize: 13 }}
                >
                  {syncTriggering ? "Syncing..." : "Sync Now"}
                </button>

                <button
                  className="button ghost"
                  disabled={syncTriggering || !syncApiUrl.trim() || !syncApiKey.trim()}
                  title="For a website that is new or lost its data: sends every member, plan, payment and record again"
                  onClick={async () => {
                    if (!syncEnabled) {
                      setError("Please enable sync before resending.");
                      return;
                    }
                    if (
                      !confirm(
                        "Send all data to this website again? Use this when the website is new or its database was emptied. Everything is sent in batches; it can take a few minutes."
                      )
                    ) {
                      return;
                    }
                    const startMs = Date.now();
                    setSyncTriggering(true);
                    setError(null);
                    try {
                      await syncConfigUpdate(
                        true,
                        syncApiUrl.trim() || undefined,
                        syncApiKey.trim() || undefined
                      );
                      await syncResendAll();
                      const result = await syncTrigger();
                      const elapsedSec = ((Date.now() - startMs) / 1000).toFixed(1);
                      if (result.success) {
                        showToast(
                          `Everything sent (${elapsedSec}s): ${result.services_synced} services, ${result.members_synced} members, ${result.attendance_synced} attendance.`
                        );
                      } else {
                        setError(result.errors?.join(", ") || "Resend failed");
                      }
                      await loadSyncStatus();
                    } catch (e: unknown) {
                      setError(getErrorMessage(e, "Resend failed"));
                    } finally {
                      setSyncTriggering(false);
                    }
                  }}
                  style={{ padding: "9px 18px", fontSize: 13 }}
                >
                  Resend everything
                </button>

                {syncStatusData?.sync_in_progress && (
                  <button
                    className="button ghost"
                    onClick={async () => {
                      setError(null);
                      try {
                        await syncConfigUpdate(
                          false,
                          syncApiUrl.trim() || undefined,
                          syncApiKey.trim() || undefined
                        );
                        setSyncEnabled(false);
                        await loadSyncStatus();
                        showToast("Stopped sync");
                      } catch (e: any) {
                        setError(e?.message || "Failed to stop sync");
                      }
                    }}
                    style={{ padding: "9px 18px", fontSize: 13, color: "var(--c-f87171)", borderColor: "rgba(var(--rgb-red), 0.4)" }}
                  >
                    Stop Sync
                  </button>
                )}
              </div>
            </div>
          </div>
        )}

        {/* ACCESS DEVICE TAB */}
        {activeTab === "device" && (
          <div style={{ display: "grid", gap: 18 }}>
            <DeviceSettingsSection onShowToast={showToast} />
            {isManager && (
              <SettingToggleCard
                title="Relink all"
                description="Shows a Relink all button on the Terminal audit page, for restoring from an older backup. It links terminal users to the members and staff their IDs belong to when the names match. It only changes the app; nothing is sent to the terminal."
                read={(s) => Boolean(s.relink_enabled)}
                save={settingsUpdateRelink}
                onShowToast={showToast}
              />
            )}
          </div>
        )}

        {/* 5. SYSTEM & LICENSING TAB */}
        {activeTab === "security" && (
          <div style={{ display: "grid", gap: 18 }}>
            {isManager && (
              <SettingToggleCard
                title="Warn when the computer's date looks wrong"
                description="At start-up, warns if the date is more than 1 day earlier than the last time the app was used, or more than 7 days later. It only warns: staff can carry on, and that is written to the audit log."
                load={() => clockCheck().then((c) => c.enabled)}
                save={clockCheckSetEnabled}
                onShowToast={showToast}
              />
            )}
            {/* License & Device Info */}
            <div
              style={{
                background: "var(--c-141417)",
                borderRadius: 10,
                padding: "20px 24px",
                border: "1px solid var(--c-27272e)",
                boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
              }}
            >
              <h4 style={{ margin: "0 0 16px", fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>Gym License & Device Information</h4>
              <div style={{ display: "grid", gap: 12, background: "var(--c-0c0c0e)", padding: 16, borderRadius: 8, border: "1px solid var(--c-27272e)" }}>
                {gymName && (
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                    <span style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>Gym / Facility Name:</span>
                    <span style={{ color: "var(--c-ffffff)", fontWeight: 600, fontSize: 14 }}>{gymName}</span>
                  </div>
                )}
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                  <span style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>Device Installation Code:</span>
                  <span style={{ color: "var(--c-ffffff)", fontFamily: "monospace", fontSize: 13, background: "rgba(var(--rgb-ov), 0.08)", border: "1px solid rgba(var(--rgb-ov), 0.15)", padding: "4px 10px", borderRadius: 4, fontWeight: 600 }}>
                    {installCode || "-"}
                  </span>
                </div>
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                  <span style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>License Status:</span>
                  <span
                    style={{
                      color: licensed ? "var(--c-4ade80)" : "var(--c-f87171)",
                      fontWeight: 600,
                      fontSize: 13,
                    }}
                  >
                    {licensed ? "Licensed & Active" : "Unlicensed"}
                  </span>
                </div>
                {expiresAt && (
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                    <span style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>Expiration Date:</span>
                    <span style={{ color: "var(--c-f1f5f9)", fontSize: 13, fontWeight: 500 }}>
                      {new Date(expiresAt).toLocaleDateString()}
                    </span>
                  </div>
                )}
              </div>
            </div>

            {/* Database Backup & Restore */}
            <div
              style={{
                background: "var(--c-141417)",
                borderRadius: 10,
                padding: "20px 24px",
                border: "1px solid var(--c-27272e)",
                boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
              }}
            >
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", flexWrap: "wrap", gap: 16 }}>
                <div>
                  <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>Database Backup & Restore</h4>
                  <div style={{ fontSize: 13, color: "var(--c-94a3b8)", marginTop: 4, maxWidth: 480, lineHeight: 1.4 }}>
                    Exports everything: members, plans, payments, attendance, groups, history, settings and the door
                    terminal's links, faces, fingerprints and cards. Import only works on a fresh install. After an
                    import the terminal is switched off; check its settings, then turn it on.
                  </div>
                </div>

                <div style={{ display: "flex", gap: 10 }}>
                  <button
                    className="button"
                    disabled={busy}
                    onClick={async () => {
                      setError(null);
                      setBusy(true);
                      try {
                        const bundle = await exportData();
                        const suggested = `gym-data-export-${new Date()
                          .toISOString()
                          .slice(0, 19)
                          .replace(/[:T]/g, "-")}.json`;
                        const target = await save({
                          defaultPath: suggested,
                          filters: [{ name: "JSON", extensions: ["json"] }],
                        });
                        if (!target) return;
                        await writeTextFile(target as string, JSON.stringify(bundle, null, 2));
                        showToast("Data exported successfully");
                      } catch (e: any) {
                        setError(e?.message || "Failed to export data");
                      } finally {
                        setBusy(false);
                      }
                    }}
                    style={{ fontSize: 13, padding: "9px 18px" }}
                  >
                    Export Data
                  </button>

                  <button
                    className="button ghost"
                    disabled={busy}
                    onClick={async () => {
                      setError(null);
                      setBusy(true);
                      try {
                        const selected = await open({
                          multiple: false,
                          filters: [{ name: "JSON", extensions: ["json"] }],
                        });
                        if (!selected) return;
                        const filePath = Array.isArray(selected) ? selected[0] : selected;
                        const text = await readTextFile(filePath as string);
                        const parsed: ExportBundleV1 = JSON.parse(text);
                        const ok = await importData(parsed);
                        if (!ok) throw new Error("Import failed");
                        alert("Import successful! Restart the application to apply changes.");
                      } catch (e: any) {
                        setError(e?.message || "Failed to import data");
                      } finally {
                        setBusy(false);
                      }
                    }}
                    style={{ fontSize: 13, padding: "9px 18px" }}
                  >
                    Import Data
                  </button>
                </div>
              </div>
            </div>
          </div>
        )}

        {/* 5. ACCOUNT / ACCOUNTS TAB */}
        {activeTab === "account" && (
          <div style={{ display: "grid", gap: 18 }}>
            {/* My Profile Credentials Card */}
            <div
              style={{
                background: "var(--c-141417)",
                borderRadius: 10,
                padding: "20px 24px",
                border: "1px solid var(--c-27272e)",
                boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
              }}
            >
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", flexWrap: "wrap", gap: 16, marginBottom: 16 }}>
                <div>
                  <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>
                    My Account Profile
                  </h4>
                  <div style={{ fontSize: 13, color: "var(--c-94a3b8)", marginTop: 4 }}>
                    Your active session account credentials and role access level.
                  </div>
                </div>
              </div>

              <div
                style={{
                  background: "var(--c-0c0c0e)",
                  borderRadius: 8,
                  border: "1px solid var(--c-27272e)",
                  overflow: "hidden",
                }}
              >
                <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left", fontSize: 13 }}>
                  <thead>
                    <tr style={{ background: "var(--c-18181b)", color: "var(--c-94a3b8)", borderBottom: "1px solid var(--c-27272e)" }}>
                      <th style={{ padding: "10px 14px", fontWeight: 600 }}>Username</th>
                      <th style={{ padding: "10px 14px", fontWeight: 600 }}>Role</th>
                      <th style={{ padding: "10px 14px", fontWeight: 600 }}>PIN</th>
                      <th style={{ padding: "10px 14px", fontWeight: 600, textAlign: "right" }}>Action</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr style={{ borderBottom: "1px solid var(--c-1f1f26)" }}>
                      <td style={{ padding: "12px 14px", color: "var(--c-ffffff)", fontWeight: 600 }}>
                        {currentUser?.username || "-"}
                      </td>
                      <td style={{ padding: "12px 14px" }}>
                        <span
                          style={{
                            fontSize: 12,
                            fontWeight: 600,
                            color: ROLE_COLOUR[currentUser?.role ?? "staff"] ?? "var(--c-38bdf8)",
                          }}
                        >
                          {ROLE_LABEL[currentUser?.role ?? "staff"] ?? "Staff"}
                        </span>
                      </td>
                      <td style={{ padding: "12px 14px", fontFamily: "monospace", letterSpacing: "0.2em", color: "var(--c-cbd5e1)", fontSize: 13 }}>
                        ••••
                      </td>
                      <td style={{ padding: "12px 14px", textAlign: "right" }}>
                        <button
                          className="button ghost"
                          onClick={() => {
                            if (currentUser) {
                              setSelfUsername(currentUser.username);
                              setSelfOldPin("");
                              setSelfPin("");
                              setError(null);
                            }
                            setShowEditSelfModal(true);
                          }}
                          style={{
                            fontSize: 12,
                            padding: "5px 12px",
                            display: "inline-flex",
                            alignItems: "center",
                            gap: 6,
                          }}
                        >
                          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                            <path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7" />
                            <path d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z" />
                          </svg>
                          Edit Credentials
                        </button>
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>
            </div>

            {/* Edit My Credentials Modal */}
            {showEditSelfModal && (
              <div className="modal-backdrop" onClick={() => !selfSaving && setShowEditSelfModal(false)}>
                <div
                  className="modal"
                  onClick={(e) => e.stopPropagation()}
                  style={{
                    background: "var(--c-141417)",
                    border: "1px solid var(--c-27272e)",
                    borderRadius: 12,
                    padding: 24,
                    maxWidth: 420,
                    width: "100%",
                    boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.8 * var(--shade-k)))",
                  }}
                >
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 16 }}>
                    <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
                      Edit My Login Credentials
                    </h3>
                    <button
                      onClick={() => setShowEditSelfModal(false)}
                      disabled={selfSaving}
                      style={{ background: "none", border: "none", color: "var(--c-94a3b8)", cursor: "pointer", fontSize: 16 }}
                    >
                      ✕
                    </button>
                  </div>

                  {selfModalError && (
                    <div
                      style={{
                        background: "rgba(239, 68, 68, 0.12)",
                        border: "1px solid rgba(239, 68, 68, 0.3)",
                        borderRadius: 6,
                        padding: "8px 12px",
                        color: "var(--c-f87171)",
                        fontSize: 12.5,
                        marginBottom: 14,
                      }}
                    >
                      {selfModalError}
                    </div>
                  )}

                  <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
                    <div>
                      <label className="label" style={{ marginTop: 0, marginBottom: 5 }}>Username</label>
                      <input
                        className="input"
                        value={selfUsername}
                        onChange={(e) => {
                          setSelfUsername(e.target.value);
                          setSelfModalError(null);
                        }}
                        style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                      />
                    </div>

                    <div>
                      <label className="label" style={{ marginTop: 0, marginBottom: 5 }}>Current 4-Digit PIN</label>
                      <div style={{ position: "relative" }}>
                        <input
                          className="input"
                          type={showSelfOldPinInput ? "text" : "password"}
                          placeholder="••••"
                          value={selfOldPin}
                          onChange={(e) => {
                            setSelfOldPin(e.target.value.replace(/\D/g, "").slice(0, 4));
                            setSelfModalError(null);
                          }}
                          maxLength={4}
                          style={{
                            background: "var(--c-0c0c0e)",
                            borderColor: "var(--c-27272e)",
                            letterSpacing: "0.25em",
                            textAlign: "center",
                            fontSize: 16,
                            paddingRight: 36,
                          }}
                        />
                        <button
                          type="button"
                          onClick={() => setShowSelfOldPinInput((s) => !s)}
                          style={{
                            position: "absolute",
                            right: 8,
                            top: "50%",
                            transform: "translateY(-50%)",
                            background: "none",
                            border: "none",
                            color: "var(--c-94a3b8)",
                            cursor: "pointer",
                            padding: 4,
                            display: "flex",
                          }}
                        >
                          {showSelfOldPinInput ? (
                            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                              <path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19m-6.72-1.07a3 3 0 1 1-4.24-4.24" />
                              <line x1="1" y1="1" x2="23" y2="23" />
                            </svg>
                          ) : (
                            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                              <path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z" />
                              <circle cx="12" cy="12" r="3" />
                            </svg>
                          )}
                        </button>
                      </div>
                    </div>

                    <div>
                      <label className="label" style={{ marginTop: 0, marginBottom: 5 }}>New 4-Digit PIN (optional)</label>
                      <div style={{ position: "relative" }}>
                        <input
                          className="input"
                          type={showSelfNewPinInput ? "text" : "password"}
                          placeholder="•••• (leave blank to keep)"
                          value={selfPin}
                          onChange={(e) => {
                            setSelfPin(e.target.value.replace(/\D/g, "").slice(0, 4));
                            setSelfModalError(null);
                          }}
                          maxLength={4}
                          style={{
                            background: "var(--c-0c0c0e)",
                            borderColor: "var(--c-27272e)",
                            letterSpacing: "0.25em",
                            textAlign: "center",
                            fontSize: 16,
                            paddingRight: 36,
                          }}
                        />
                        <button
                          type="button"
                          onClick={() => setShowSelfNewPinInput((s) => !s)}
                          style={{
                            position: "absolute",
                            right: 8,
                            top: "50%",
                            transform: "translateY(-50%)",
                            background: "none",
                            border: "none",
                            color: "var(--c-94a3b8)",
                            cursor: "pointer",
                            padding: 4,
                            display: "flex",
                          }}
                        >
                          {showSelfNewPinInput ? (
                            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                              <path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19m-6.72-1.07a3 3 0 1 1-4.24-4.24" />
                              <line x1="1" y1="1" x2="23" y2="23" />
                            </svg>
                          ) : (
                            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                              <path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z" />
                              <circle cx="12" cy="12" r="3" />
                            </svg>
                          )}
                        </button>
                      </div>
                    </div>

                    <div style={{ display: "flex", gap: 10, justifyContent: "flex-end", marginTop: 8 }}>
                      <button
                        className="button ghost"
                        onClick={() => setShowEditSelfModal(false)}
                        disabled={selfSaving}
                        style={{ fontSize: 13 }}
                      >
                        Cancel
                      </button>
                      <button
                        className="button"
                        disabled={selfSaving}
                        onClick={async () => {
                          if (!currentUser) return;
                          if (!selfUsername.trim()) {
                            setSelfModalError("Username cannot be empty");
                            return;
                          }
                          if (selfPin.trim()) {
                            if (selfPin.trim().length !== 4) {
                              setSelfModalError("New PIN must be exactly 4 digits");
                              return;
                            }
                            if (!selfOldPin.trim() || selfOldPin.trim().length !== 4) {
                              setSelfModalError("Please enter your current 4-digit PIN to set a new PIN");
                              return;
                            }
                          }

                          setSelfModalError(null);
                          setSelfSaving(true);
                          try {
                            const updated = await userUpdateSelf(currentUser.id, {
                              username: selfUsername.trim(),
                              old_pin: selfOldPin.trim() || undefined,
                              pin: selfPin.trim() || undefined,
                            });
                            setCurrentUser(updated);
                            setSelfOldPin("");
                            setSelfPin("");
                            setShowEditSelfModal(false);
                            showToast("Account credentials updated successfully");
                            if (isManager) {
                              await loadUsers();
                            }
                          } catch (e: any) {
                            console.error("Failed to update profile credentials:", e);
                            setSelfModalError(getErrorMessage(e, "Failed to update profile credentials"));
                          } finally {
                            setSelfSaving(false);
                          }
                        }}
                        style={{ fontSize: 13 }}
                      >
                        {selfSaving ? "Saving..." : "Save Credentials"}
                      </button>
                    </div>
                  </div>
                </div>
              </div>
            )}

            {/* Manager and supervisor view: the accounts they may manage. */}
            {canManageStaff && (
              <div
                style={{
                  background: "var(--c-141417)",
                  borderRadius: 10,
                  padding: "20px 24px",
                  border: "1px solid var(--c-27272e)",
                  boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
                }}
              >
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 14, marginBottom: 16 }}>
                  <div>
                    <h4 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: "var(--c-ffffff)" }}>
                      System User Accounts & Role Permissions
                    </h4>
                    <div style={{ fontSize: 13, color: "var(--c-94a3b8)", marginTop: 4 }}>
                      Create and manage user accounts with Manager or Staff role permissions.
                    </div>
                  </div>

                  <button
                    className="button"
                    onClick={() => {
                      setEditingUser(null);
                      setUserFormUsername("");
                      setUserFormRole("staff");
                      setUserFormPin("");
                      setUserModalError(null);
                      setShowUserModal(true);
                    }}
                    style={{ fontSize: 12.5, padding: "7px 14px" }}
                  >
                    + Add New User
                  </button>
                </div>

                <div
                  style={{
                    background: "var(--c-0c0c0e)",
                    border: "1px solid var(--c-27272e)",
                    borderRadius: 8,
                    overflow: "hidden",
                  }}
                >
                  <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left", fontSize: 13 }}>
                    <thead>
                      <tr style={{ background: "var(--c-18181b)", color: "var(--c-94a3b8)", borderBottom: "1px solid var(--c-27272e)" }}>
                        <th style={{ padding: "10px 14px", fontWeight: 600 }}>Username</th>
                        <th style={{ padding: "10px 14px", fontWeight: 600 }}>Role</th>
                        <th style={{ padding: "10px 14px", fontWeight: 600 }}>PIN</th>
                        <th style={{ padding: "10px 14px", fontWeight: 600 }}>Created Date</th>
                        <th style={{ padding: "10px 14px", fontWeight: 600, textAlign: "right" }}>Actions</th>
                      </tr>
                    </thead>
                    <tbody>
                      {usersLoading ? (
                        <tr>
                          <td colSpan={5} style={{ padding: 24, textAlign: "center", color: "var(--c-94a3b8)" }}>
                            Loading user accounts...
                          </td>
                        </tr>
                      ) : users.length === 0 ? (
                        <tr>
                          <td colSpan={5} style={{ padding: 24, textAlign: "center", color: "var(--c-94a3b8)" }}>
                            No users found.
                          </td>
                        </tr>
                      ) : (
                        users.map((u) => {
                          const isSelf = currentUser?.id === u.id;
                          return (
                            <tr key={u.id} style={{ borderBottom: "1px solid var(--c-1f1f26)" }}>
                              <td style={{ padding: "10px 14px", color: "var(--c-ffffff)", fontWeight: 600 }}>
                                {u.username}
                                {isSelf && (
                                  <span style={{ marginLeft: 8, fontSize: 11, background: "rgba(var(--rgb-ov), 0.08)", padding: "2px 6px", borderRadius: 4, color: "var(--c-94a3b8)" }}>
                                    You
                                  </span>
                                )}
                                {isDefaultAccount(u.username) && (
                                  <span style={{ marginLeft: 8, fontSize: 11, background: "rgba(var(--rgb-ov), 0.08)", padding: "2px 6px", borderRadius: 4, color: "var(--c-94a3b8)" }}>
                                    Built-in
                                  </span>
                                )}
                              </td>
                              <td style={{ padding: "10px 14px" }}>
                                <span
                                  style={{
                                    fontSize: 12,
                                    fontWeight: 600,
                                    color:
                                      u.role === "admin"
                                        ? "var(--c-4ade80)"
                                        : u.role === "supervisor"
                                        ? "var(--c-fbbf24)"
                                        : "var(--c-38bdf8)",
                                  }}
                                >
                                  {ROLE_LABEL[u.role] ?? u.role}
                                </span>
                              </td>
                              <td style={{ padding: "10px 14px", fontFamily: "monospace", letterSpacing: "0.2em", color: "var(--c-cbd5e1)", fontSize: 13 }}>
                                ••••
                              </td>
                              <td style={{ padding: "10px 14px", color: "var(--c-94a3b8)", fontSize: 12 }}>
                                {new Date(u.created_at).toLocaleDateString()}
                              </td>
                              <td style={{ padding: "10px 14px", textAlign: "right" }}>
                                <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
                                  <button
                                    className="button ghost"
                                    onClick={() => {
                                      setEditingUser(u);
                                      setUserFormUsername(u.username);
                                      setUserFormRole(u.role as "admin" | "supervisor" | "staff");
                                      setUserFormPin("");
                                      setUserModalError(null);
                                      setShowUserModal(true);
                                    }}
                                    style={{ fontSize: 12, padding: "4px 10px" }}
                                  >
                                    Edit / Reset PIN
                                  </button>
                                  {isManager && u.role !== "admin" && (
                                    <button
                                      className="button ghost"
                                      onClick={() => setPermissionsUser(u)}
                                      style={{ fontSize: 12, padding: "4px 10px" }}
                                    >
                                      Permissions
                                    </button>
                                  )}
                                  {!isSelf && !isDefaultAdmin(u.username) && (
                                    <button
                                      className="button ghost"
                                      onClick={() => setDeletingUser(u)}
                                      style={{ fontSize: 12, padding: "4px 10px", color: "var(--c-f87171)", borderColor: "rgba(239, 68, 68, 0.3)" }}
                                    >
                                      Delete
                                    </button>
                                  )}
                                </div>
                              </td>
                            </tr>
                          );
                        })
                      )}
                    </tbody>
                  </table>
                </div>
              </div>
            )}

            {permissionsUser && (
              <UserPermissionsModal
                user={permissionsUser}
                onClose={() => setPermissionsUser(null)}
                onSaved={() => showToast(`Permissions saved for ${permissionsUser.username}`)}
              />
            )}

            {/* Add / Edit User Modal */}
            {showUserModal && (
              <div className="modal-backdrop" onClick={() => !userSaving && setShowUserModal(false)}>
                <div
                  className="modal"
                  onClick={(e) => e.stopPropagation()}
                  style={{
                    background: "var(--c-141417)",
                    border: "1px solid var(--c-27272e)",
                    borderRadius: 12,
                    padding: 24,
                    maxWidth: 420,
                    width: "100%",
                    boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.8 * var(--shade-k)))",
                  }}
                >
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 16 }}>
                    <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
                      {editingUser ? `Edit Account (${editingUser.username})` : "Create New User Account"}
                    </h3>
                    <button
                      onClick={() => setShowUserModal(false)}
                      disabled={userSaving}
                      style={{ background: "none", border: "none", color: "var(--c-94a3b8)", cursor: "pointer", fontSize: 16 }}
                    >
                      ✕
                    </button>
                  </div>

                  {userModalError && (
                    <div
                      style={{
                        background: "rgba(239, 68, 68, 0.12)",
                        border: "1px solid rgba(239, 68, 68, 0.3)",
                        borderRadius: 6,
                        padding: "8px 12px",
                        color: "var(--c-f87171)",
                        fontSize: 12.5,
                        marginBottom: 14,
                      }}
                    >
                      {userModalError}
                    </div>
                  )}

                  <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
                    <div>
                      <label className="label" style={{ marginTop: 0, marginBottom: 5 }}>Username</label>
                      <input
                        className="input"
                        placeholder="e.g. staff1"
                        value={userFormUsername}
                        disabled={!!editingUser && isDefaultAccount(editingUser.username)}
                        title={editingUser && isDefaultAccount(editingUser.username) ? "Built-in accounts keep their name" : undefined}
                        onChange={(e) => {
                          setUserFormUsername(e.target.value);
                          setUserModalError(null);
                        }}
                        style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                      />
                    </div>

                    <div>
                      <label className="label" style={{ marginTop: 0, marginBottom: 5 }}>Role Permission</label>
                      <div style={{ position: "relative", width: "100%" }}>
                        <select
                          className="select"
                          value={userFormRole}
                          disabled={!!editingUser && isDefaultAccount(editingUser.username)}
                          onChange={(e) => {
                            setUserFormRole(e.target.value as "admin" | "supervisor" | "staff");
                            setUserModalError(null);
                          }}
                          style={{
                            background: "var(--c-0c0c0e)",
                            borderColor: "var(--c-27272e)",
                            fontSize: 13.5,
                            padding: "10px 38px 10px 14px",
                            height: 42,
                            appearance: "none",
                            WebkitAppearance: "none",
                            MozAppearance: "none",
                            cursor: "pointer",
                            width: "100%",
                          }}
                        >
                          <option value="staff">Staff (Limited Access)</option>
                          <option value="supervisor">Supervisor (Staff &amp; Accounts)</option>
                          {/* Only an admin can make another admin. */}
                          {isManager && <option value="admin">Manager (Full Access)</option>}
                        </select>
                        <div
                          style={{
                            position: "absolute",
                            right: 12,
                            top: "50%",
                            transform: "translateY(-50%)",
                            pointerEvents: "none",
                            color: "var(--c-94a3b8)",
                            display: "flex",
                            alignItems: "center",
                          }}
                        >
                          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                            <polyline points="6 9 12 15 18 9" />
                          </svg>
                        </div>
                      </div>
                    </div>

                    <div>
                      <label className="label" style={{ marginTop: 0, marginBottom: 5 }}>
                        {editingUser ? "Reset 4-Digit PIN (leave blank to keep)" : "Initial 4-Digit PIN"}
                      </label>
                      <div style={{ position: "relative" }}>
                        <input
                          className="input"
                          type={showUserFormPinInput ? "text" : "password"}
                          placeholder="••••"
                          value={userFormPin}
                          onChange={(e) => {
                            setUserFormPin(e.target.value.replace(/\D/g, "").slice(0, 4));
                            setUserModalError(null);
                          }}
                          maxLength={4}
                          style={{
                            background: "var(--c-0c0c0e)",
                            borderColor: "var(--c-27272e)",
                            letterSpacing: "0.25em",
                            textAlign: "center",
                            fontSize: 16,
                            paddingRight: 36,
                          }}
                        />
                        <button
                          type="button"
                          onClick={() => setShowUserFormPinInput((s) => !s)}
                          style={{
                            position: "absolute",
                            right: 8,
                            top: "50%",
                            transform: "translateY(-50%)",
                            background: "none",
                            border: "none",
                            color: "var(--c-94a3b8)",
                            cursor: "pointer",
                            padding: 4,
                            display: "flex",
                          }}
                        >
                          {showUserFormPinInput ? (
                            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                              <path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19m-6.72-1.07a3 3 0 1 1-4.24-4.24" />
                              <line x1="1" y1="1" x2="23" y2="23" />
                            </svg>
                          ) : (
                            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                              <path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z" />
                              <circle cx="12" cy="12" r="3" />
                            </svg>
                          )}
                        </button>
                      </div>
                    </div>

                    <div style={{ display: "flex", gap: 10, justifyContent: "flex-end", marginTop: 8 }}>
                      <button
                        className="button ghost"
                        onClick={() => setShowUserModal(false)}
                        disabled={userSaving}
                        style={{ fontSize: 13 }}
                      >
                        Cancel
                      </button>
                      <button
                        className="button"
                        disabled={userSaving}
                        onClick={async () => {
                          if (!userFormUsername.trim()) {
                            setUserModalError("Username cannot be empty");
                            return;
                          }
                          if (!editingUser && (!userFormPin.trim() || userFormPin.trim().length !== 4)) {
                            setUserModalError("Initial PIN must be exactly 4 digits");
                            return;
                          }
                          if (editingUser && userFormPin.trim() && userFormPin.trim().length !== 4) {
                            setUserModalError("PIN must be exactly 4 digits");
                            return;
                          }

                          setUserModalError(null);
                          setUserSaving(true);
                          try {
                            if (editingUser) {
                              await userUpdate(editingUser.id, {
                                username: userFormUsername.trim(),
                                pin: userFormPin.trim() || undefined,
                                role: userFormRole,
                              });
                              showToast(`User '${userFormUsername.trim()}' updated successfully`);
                            } else {
                              await userCreate({
                                username: userFormUsername.trim(),
                                pin: userFormPin.trim(),
                                role: userFormRole,
                              });
                              showToast(`User '${userFormUsername.trim()}' created successfully`);
                            }
                            setShowUserModal(false);
                            await loadUsers();
                          } catch (e: any) {
                            console.error("Failed to save user account:", e);
                            setUserModalError(getErrorMessage(e, "Failed to save user account"));
                          } finally {
                            setUserSaving(false);
                          }
                        }}
                        style={{ fontSize: 13 }}
                      >
                        {userSaving ? "Saving..." : editingUser ? "Update User" : "Create User"}
                      </button>
                    </div>
                  </div>
                </div>
              </div>
            )}

            {/* In-App Delete User Confirmation Modal */}
            {deletingUser && (
              <div className="modal-backdrop" onClick={() => !deleteSaving && setDeletingUser(null)}>
                <div
                  className="modal"
                  onClick={(e) => e.stopPropagation()}
                  style={{
                    background: "var(--c-141417)",
                    border: "1px solid var(--c-27272e)",
                    borderRadius: 12,
                    padding: "24px 22px",
                    maxWidth: 380,
                    width: "100%",
                    boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.8 * var(--shade-k)))",
                    textAlign: "center",
                  }}
                >
                  <div
                    style={{
                      width: 40,
                      height: 40,
                      borderRadius: "50%",
                      background: "rgba(239, 68, 68, 0.15)",
                      border: "1px solid rgba(239, 68, 68, 0.3)",
                      display: "grid",
                      placeItems: "center",
                      margin: "0 auto 14px",
                      color: "var(--c-f87171)",
                    }}
                  >
                    <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                      <path d="M3 6h18" />
                      <path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6" />
                      <path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2" />
                    </svg>
                  </div>

                  <h3 style={{ margin: "0 0 8px", fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
                    Delete User Account
                  </h3>
                  <p style={{ margin: "0 0 16px", fontSize: 13, color: "var(--c-94a3b8)", lineHeight: 1.5 }}>
                    Are you sure you want to delete user <strong style={{ color: "var(--c-ffffff)" }}>'{deletingUser.username}'</strong>? This account will permanently lose system access.
                  </p>

                  {deleteModalError && (
                    <div
                      style={{
                        background: "rgba(239, 68, 68, 0.12)",
                        border: "1px solid rgba(239, 68, 68, 0.3)",
                        borderRadius: 6,
                        padding: "8px 12px",
                        color: "var(--c-f87171)",
                        fontSize: 12.5,
                        marginBottom: 14,
                      }}
                    >
                      {deleteModalError}
                    </div>
                  )}

                  <div style={{ display: "flex", gap: 10 }}>
                    <button
                      className="button ghost"
                      onClick={() => setDeletingUser(null)}
                      disabled={deleteSaving}
                      style={{ flex: 1, fontSize: 13 }}
                    >
                      Cancel
                    </button>
                    <button
                      className="button"
                      disabled={deleteSaving}
                      onClick={async () => {
                        setDeleteSaving(true);
                        setDeleteModalError(null);
                        try {
                          await userDelete(deletingUser.id);
                          showToast(`User '${deletingUser.username}' deleted successfully`);
                          setDeletingUser(null);
                          await loadUsers();
                        } catch (e: any) {
                          console.error("Failed to delete user:", e);
                          setDeleteModalError(getErrorMessage(e, "Failed to delete user account"));
                        } finally {
                          setDeleteSaving(false);
                        }
                      }}
                      style={{ flex: 1, fontSize: 13, background: "var(--c-dc2626)", borderColor: "var(--c-dc2626)" }}
                    >
                      {deleteSaving ? "Deleting..." : "Delete Account"}
                    </button>
                  </div>
                </div>
              </div>
            )}
          </div>
        )}

        {/* 6. HEALTH METRICS STANDARDS TAB */}
        {activeTab === "health_metrics" && (
          <div style={{ display: "grid", gap: 18 }}>
            <HealthMetricsSettingsSection />
          </div>
        )}
      </div>

      {/* Subtle Company Branding Footer */}
      <div
        style={{
          marginTop: 36,
          paddingTop: 18,
          borderTop: "1px solid var(--c-1f1f26)",
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          color: "var(--c-64748b)",
          fontSize: 12,
        }}
      >
        <span style={{ fontWeight: 600, color: "var(--c-cbd5e1)", letterSpacing: "0.04em" }}>SHALOPS DIGITALS</span>
        <span style={{ fontFamily: "monospace", color: "var(--c-94a3b8)" }}>0993971420 | 0909205909</span>
      </div>
    </div>
  );
}

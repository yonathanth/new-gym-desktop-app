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
  userSetSignInAllowed,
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
import SmsSettingsSection from "../components/SmsSettingsSection";
import { isPlanColorsEnabled, setPlanColorsEnabled } from "../utils/planColorsConfig";
import {
  setAttendanceSessionTrackingEnabled,
  useAttendanceSessionTracking,
} from "../utils/attendanceSessionConfig";
import {
  setAddonSubscriptionsEnabled,
  useAddonSubscriptions,
} from "../utils/addonSubscriptionsConfig";
import FinanceStartDateCard from "../components/FinanceStartDateCard";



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
  const canGeneral = can("settings.general");

  // Active Tab
  const [activeTab, setActiveTab] = useState<SettingsTab>(initialTab || (canGeneral ? "general" : "account"));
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
  // themselves too. Account stays for everyone (it holds your own PIN).
  const tabs: TabItem[] = [
    canGeneral ? { id: "general", label: "General" } : null,
    can("finance.settings") || can("finance.reset") ? { id: "finance", label: "Finance" } : null,
    can("settings.manage") ? { id: "sms", label: "SMS & Messaging" } : null,
    can("settings.sync") ? { id: "sync", label: "Cloud Sync" } : null,
    can("devices.configure") || can("devices.queue.manage") ? { id: "device", label: "Access Device" } : null,
    { id: "account", label: canManageStaff ? "Accounts" : "Account" },
    isManager ? { id: "security", label: "License & System" } : null,
    can("settings.manage") ? { id: "health_metrics", label: "Health Standards" } : null,
  ].filter((t): t is TabItem => t !== null);

  useEffect(() => {
    if (!tabs.some((t) => t.id === activeTab)) setActiveTab(tabs[0]?.id ?? "account");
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
  const [syncHasKey, setSyncHasKey] = useState(false);
  // A typed key, or the one already saved (which the backend never sends back).
  const syncKeyReady = syncApiKey.trim() !== "" || syncHasKey;
  const [syncStatusData, setSyncStatusData] = useState<SyncStatus | null>(null);
  const [syncTesting, setSyncTesting] = useState<boolean>(false);
  const [syncTriggering, setSyncTriggering] = useState<boolean>(false);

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
        setSyncHasKey(config.has_key);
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
        {activeTab === "general" && canGeneral && (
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
                    onClick={async () => {
                      try {
                        await setMode("gc");
                        showToast("Calendar switched to Gregorian (GC)");
                      } catch (e: any) {
                        setError(e?.message || "Could not change the calendar");
                      }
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
                    onClick={async () => {
                      try {
                        await setMode("et");
                        showToast("Calendar switched to Ethiopian (EC)");
                      } catch (e: any) {
                        setError(e?.message || "Could not change the calendar");
                      }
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

            {canGeneral && (
              <SettingToggleCard
                title="Show plan colors on attendance"
                description="Live attendance and check-in mark each member with their plan's color, so staff can tell plans apart at a glance. Colors are optional and set when creating or editing a plan; add-ons always show in their own colors."
                load={async () => isPlanColorsEnabled()}
                save={async (on) => setPlanColorsEnabled(on)}
                onShowToast={showToast}
              />
            )}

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
            {isManager && <FinanceStartDateCard onShowToast={showToast} onError={setError} />}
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
        {activeTab === "sms" && <SmsSettingsSection onShowToast={showToast} onError={setError} />}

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
                          if (!key && !syncHasKey) {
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
                  placeholder={syncHasKey ? "Saved. Type a new key to replace it" : "Enter API key"}
                  value={syncApiKey}
                  onChange={(e) => setSyncApiKey(e.target.value)}
                  onBlur={async () => {
                    try {
                      await syncConfigUpdate(
                        syncEnabled,
                        syncApiUrl.trim() || undefined,
                        syncApiKey.trim() || undefined
                      );
                      if (syncApiKey.trim()) setSyncHasKey(true);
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
                  disabled={syncTesting || !syncApiUrl.trim() || !syncKeyReady}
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
                  disabled={syncTriggering || !syncApiUrl.trim() || !syncKeyReady}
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
                  disabled={syncTriggering || !syncApiUrl.trim() || !syncKeyReady}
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
                          // Admins block supervisors and staff; supervisors block staff.
                          const canBlock = (role: string) =>
                            currentUser?.role === "admin"
                              ? role === "supervisor" || role === "staff"
                              : currentUser?.role === "supervisor" && role === "staff";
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
                                {u.login_disabled && (
                                  <span
                                    title="Not on the sign-in screen and cannot sign in"
                                    style={{ marginLeft: 8, fontSize: 11, background: "rgba(239, 68, 68, 0.12)", padding: "2px 6px", borderRadius: 4, color: "var(--c-fca5a5)" }}
                                  >
                                    Blocked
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
                                  {!isSelf && canBlock(u.role) && (
                                    <button
                                      className="button ghost"
                                      onClick={async () => {
                                        setError(null);
                                        try {
                                          const updated = await userSetSignInAllowed(u.id, !!u.login_disabled);
                                          setUsers((list) => list.map((x) => (x.id === u.id ? updated : x)));
                                          showToast(updated.login_disabled ? `${u.username} can no longer sign in` : `${u.username} can sign in again`);
                                        } catch (e) {
                                          setError(getErrorMessage(e, "Could not change sign-in"));
                                        }
                                      }}
                                      style={{ fontSize: 12, padding: "4px 10px" }}
                                    >
                                      {u.login_disabled ? "Allow sign-in" : "Block sign-in"}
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

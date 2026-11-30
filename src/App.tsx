import { useEffect, useState, type ReactNode } from "react";
import "./styles.css";
import ServicesPage from "./pages/ServicesPage";
import MembersPage from "./pages/MembersPage";
import GroupsPage from "./pages/GroupsPage";
import DeviceReconcilePage from "./pages/DeviceReconcilePage";
import AuditLogPage from "./pages/AuditLogPage";
import NotificationsPage from "./pages/NotificationsPage";
import SettingsPage from "./pages/SettingsPage";
import Layout from "./components/Layout";
import AttendancePage from "./pages/AttendancePage";
import AttendanceScanPage from "./pages/AttendanceScanPage";
import LicenseGate from "./pages/LicenseGate";
import PinGate from "./pages/PinGate";
import ClockCheckDialog from "./components/ClockCheckDialog";
import RootRecoveryPage from "./pages/RootRecoveryPage";
import MemberDetailPage from "./pages/MemberDetailPage";
import MemberModal from "./components/MemberModal";
import AnalyticsPage from "./pages/AnalyticsPage";
import LogsPage from "./pages/LogsPage";
import FinancialPage from "./pages/FinancialPage";
import ReportsPage from "./pages/ReportsPage";
import HealthMetricsHistoryPage from "./pages/HealthMetricsHistoryPage";
import PotentialCustomersPage from "./pages/PotentialCustomersPage";
import OnlinePaymentsPage from "./pages/OnlinePaymentsPage";
import StaffPage from "./pages/StaffPage";
import SmsPage from "./pages/SmsPage";
import ServiceUsagePage from "./pages/ServiceUsagePage";
import InventoryPage from "./pages/InventoryPage";
import { INVENTORY_ENABLED } from "./utils/inventory";
import SchedulesPage from "./pages/SchedulesPage";
import SplashScreen from "./components/SplashScreen";
import StatusPopup from "./components/StatusPopup";
import { licenseStatus, triggerStatusEngine } from "./api/tauri";
import { listen } from "@tauri-apps/api/event";
import { AuthProvider, useAuth } from "./AuthContext";

type RouteKey =
  | "dashboard"
  | "services"
  | "schedules"
  | "service_usage"
  | "inventory"
  | "members"
  | "groups"
  | "potential_customers"
  | "online_payments"
  | "staff"
  | "sms"
  | "notifications"
  | "settings"
  | "analytics"
  | "attendance"
  | "attendance_scan"
  | "logs"
  | "finance"
  | "reports"
  | "health_metrics_history"
  | "device_reconcile"
  | "audit_log";

interface StatusPopupData {
  title: string;
  message: string;
  member_id: number;
  member_name: string;
  old_status: string;
  new_status: string;
}

function App() {
  const { currentUser, isManager, can } = useAuth();
  const [route, setRoute] = useState<RouteKey>("members");
  const [routeParams, setRouteParams] = useState<any>(null);
  const [activeModal, setActiveModal] = useState<string | null>(null);
  // Anything done inside a member's details (renewals, add-ons, freezes, edits)
  // can change their row, so the list re-reads when the details close.
  const closeMemberDetail = () => {
    setRouteParams(null);
    window.dispatchEvent(new CustomEvent("members:refresh"));
  };
  const [statusPopupData, setStatusPopupData] =
    useState<StatusPopupData | null>(null);

  // App initialization state
  const [appState, setAppState] = useState<
    "splash" | "license" | "pin" | "ready"
  >("splash");
  const [initializationComplete, setInitializationComplete] = useState(false);

  // Listen for lock app event
  useEffect(() => {
    function onLock() {
      setAppState("pin");
    }
    function onAppNavigate(e: Event) {
      const customEvent = e as CustomEvent;
      if (customEvent.detail?.route) {
        setRoute(customEvent.detail.route);
        setRouteParams(customEvent.detail.tab ? { tab: customEvent.detail.tab } : customEvent.detail.params || null);
      }
    }
    window.addEventListener("app:lock", onLock);
    window.addEventListener("app:navigate", onAppNavigate);
    return () => {
      window.removeEventListener("app:lock", onLock);
      window.removeEventListener("app:navigate", onAppNavigate);
    };
  }, []);

  // Listen for status popup events
  useEffect(() => {
    if (appState !== "ready") return;

    let unlisten: (() => void) | null = null;

    (async () => {
      try {
        unlisten = await listen<StatusPopupData>(
          "member:status_popup",
          (event) => {
            if (event?.payload) {
              setStatusPopupData(event.payload);
            }
          }
        );
      } catch (error) {
        console.error("Failed to listen for status popup events:", error);
      }
    })();

    return () => {
      unlisten?.();
    };
  }, [appState]);

  // Perform all initialization checks during splash
  useEffect(() => {
    let alive = true;

    async function initializeApp() {
      try {
        // Run automatic status transitions first (background task)
        triggerStatusEngine().catch((err) => {
          console.warn("Status engine failed on startup:", err);
        });

        // Check license status
        const licenseStatus_ = await licenseStatus();
        if (!alive) return;

        if (!licenseStatus_.licensed) {
          setAppState("license");
          setInitializationComplete(true);
          return;
        }

        // The application is always locked on start
        setAppState("pin");
        setInitializationComplete(true);
      } catch (error) {
        console.error("Initialization error:", error);
        if (!alive) return;
        setAppState("license");
        setInitializationComplete(true);
      }
    }

    // Start initialization after a short delay to ensure splash shows
    const timer = setTimeout(initializeApp, 500);

    // Keep splash for minimum 2 seconds
    const splashTimer = setTimeout(() => {
      if (alive && initializationComplete) {
        // Splash time is up and initialization is complete
      }
    }, 2000);

    return () => {
      alive = false;
      clearTimeout(timer);
      clearTimeout(splashTimer);
    };
  }, []);

  // Monitor license status changes (for periodic checks and window focus)
  useEffect(() => {
    if (appState !== "ready") return;

    let alive = true;
    async function refreshLicense() {
      try {
        const st = await licenseStatus();
        if (!alive) return;
        if (!st.licensed) {
          setAppState("license");
        }
      } catch (err) {
        console.warn("License refresh failed:", err);
        if (!alive) return;
        setAppState("license");
      }
    }

    const onFocus = () => refreshLicense();
    window.addEventListener("focus", onFocus);
    const intervalId = setInterval(refreshLicense, 60_000);

    return () => {
      alive = false;
      window.removeEventListener("focus", onFocus);
      clearInterval(intervalId);
    };
  }, [appState]);

  let content: ReactNode = null;
  switch (route) {
    case "dashboard":
      content = <AttendancePage />;
      break;
    case "members":
      content = <MembersPage />;
      break;
    case "groups":
      content = <GroupsPage focusGroupId={routeParams?.groupId} startMemberId={routeParams?.startMemberId} />;
      break;
    case "device_reconcile":
      content = <DeviceReconcilePage onBack={() => setRoute("members")} />;
      break;
    case "audit_log":
      // Managers only; the backend refuses the query for anyone else too.
      content = isManager ? <AuditLogPage /> : <AttendancePage />;
      break;
    case "staff":
      // Each screen below is refused by the backend too; this just avoids a page of errors.
      content = can("staff.view") ? <StaffPage /> : <AttendancePage />;
      break;
    case "attendance":
      content = <AttendancePage />;
      break;
    case "attendance_scan":
      content = <AttendanceScanPage />;
      break;
    case "analytics":
      content = can("analytics.view") ? <AnalyticsPage /> : <AttendancePage />;
      break;
    case "services":
      content = <ServicesPage />;
      break;
    case "schedules":
      content = <SchedulesPage />;
      break;
    case "service_usage":
      content = (
        <ServiceUsagePage
          onNavigateToMember={(id) => {
            setRouteParams({ memberId: id });
            setRoute("members");
          }}
        />
      );
      break;
    case "inventory":
      content = INVENTORY_ENABLED ? <InventoryPage /> : <AttendancePage />;
      break;
    case "finance":
      content = <FinancialPage />;
      break;
    case "sms":
      content = <SmsPage />;
      break;
    case "settings":
      content = <SettingsPage initialTab={routeParams?.tab} />;
      break;
    case "notifications":
      content = <NotificationsPage />;
      break;
    case "potential_customers":
      content = <PotentialCustomersPage />;
      break;
    case "online_payments":
      content = <OnlinePaymentsPage />;
      break;
    case "logs":
      content = <LogsPage />;
      break;
    case "reports":
      content = can("reports.view") ? <ReportsPage /> : <AttendancePage />;
      break;
    case "health_metrics_history":
      content = (
        <HealthMetricsHistoryPage
          memberId={routeParams?.memberId}
          onBack={() => {
            // Return to the member detail overlay in Members
            const id = routeParams?.memberId;
            setRouteParams(id ? { memberId: id } : null);
            setRoute("members");
          }}
        />
      );
      break;
    default:
      content = <AttendancePage />;
  }

  // Show splash screen until initialization is complete
  if (appState === "splash" || !initializationComplete) {
    return <SplashScreen />;
  }

  // Show appropriate gate based on app state
  if (appState === "license") {
    return (
      <LicenseGate
        onLicensed={async () => {
          setAppState("pin");
        }}
      />
    );
  }

  if (appState === "pin") {
    return <PinGate onUnlocked={() => setAppState("ready")} />;
  }

  // If root developer logs in, show dedicated emergency recovery page
  if (currentUser?.role === "root") {
    return (
      <RootRecoveryPage
        onExit={async () => {
          try {
            const st = await licenseStatus();
            if (!st.licensed) {
              setAppState("license");
            } else {
              setAppState("pin");
            }
          } catch {
            setAppState("license");
          }
        }}
      />
    );
  }

  return (
    <Layout currentRoute={route} onNavigate={(r) => setRoute(r as RouteKey)}>
      {content}
      {/* Global event listeners for lightweight navigation/modals */}
      <EventBridge
        onNavigate={setRoute}
        onOpenModal={setActiveModal}
        onSetParams={setRouteParams}
      />
      {activeModal === "add_member" ? (
        <MemberModal open={true} onClose={() => setActiveModal(null)} />
      ) : null}
      {/* Every "open member" link lands here; without the permission it never opens. */}
      {route === "members" && routeParams?.memberId && can("members.detail.view") ? (
        <div
          className="modal-backdrop"
          onClick={closeMemberDetail}
        >
          <div
            onClick={(e) => e.stopPropagation()}
            style={{
              width: "92%",
              maxWidth: 980,
              maxHeight: "90vh",
              overflowY: "auto",
              borderRadius: 12,
              boxShadow: "0 20px 50px rgba(var(--rgb-shade), calc(0.8 * var(--shade-k)))",
            }}
          >
            <MemberDetailPage
              id={routeParams.memberId}
              onBack={closeMemberDetail}
            />
          </div>
        </div>
      ) : null}
      {statusPopupData && (
        <StatusPopup
          data={statusPopupData}
          onClose={() => setStatusPopupData(null)}
        />
      )}
    </Layout>
  );
}

export default function Root() {
  return (
    <AuthProvider>
      <App />
      <ClockCheckDialog />
    </AuthProvider>
  );
}

// Lightweight event bridge to avoid wiring router now
function EventBridge({
  onNavigate,
  onOpenModal,
  onSetParams,
}: {
  onNavigate: (r: RouteKey) => void;
  onOpenModal: (id: string | null) => void;
  onSetParams: (p: any) => void;
}) {
  useEffect(() => {
    function onNav(e: any) {
      if (e?.detail?.route === "member_detail") {
        onSetParams({ memberId: e.detail.id });
        onNavigate("members");
      }
      if (e?.detail?.route === "health_metrics_history") {
        onSetParams({ memberId: e.detail.memberId });
        onNavigate("health_metrics_history");
      }
      if (e?.detail?.route === "analytics") {
        onNavigate("analytics");
      }
    }
    function onModal(e: any) {
      if (e?.detail?.modal) onOpenModal(e.detail.modal);
    }
    window.addEventListener("app:navigate", onNav as any);
    window.addEventListener("app:openModal", onModal as any);
    return () => {
      window.removeEventListener("app:navigate", onNav as any);
      window.removeEventListener("app:openModal", onModal as any);
    };
  }, [onNavigate, onOpenModal]);
  return null;
}

// removed temp modal

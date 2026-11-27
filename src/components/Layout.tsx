import { type ReactNode, useEffect, useState } from "react";
import { notificationUnreadCount, deviceUnlockDoor, inventoryPendingCount, onlinePaymentsWaiting } from "../api/tauri";
import { useActiveAccessDevice } from "../utils/accessDevice";
import { useAuth } from "../AuthContext";
import { useTheme } from "../utils/theme";
import { MoonIcon, SunIcon } from "./ThemeToggle";
import AccessRestrictedModal from "./AccessRestrictedModal";
import Dsf881GateMenu from "./Dsf881GateMenu";
import { INVENTORY_ENABLED } from "../utils/inventory";

interface LayoutProps {
  children: ReactNode;
  currentRoute: string;
  onNavigate: (route: string) => void;
  title?: string;
}

export default function Layout({
  children,
  currentRoute,
  onNavigate,
  title = "",
}: LayoutProps) {
  const { currentUser, isManager, can, logout } = useAuth();
  const [theme, setTheme] = useTheme();
  const [unreadCount, setUnreadCount] = useState<number>(0);
  const [stockWaiting, setStockWaiting] = useState<number>(0);
  const [paymentsWaiting, setPaymentsWaiting] = useState<number>(0);
  const { terminalSelected, terminalActive, terminalConnected, isDsf881, loading: deviceLoading } =
    useActiveAccessDevice();
  const [unlocking, setUnlocking] = useState(false);
  const [doorMessage, setDoorMessage] = useState<string | null>(null);
  const [showStaffRestrictedModal, setShowStaffRestrictedModal] = useState(false);
  const [collapsed, setCollapsed] = useState<boolean>(() => {
    try {
      return localStorage.getItem("gym_sidebar_collapsed") === "true";
    } catch {
      return false;
    }
  });

  const [showHelpModal, setShowHelpModal] = useState(false);

  const toggleSidebar = () => {
    setCollapsed((prev) => {
      const next = !prev;
      try {
        localStorage.setItem("gym_sidebar_collapsed", String(next));
      } catch {}
      return next;
    });
  };

  useEffect(() => {
    let mounted = true;
    (async () => {
      try {
        const count = await notificationUnreadCount();
        if (mounted) setUnreadCount(count);
      } catch {}
    })();
    return () => {
      mounted = false;
    };
  }, [currentRoute]);

  // Online renewals waiting for staff; collected from the website every few minutes.
  useEffect(() => {
    let mounted = true;
    const refresh = () =>
      onlinePaymentsWaiting()
        .then((n) => mounted && setPaymentsWaiting(n))
        .catch(() => undefined);
    refresh();
    const timer = setInterval(refresh, 60_000);
    window.addEventListener("online-payments:changed", refresh);
    return () => {
      mounted = false;
      clearInterval(timer);
      window.removeEventListener("online-payments:changed", refresh);
    };
  }, [currentRoute, currentUser?.id]);

  // Stock handed to whoever is signed in, still to be accepted.
  useEffect(() => {
    if (!INVENTORY_ENABLED) return;
    let mounted = true;
    const refresh = () =>
      inventoryPendingCount()
        .then((n) => mounted && setStockWaiting(n))
        .catch(() => undefined);
    refresh();
    window.addEventListener("inventory:changed", refresh);
    return () => {
      mounted = false;
      window.removeEventListener("inventory:changed", refresh);
    };
  }, [currentRoute, currentUser?.id]);

  return (
    <div style={{ display: "flex", height: "100vh", width: "100vw", overflow: "hidden" }}>
      {/* Expandable / Collapsible Sidebar */}
      <aside
        style={{
          width: collapsed ? 64 : 220,
          minWidth: collapsed ? 64 : 220,
          flexShrink: 0,
          background: "var(--color-surface)",
          borderRight: "1px solid var(--c-27272e)",
          padding: "0 0 12px 0",
          display: "flex",
          flexDirection: "column",
          height: "100vh",
          position: "sticky",
          top: 0,
          transition: "width 180ms cubic-bezier(0.4, 0, 0.2, 1), min-width 180ms cubic-bezier(0.4, 0, 0.2, 1)",
          boxSizing: "border-box",
          zIndex: 20,
          userSelect: "none",
        }}
      >
        {/* Top Space with continuing navbar border line all the way to the left */}
        <div
          style={{
            height: 48,
            minHeight: 48,
            display: "flex",
            alignItems: "center",
            borderBottom: "1px solid var(--c-27272e)",
            boxSizing: "border-box",
            flexShrink: 0,
          }}
        />

        {/* Navigation Items */}
        <div
          style={{
            display: "flex",
            flexDirection: "column",
            gap: 6,
            flex: 1,
            overflowY: collapsed ? "visible" : "auto",
            overflowX: "visible",
            paddingTop: 14,
          }}
        >
          <NavItem
            icon={<MembersIcon />}
            label="Members"
            active={currentRoute === "members"}
            collapsed={collapsed}
            onClick={() => onNavigate("members")}
          />
          <NavItem
            icon={<GroupsIcon />}
            label="Groups"
            active={currentRoute === "groups"}
            collapsed={collapsed}
            onClick={() => onNavigate("groups")}
          />
          <NavItem
            icon={<ServiceUsageIcon />}
            label="Drop-Ins"
            active={currentRoute === "service_usage"}
            collapsed={collapsed}
            onClick={() => onNavigate("service_usage")}
          />
          {INVENTORY_ENABLED && (
            <NavItem
              icon={<InventoryIcon />}
              label={stockWaiting > 0 ? `Inventory (${stockWaiting})` : "Inventory"}
              active={currentRoute === "inventory"}
              collapsed={collapsed}
              onClick={() => onNavigate("inventory")}
            />
          )}
          <NavItem
            icon={<AttendanceScanIcon />}
            label="Attendance"
            active={currentRoute === "attendance_scan"}
            collapsed={collapsed}
            onClick={() => onNavigate("attendance_scan")}
          />
          <NavItem
            icon={<CheckInsIcon />}
            label="Check-ins"
            active={currentRoute === "attendance"}
            collapsed={collapsed}
            onClick={() => onNavigate("attendance")}
          />
          <NavItem
            icon={<PotentialCustomersIcon />}
            label="Prospects"
            active={currentRoute === "potential_customers"}
            collapsed={collapsed}
            onClick={() => onNavigate("potential_customers")}
          />
          <NavItem
            icon={<FinanceIcon />}
            label={paymentsWaiting > 0 ? `Online Payments (${paymentsWaiting})` : "Online Payments"}
            active={currentRoute === "online_payments"}
            collapsed={collapsed}
            onClick={() => onNavigate("online_payments")}
          />
          {(can("finance.view.own_today") || can("finance.view.today") || can("finance.view.range")) && (
            <NavItem
              icon={<FinanceIcon />}
              label="Finance"
              active={currentRoute === "finance"}
              collapsed={collapsed}
              onClick={() => onNavigate("finance")}
            />
          )}
          <NavItem
            icon={<StaffIcon />}
            label="Staff"
            active={currentRoute === "staff"}
            collapsed={collapsed}
            onClick={() => {
              // Supervisors run the floor, so the staff screen is theirs by default.
              if (!can("staff.view")) {
                setShowStaffRestrictedModal(true);
              } else {
                onNavigate("staff");
              }
            }}
          />
          <NavItem
            icon={<ServicesIcon />}
            label="Services"
            active={currentRoute === "services"}
            collapsed={collapsed}
            onClick={() => onNavigate("services")}
          />
          <NavItem
            icon={<SchedulesIcon />}
            label="Schedules"
            active={currentRoute === "schedules"}
            collapsed={collapsed}
            onClick={() => onNavigate("schedules")}
          />
          {/* Admins, or whoever an admin granted it; the backend checks too. */}
          {can("analytics.view") && (
            <NavItem
              icon={<AnalyticsIcon />}
              label="Analytics"
              active={currentRoute === "analytics"}
              collapsed={collapsed}
              onClick={() => onNavigate("analytics")}
            />
          )}
          <NavItem
            icon={<SmsIcon />}
            label="SMS"
            active={currentRoute === "sms"}
            collapsed={collapsed}
            onClick={() => onNavigate("sms")}
          />
          {/* Managers only, and the backend refuses the query for anyone else. */}
          {isManager && (
            <NavItem
              icon={<AuditIcon />}
              label="Activity Log"
              active={currentRoute === "audit_log"}
              collapsed={collapsed}
              onClick={() => onNavigate("audit_log")}
            />
          )}
        </div>

        {/* Bottom Section: Settings, Help & Account */}
        <div style={{ display: "flex", flexDirection: "column", gap: 6, paddingTop: 10, borderTop: "1px solid var(--c-1f1f26)" }}>
          <NavItem
            icon={<GearIcon />}
            label="Settings"
            active={currentRoute === "settings"}
            collapsed={collapsed}
            onClick={() => onNavigate("settings")}
          />

          <NavItem
            icon={<HelpIcon />}
            label="Help"
            active={false}
            collapsed={collapsed}
            onClick={() => setShowHelpModal(true)}
          />

          {/* Subtle separator for user profile */}
          <div
            style={{
              height: 1,
              background: "var(--c-27272e)",
              margin: "8px 4px 10px",
              opacity: 0.9,
            }}
          />

          <NavItem
            icon={<UserAccountIcon />}
            label={currentUser?.username || "Account"}
            active={false}
            collapsed={collapsed}
            onClick={() => {
              window.dispatchEvent(
                new CustomEvent("app:navigate", {
                  detail: { route: "settings", tab: "account" },
                })
              );
            }}
          />
        </div>

        {/* Floating Collapse / Expand Handle sticking out on the border edge */}
        <button
          onClick={toggleSidebar}
          title={collapsed ? "Expand sidebar" : "Collapse sidebar"}
          style={{
            position: "absolute",
            right: -12,
            bottom: 28,
            width: 24,
            height: 24,
            borderRadius: "50%",
            background: "var(--c-141417)",
            border: "1px solid var(--c-3f3f4c)",
            color: "var(--c-ffffff)",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            cursor: "pointer",
            boxShadow: "0 2px 8px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
            zIndex: 50,
            transition: "all 140ms ease",
            padding: 0,
          }}
          onMouseEnter={(e) => {
            e.currentTarget.style.background = "var(--c-22222a)";
            e.currentTarget.style.borderColor = "var(--c-ffffff)";
            e.currentTarget.style.transform = "scale(1.12)";
          }}
          onMouseLeave={(e) => {
            e.currentTarget.style.background = "var(--c-141417)";
            e.currentTarget.style.borderColor = "var(--c-3f3f4c)";
            e.currentTarget.style.transform = "scale(1)";
          }}
        >
          {collapsed ? <ChevronRightIcon /> : <ChevronLeftIcon />}
        </button>
      </aside>

      {/* Main App Content Viewport */}
      <main
        style={{
          display: "flex",
          flexDirection: "column",
          flex: 1,
          minWidth: 0,
          height: "100vh",
          overflow: "hidden",
        }}
      >
        <header
          style={{
            height: 48,
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            padding: "0 16px",
            background: "var(--color-surface)",
            borderBottom: "1px solid var(--c-27272e)",
            position: "sticky",
            top: 0,
            zIndex: 10,
            flexShrink: 0,
          }}
        >
          <div style={{ fontWeight: 600, color: "var(--c-ffffff)", fontSize: 14 }}>{title}</div>
          <div style={{ display: "flex", gap: 8 }}>
            {/*
              Opening the door is a front-desk action that can be needed from any
              screen, so it lives here rather than only on the attendance page. Given a
              label and width rather than an icon: it is the one control here that
              physically admits somebody, and it should not be a guess among glyphs.
              Every press is attributed to the signed-in user and written to the door
              audit log, and it is refused outright when the terminal is not connected
              rather than queued to fire later onto an empty lobby.
            */}
            {/*
              Shown only when something is wrong: a steady "connected" badge on every
              screen is noise, while a lost terminal is exactly what nobody notices
              until a deactivated member walks in. Links to the device settings, where
              the last contact time and the fix live.
            */}
            {!deviceLoading && terminalActive && !terminalConnected && (
              <button
                type="button"
                title="The door terminal has not contacted this computer in the last 45 seconds. Members can still get in, but changes made here will not reach it until it reconnects."
                onClick={() => {
                  window.dispatchEvent(
                    new CustomEvent("app:navigate", {
                      detail: { route: "settings", tab: "device" },
                    })
                  );
                }}
                style={{
                  display: "inline-flex",
                  alignItems: "center",
                  gap: 7,
                  height: 34,
                  padding: "0 12px",
                  borderRadius: 8,
                  border: "1px solid rgba(var(--rgb-amber), 0.35)",
                  background: "rgba(var(--rgb-amber), 0.10)",
                  color: "var(--c-fbbf24)",
                  fontSize: 12.5,
                  fontWeight: 600,
                  cursor: "pointer",
                  whiteSpace: "nowrap",
                }}
              >
                <DeviceOfflineIcon />
                Device offline
              </button>
            )}
            {terminalSelected && currentUser && (
              <button
                type="button"
                title={doorMessage ?? undefined}
                disabled={unlocking}
                onClick={async () => {
                  if (unlocking) return;
                  setUnlocking(true);
                  setDoorMessage(null);
                  try {
                    await deviceUnlockDoor();
                    setDoorMessage("Gate opened");
                  } catch (e: unknown) {
                    const msg =
                      e && typeof e === "object" && "message" in e
                        ? String((e as { message?: unknown }).message)
                        : typeof e === "string"
                        ? e
                        : "Could not open the gate";
                    setDoorMessage(msg);
                  } finally {
                    setUnlocking(false);
                    window.setTimeout(() => setDoorMessage(null), 4000);
                  }
                }}
                style={{
                  display: "inline-flex",
                  alignItems: "center",
                  justifyContent: "center",
                  gap: 8,
                  minWidth: 148,
                  height: 34,
                  padding: "0 16px",
                  marginRight: 4,
                  borderRadius: 8,
                  border: "1px solid rgba(var(--rgb-silver), 0.28)",
                  background: unlocking ? "rgba(var(--rgb-silver), 0.16)" : "rgba(var(--rgb-silver), 0.07)",
                  color: "var(--color-silver)",
                  fontSize: 13,
                  fontWeight: 600,
                  cursor: unlocking ? "progress" : "pointer",
                  whiteSpace: "nowrap",
                }}
              >
                <DoorIcon opening={unlocking} />
                {doorMessage ?? (unlocking ? "Opening..." : "Open Gate")}
              </button>
            )}
            {/* Several DS-F881 doors: the button opens the default one, this picks any. */}
            {terminalSelected && isDsf881 && currentUser && (
              <Dsf881GateMenu
                onResult={(message) => {
                  setDoorMessage(message);
                  window.setTimeout(() => setDoorMessage(null), 4000);
                }}
              />
            )}
            <HeaderIconButton
              title={theme === "dark" ? "Switch to light mode" : "Switch to dark mode"}
              onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
            >
              {theme === "dark" ? <SunIcon /> : <MoonIcon />}
            </HeaderIconButton>
            <HeaderIconButton
              title="Notifications"
              onClick={() => onNavigate("notifications")}
              badgeCount={unreadCount}
              active={currentRoute === "notifications"}
            >
              <BellIcon />
            </HeaderIconButton>
            <HeaderIconButton
              title="Settings"
              onClick={() => {
                window.dispatchEvent(
                  new CustomEvent("app:navigate", {
                    detail: { route: "settings", tab: "general" },
                  })
                );
              }}
              active={currentRoute === "settings"}
            >
              <GearIcon />
            </HeaderIconButton>

            <HeaderIconButton
              title="Logout"
              onClick={() => {
                logout();
                window.dispatchEvent(new CustomEvent("app:lock"));
              }}
            >
              <LogoutIcon />
            </HeaderIconButton>
          </div>
        </header>

        {/* Staff Access Restricted Modal */}
        <AccessRestrictedModal
          open={showStaffRestrictedModal}
          title="Manager Access Required"
          message="Please switch to a Manager account to access this page."
          onClose={() => setShowStaffRestrictedModal(false)}
        />

        <div
          style={{
            padding: 16,
            overflowY: "auto",
            overflowX: "hidden",
            flex: 1,
            minHeight: 0,
            minWidth: 0,
            width: "100%",
            boxSizing: "border-box",
          }}
        >
          {children}
        </div>
      </main>

      {/* Help & Support Modal */}
      {showHelpModal && (
        <div className="modal-backdrop" onClick={() => setShowHelpModal(false)}>
          <div
            className="modal"
            onClick={(e) => e.stopPropagation()}
            style={{ width: 380, textAlign: "center", padding: 24 }}
          >
            <h3 style={{ margin: "0 0 8px", color: "var(--c-ffffff)", fontSize: 17, fontWeight: 700 }}>
              Shalops Gym Management System
            </h3>
            <p style={{ margin: "0 0 18px", color: "var(--c-94a3b8)", fontSize: 13 }}>
              Version 2.0
            </p>
            <div
              style={{
                background: "var(--c-141417)",
                borderRadius: 8,
                padding: 14,
                border: "1px solid var(--c-27272e)",
                marginBottom: 18,
                textAlign: "left",
                fontSize: 12,
                color: "var(--c-cbd5e1)",
                display: "grid",
                gap: 8,
              }}
            >
              <div style={{ display: "flex", justifyContent: "space-between" }}>
                <span style={{ color: "var(--c-94a3b8)" }}>Developer:</span>
                <span style={{ fontWeight: 600, color: "var(--c-ffffff)" }}>SHALOPS DIGITALS</span>
              </div>
              <div style={{ display: "flex", justifyContent: "space-between" }}>
                <span style={{ color: "var(--c-94a3b8)" }}>Helpline:</span>
                <span style={{ fontFamily: "monospace", color: "var(--c-ffffff)" }}>0993971420 | 0909205909</span>
              </div>
            </div>
            <button
              className="button"
              onClick={() => setShowHelpModal(false)}
              style={{ width: "100%" }}
            >
              Close
            </button>
          </div>
        </div>
      )}
    </div>
  );
}

function NavItem({
  icon,
  label,
  active,
  collapsed,
  onClick,
}: {
  icon: ReactNode;
  label: string;
  active?: boolean;
  collapsed?: boolean;
  onClick?: () => void;
}) {
  const [hovered, setHovered] = useState(false);

  return (
    <div style={{ position: "relative", width: "100%" }}>
      <button
        onClick={onClick}
        onMouseEnter={() => setHovered(true)}
        onMouseLeave={() => setHovered(false)}
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: collapsed ? "center" : "flex-start",
          gap: 12,
          padding: collapsed ? "10px 0" : "10px 14px",
          borderRadius: 8,
          background: active ? "rgba(var(--rgb-ov), 0.12)" : hovered ? "rgba(var(--rgb-ov), 0.05)" : "transparent",
          border: active ? "1px solid rgba(var(--rgb-ov), 0.28)" : hovered ? "1px solid rgba(var(--rgb-ov), 0.1)" : "1px solid transparent",
          color: active || hovered ? "var(--c-ffffff)" : "var(--c-94a3b8)",
          fontWeight: active ? 600 : 500,
          cursor: "pointer",
          width: collapsed ? "44px" : "calc(100% - 16px)",
          margin: collapsed ? "0 auto" : "0 8px",
          transition: "all 140ms ease",
          boxSizing: "border-box",
          boxShadow: active ? "0 2px 10px rgba(var(--rgb-shade), calc(0.3 * var(--shade-k)))" : "none",
          position: "relative",
        }}
      >
        <span
          style={{
            display: "grid",
            placeItems: "center",
            width: 20,
            height: 20,
            flexShrink: 0,
            color: active || hovered ? "var(--c-ffffff)" : "currentColor",
          }}
        >
          {icon}
        </span>
        {!collapsed && (
          <span
            style={{
              fontSize: 13.5,
              whiteSpace: "nowrap",
              overflow: "hidden",
              textOverflow: "ellipsis",
              textAlign: "left",
              letterSpacing: active ? "-0.01em" : "normal",
            }}
          >
            {label}
          </span>
        )}
      </button>

      {/* Floating Tooltip when Collapsed */}
      {collapsed && hovered && (
        <div
          style={{
            position: "absolute",
            left: 64,
            top: "50%",
            transform: "translateY(-50%)",
            background: "var(--c-18181b)",
            color: "var(--c-ffffff)",
            border: "1px solid var(--c-33333f)",
            borderRadius: 6,
            padding: "5px 10px",
            fontSize: 12,
            fontWeight: 600,
            whiteSpace: "nowrap",
            boxShadow: "0 6px 20px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
            pointerEvents: "none",
            zIndex: 1000,
          }}
        >
          {label}
        </div>
      )}
    </div>
  );
}

function HeaderIconButton({
  title,
  children,
  onClick,
  badgeCount,
  active,
}: {
  title: string;
  children: ReactNode;
  onClick?: () => void;
  badgeCount?: number;
  active?: boolean;
}) {
  const [hovered, setHovered] = useState(false);

  return (
    <div style={{ position: "relative" }}>
      <button
        title={title}
        onClick={onClick}
        onMouseEnter={() => setHovered(true)}
        onMouseLeave={() => setHovered(false)}
        style={{
          width: 34,
          height: 34,
          borderRadius: 6,
          display: "grid",
          placeItems: "center",
          background: active ? "rgba(var(--rgb-ov), 0.14)" : hovered ? "rgba(var(--rgb-ov), 0.08)" : "var(--color-surface-2)",
          border: active ? "1px solid rgba(var(--rgb-ov), 0.3)" : hovered ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid var(--c-27272e)",
          color: active || hovered ? "var(--c-ffffff)" : "var(--c-94a3b8)",
          cursor: "pointer",
          position: "relative",
          transition: "all 140ms ease",
          boxShadow: active ? "0 2px 10px rgba(var(--rgb-shade), calc(0.4 * var(--shade-k)))" : "none",
        }}
      >
        {children}
        <span
          id="notif-badge"
          style={{
            position: "absolute",
            top: -3,
            right: -3,
            minWidth: 16,
            height: 16,
            padding: "0 3px",
            borderRadius: 999,
            background: "var(--c-ef4444)",
            color: "white",
            fontSize: 10,
            fontWeight: 700,
            display: (badgeCount ?? 0) > 0 ? "flex" : "none",
            alignItems: "center",
            justifyContent: "center",
          }}
        >
          {(badgeCount ?? 0) > 99 ? "99+" : badgeCount}
        </span>
      </button>

      {/* Floating Header Tooltip */}
      {hovered && (
        <div
          style={{
            position: "absolute",
            top: 42,
            right: 0,
            background: "var(--c-18181b)",
            color: "var(--c-ffffff)",
            border: "1px solid var(--c-33333f)",
            borderRadius: 6,
            padding: "5px 10px",
            fontSize: 12,
            fontWeight: 600,
            whiteSpace: "nowrap",
            boxShadow: "0 6px 20px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
            pointerEvents: "none",
            zIndex: 1000,
          }}
        >
          {title}
        </div>
      )}
    </div>
  );
}

// ---- Clean SVGs matching monochrome design ----

function ChevronLeftIcon() {
  return (
    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
      <path d="M15 18l-6-6 6-6" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function ChevronRightIcon() {
  return (
    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
      <path d="M9 18l6-6-6-6" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function MembersIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
      <path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
      <circle cx="9" cy="7" r="4" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
      <path d="M22 21v-2a4 4 0 0 0-3-3.87" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
      <path d="M16 3.13a4 4 0 0 1 0 7.75" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function GroupsIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="12" cy="7" r="3" />
      <circle cx="5" cy="10" r="2.5" />
      <circle cx="19" cy="10" r="2.5" />
      <path d="M7 20v-1a5 5 0 0 1 10 0v1" />
      <path d="M1.5 20v-.5A3.5 3.5 0 0 1 6 16.2" />
      <path d="M22.5 20v-.5a3.5 3.5 0 0 0-4.5-3.3" />
    </svg>
  );
}

function PotentialCustomersIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
      <path d="M16 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
      <circle cx="8.5" cy="7" r="4" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
      <line x1="20" y1="8" x2="20" y2="14" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
      <line x1="23" y1="11" x2="17" y2="11" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function AttendanceScanIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
      <path d="M3 7V5a2 2 0 0 1 2-2h2" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
      <path d="M17 3h2a2 2 0 0 1 2 2v2" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
      <path d="M21 17v2a2 2 0 0 1-2 2h-2" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
      <path d="M7 21H5a2 2 0 0 1-2-2v-2" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
      <line x1="7" y1="12" x2="17" y2="12" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
    </svg>
  );
}

function CheckInsIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
      <rect x="3" y="4" width="18" height="18" rx="2" stroke="currentColor" strokeWidth="1.8" />
      <line x1="16" y1="2" x2="16" y2="6" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
      <line x1="8" y1="2" x2="8" y2="6" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
      <line x1="3" y1="10" x2="21" y2="10" stroke="currentColor" strokeWidth="1.8" />
      <path d="M9 16l2 2 4-4" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function StaffIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
      <path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
      <circle cx="12" cy="7" r="4" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function ServicesIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
      <rect x="3" y="3" width="7" height="7" rx="1.5" stroke="currentColor" strokeWidth="1.8" />
      <rect x="14" y="3" width="7" height="7" rx="1.5" stroke="currentColor" strokeWidth="1.8" />
      <rect x="14" y="14" width="7" height="7" rx="1.5" stroke="currentColor" strokeWidth="1.8" />
      <rect x="3" y="14" width="7" height="7" rx="1.5" stroke="currentColor" strokeWidth="1.8" />
    </svg>
  );
}

function SchedulesIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
      <rect x="3" y="4" width="18" height="17" rx="2" stroke="currentColor" strokeWidth="1.8" />
      <line x1="3" y1="9" x2="21" y2="9" stroke="currentColor" strokeWidth="1.8" />
      <line x1="8" y1="2" x2="8" y2="6" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
      <line x1="16" y1="2" x2="16" y2="6" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
      <circle cx="8" cy="13" r="1" fill="currentColor" />
      <circle cx="12" cy="13" r="1" fill="currentColor" />
      <circle cx="16" cy="13" r="1" fill="currentColor" />
      <circle cx="8" cy="17" r="1" fill="currentColor" />
      <circle cx="12" cy="17" r="1" fill="currentColor" />
      <circle cx="16" cy="17" r="1" fill="currentColor" />
    </svg>
  );
}

function AnalyticsIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
      <line x1="18" y1="20" x2="18" y2="10" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
      <line x1="12" y1="20" x2="12" y2="4" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
      <line x1="6" y1="20" x2="6" y2="14" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
    </svg>
  );
}

function FinanceIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
      <rect x="2" y="5" width="20" height="14" rx="2" stroke="currentColor" strokeWidth="1.8" />
      <line x1="2" y1="10" x2="22" y2="10" stroke="currentColor" strokeWidth="1.8" />
    </svg>
  );
}

function SmsIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
      <path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function AuditIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
      <polyline points="14 2 14 8 20 8" />
      <line x1="9" y1="13" x2="15" y2="13" />
      <line x1="9" y1="17" x2="13" y2="17" />
    </svg>
  );
}

function GearIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
      <circle cx="12" cy="12" r="3" stroke="currentColor" strokeWidth="1.8" />
      <path
        d="M19.4 15a7.96 7.96 0 0 0 .6-3c0-.36-.02-.72-.06-1.06L22 9l-2-3.5-2.5 1a7.88 7.88 0 0 0-1.52-.93L15.5 3h-3l-.48 2.57c-.54.26-1.05.57-1.52.93L8 5.5 6 9l2.06 1.94c-.04.35-.06.7-.06 1.06 0 .36.02.71.06 1.06L6 15l2 3.5 2.5-1c.47.36.98.67 1.52.93L12.5 21h3l.48-2.57c.54-.26 1.05-.57 1.52-.93L20 18.5l2-3.5-2.6-1.06z"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function DeviceOfflineIcon() {
  return (
    <svg
      width="16"
      height="16"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.9"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {/* Wi-Fi arcs struck through: the terminal is out of reach, not broken. */}
      <path d="M12 20h.01" strokeWidth="2.6" />
      <path d="M8.5 16.43a5 5 0 0 1 7 0" />
      <path d="M5 12.86a10 10 0 0 1 5.17-2.7" />
      <path d="M19 12.86a10 10 0 0 0-2-1.52" />
      <path d="M2 8.82a15 15 0 0 1 4.18-2.64" />
      <path d="M22 8.82a15 15 0 0 0-11.29-3.76" />
      <path d="m2 2 20 20" />
    </svg>
  );
}

function DoorIcon({ opening }: { opening: boolean }) {
  return (
    <svg
      width="17"
      height="17"
      viewBox="0 0 24 24"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      style={{ opacity: opening ? 0.5 : 1 }}
    >
      {/* Door frame, with the leaf swung inward in perspective so it reads as open. */}
      <path d="M13 4h3a2 2 0 0 1 2 2v14" />
      <path d="M2 20h3" />
      <path d="M13 20h9" />
      <path d="M13 4.56v16.16a1 1 0 0 1-1.24.97L5 20V5.56a2 2 0 0 1 1.52-1.94l4-1A2 2 0 0 1 13 4.56Z" />
      <path d="M10 12v.01" strokeWidth="2.4" />
    </svg>
  );
}

function HelpIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
      <circle cx="12" cy="12" r="9" stroke="currentColor" strokeWidth="1.8" />
      <path d="M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
      <line x1="12" y1="17" x2="12.01" y2="17" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" />
    </svg>
  );
}

function BellIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
      <path
        d="M12 2C9.79 2 8 3.79 8 6v1.09C5.72 8.14 4 10.5 4 13v5l-2 2v1h20v-1l-2-2v-5c0-2.5-1.72-4.86-4-5.91V6c0-2.21-1.79-4-4-4z"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M9 21c.83 1.2 1.86 2 3 2s2.17-.8 3-2"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
      />
    </svg>
  );
}



function LogoutIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4" />
      <polyline points="16 17 21 12 16 7" />
      <line x1="21" y1="12" x2="9" y2="12" />
    </svg>
  );
}

function UserAccountIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2" />
      <circle cx="12" cy="7" r="4" />
    </svg>
  );
}

function InventoryIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <path d="M21 8 12 3 3 8v8l9 5 9-5Z" />
      <path d="m3 8 9 5 9-5" />
      <path d="M12 13v8" />
    </svg>
  );
}

function ServiceUsageIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <path d="M2 9a3 3 0 0 1 0 6v2a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-2a3 3 0 0 1 0-6V7a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2Z" />
      <path d="M13 5v2" />
      <path d="M13 17v2" />
      <path d="M13 11v2" />
    </svg>
  );
}

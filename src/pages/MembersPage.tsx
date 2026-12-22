import { useAuth } from "../AuthContext";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  memberCounts,
  memberList,
  type MemberListParams,
  type MemberSummaryDto,
  activatePendingMember,
  deactivateMember,
  reactivateMember,
  smsSendRenewalThankYou,
  triggerStatusEngine,
  serviceList,
  type ServiceDto,
  memberGetById,
  paymentMethodList,
  type PaymentMethodDto,
  settingsGet,
  memberSubscriptionPayment,
  type MemberSubscriptionPayment,
  memberGroupIndex,
  type GroupIndexEntry,
  isGroupPlan,
} from "../api/tauri";
import { formatDate, parseInputToISO, formatDateForInput } from "../utils/date";
import BiometricIcons from "../components/BiometricIcons";
import { useAddonSubscriptions } from "../utils/addonSubscriptionsConfig";
import AddonBadges, { useMemberAddonBadges } from "../components/AddonBadges";
import DiscountSelector from "../components/DiscountSelector";
import type { CalculateDiscountResult } from "../api/tauri";
import MemberFilterModal, { filterCount, type FilterLabels } from "../components/MemberFilterModal";
import type { MemberFilter } from "../api/tauri";
import { useCalendar } from "../CalendarContext";
import MemberFreezeModal from "../components/MemberFreezeModal";
import MemberUnfreezeModal from "../components/MemberUnfreezeModal";
import RenewAheadModal from "../components/RenewAheadModal";
import ChangePlanModal from "../components/ChangePlanModal";
import { getMemberFieldsConfig } from "../utils/memberFieldsConfig";
import {
  useActiveAccessDevice,
  useDeviceBiometrics,
  useDeviceOnDeviceIds,
} from "../utils/accessDevice";
import { useSmsOptions } from "../hooks/useSmsOptions";
import { useSponsored } from "../hooks/useSponsored";
import ConfirmModal from "../components/ConfirmModal";

type StatusFilter = "all" | "active" | "inactive" | "frozen" | "pending";

export default function MembersPage() {
  // Member totals are a business figure: without the permission the cards show a dash
  // (they still work as status filters) and the other counts are left out.
  const { can } = useAuth();
  const canStats = can("members.stats.view");
  const canDetail = can("members.detail.view");
  // Sponsored offerings are marked; only those allowed can pick one (the backend checks too).
  const { isSponsored, blocked: sponsoredBlocked } = useSponsored();
  // Whether a row's Actions menu would hold anything for this person. Each action is
  // admin/supervisor by default and checked again by the backend.
  const rowHasActions = (status: string) =>
    canDetail ||
    (status === "pending" && can("members.status")) ||
    ((status === "active" || status === "frozen") && can("members.renew")) ||
    (status === "active" && (can("members.override") || can("members.freeze") || can("members.status"))) ||
    (status === "frozen" && (can("members.freeze") || can("members.status"))) ||
    (status === "inactive" && can("members.status"));
  const { terminalSelected: terminalActive } = useActiveAccessDevice();
  // Status modals offered trainer add-ons and registration fees regardless of
  // whether those features were switched on, so a gym that does not sell training
  // was still asked about it every time it activated somebody. Read once per open
  // rather than per render: the config lives in localStorage.
  const [fieldsConfig, setFieldsConfig] = useState(getMemberFieldsConfig());
  const biometrics = useDeviceBiometrics("member");
  // Separate question from the one above: not "have we captured a face" but "does
  // the door know this person exists". A member the terminal never received cannot
  // get in no matter what the app believes about their credentials.
  const { ids: onDeviceIds, known: rosterKnown } = useDeviceOnDeviceIds("member");
  const missingFromDevice = (m: MemberSummaryDto) =>
    terminalActive && rosterKnown && !onDeviceIds.has(m.id);

  // What each member can present at the door. With the USB reader the only biometric
  // is the fingerprint stored on the member row.
  const biometricsOf = (m: MemberSummaryDto): { face: boolean; fingers: number } => {
    if (!terminalActive) return { face: false, fingers: m.has_fingerprint ? 1 : 0 };
    const b = biometrics.get(m.id);
    return { face: b?.face ?? false, fingers: b?.fingers ?? 0 };
  };

  const [counts, setCounts] = useState<{
    total: number;
    active: number;
    inactive: number;
    frozen: number;
    pending: number;
  } | null>(null);
  const [items, setItems] = useState<MemberSummaryDto[]>([]);

  // Add-ons per member, for the rows on this page only: one query per page load.
  const addonsEnabled = useAddonSubscriptions();
  const addonsByMember = useMemberAddonBadges(addonsEnabled ? items.map((m) => m.id) : []);
  const [filteredTotal, setFilteredTotal] = useState(0);
  const [loading, setLoading] = useState(false);
  const [reloading, setReloading] = useState(false);
  const [status, setStatus] = useState<StatusFilter>("all");
  const [search, setSearch] = useState("");
  const [services, setServices] = useState<ServiceDto[]>([]);
  // Each member's current group, for the badge beside their name.
  const [groupOf, setGroupOf] = useState<Map<number, GroupIndexEntry>>(new Map());
  // The combined filter from the Filters dialog, and names for its chips.
  const [filter, setFilter] = useState<MemberFilter>({});
  const [filterLabels, setFilterLabels] = useState<FilterLabels>({});
  const [showFilters, setShowFilters] = useState(false);
  const [page, setPage] = useState(0);
  const [limit, setLimit] = useState(20);
  const [sortBy, setSortBy] = useState<undefined | "start_date" | "name" | "due" | "id">("id");
  const [sortOrder, setSortOrder] = useState<"asc" | "desc">("desc");
  const [menuFor, setMenuFor] = useState<number | null>(null);
  const [paymentMethods, setPaymentMethods] = useState<PaymentMethodDto[]>([]);

  // Action modal states
  const [showActivate, setShowActivate] = useState<null | {
    memberId: number;
    date: string;
    paymentMethodId: number | "";
    includesTrainer: boolean;
    trainerAddOnAmount: string;
    recordPayment: boolean;
    /** What the books already hold, so the desk is told rather than left to guess. */
    alreadyPaid: MemberSubscriptionPayment | null;
    /** The member's plan, for pricing a discount on the charge. */
    serviceId: number | null;
  }>(null);
  const smsOptions = useSmsOptions();
  // Deactivating someone who still has paid days left is easy to do by mistake.
  const [confirmDeactivate, setConfirmDeactivate] = useState<null | { id: number; name: string; days: number }>(null);
  const deactivateNow = async (id: number) => {
    setMenuFor(null);
    try {
      await deactivateMember(id, { reason: "" });
    } catch (e) {
      // e.g. a renewal paid ahead must be cancelled first
      window.alert((e as { message?: string })?.message || "Could not deactivate this member.");
    }
    fetchCounts();
    fetchList();
  };
  const requestDeactivate = (m: MemberSummaryDto) => {
    if ((m.status === "active" || m.status === "frozen") && m.due > 3) {
      setMenuFor(null);
      setConfirmDeactivate({ id: m.id, name: m.full_name.trim(), days: m.due });
    } else {
      void deactivateNow(m.id);
    }
  };
  const [showReactivate, setShowReactivate] = useState<null | {
    memberId: number;
    serviceId: number | null;
    date: string;
    services: ServiceDto[];
    paymentMethodId: number | "";
    sendThankYouSms: boolean;
    includesTrainer: boolean;
    trainerAddOnAmount: string;
  }>(null);
  // The member taking a renewal before their current period ends.
  const [renewAheadFor, setRenewAheadFor] = useState<number | null>(null);
  // The member moving to another plan today.
  const [changePlanFor, setChangePlanFor] = useState<number | null>(null);
  const [showFreeze, setShowFreeze] = useState<null | {
    id: number;
    full_name: string;
  }>(null);
  const [showUnfreeze, setShowUnfreeze] = useState<null | {
    memberId: number;
    fullName: string;
  }>(null);
  const [activateError, setActivateError] = useState<string | null>(null);
  // Discount on the membership charge in the Activate / Reactivate dialog. Reset
  // whenever a dialog opens or the plan changes, since it was priced for that plan.
  const [chargeDiscount, setChargeDiscount] = useState<CalculateDiscountResult | null>(null);
  const [reactivateError, setReactivateError] = useState<string | null>(null);

  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);

  const fetchCounts = async () => {
    if (!canStats) return;
    try {
      const c = await memberCounts();
      setCounts(c);
    } catch {}
  };

  const fetchServices = async () => {
    try {
      const s = await serviceList();
      setServices(s);
    } catch {}
  };

  const fetchList = async () => {
    setLoading(true);
    try {
      const params: MemberListParams = {
        search: search.trim() || undefined,
        status_filter: status === "all" ? undefined : status,
        filter: filterCount(filter) > 0 ? filter : undefined,
        sort_by: sortBy,
        sort_order: sortBy ? sortOrder : undefined,
        limit,
        offset: page * limit,
      };
      const [res] = await Promise.all([
        memberList(params),
        memberGroupIndex()
          .then((idx) => setGroupOf(new Map(idx.map((e) => [e.member_id, e]))))
          .catch(() => {}),
      ]);
      setItems(res.data);
      setFilteredTotal(res.total);
    } finally {
      setLoading(false);
    }
  };

  const handleReloadStatusEngine = async () => {
    setReloading(true);
    try {
      await triggerStatusEngine();
      await Promise.all([fetchCounts(), fetchList()]);
    } catch (e) {
      console.error("Failed to trigger status engine:", e);
    } finally {
      setReloading(false);
    }
  };

  const fetchPaymentMethods = async () => {
    try {
      const pm = await paymentMethodList();
      setPaymentMethods(pm.filter((p) => p.is_active));
    } catch {}
  };

  useEffect(() => {
    fetchCounts();
    fetchServices();
    fetchPaymentMethods();
  }, []);

  useEffect(() => {
    fetchList();
  }, [status, search, filter, page, limit, sortBy, sortOrder]);

  useEffect(() => {
    function onDocClick(e: MouseEvent) {
      const target = e.target as HTMLElement;
      if (
        target.closest("[data-member-menu]") ||
        target.closest("[data-row-action]")
      ) {
        return;
      }
      setMenuFor(null);
    }
    document.addEventListener("click", onDocClick);
    return () => document.removeEventListener("click", onDocClick);
  }, []);

  // The refresh listener is registered once, so it must call the *current* loader.
  // Calling `fetchList` directly captured the first render's search, filters and
  // page, and a refresh after an edit quietly reloaded the unfiltered list while
  // the search box still showed the term.
  const fetchListRef = useRef(fetchList);
  fetchListRef.current = fetchList;
  useEffect(() => {
    function onRefresh() {
      fetchCounts();
      fetchListRef.current();
    }
    window.addEventListener("members:refresh", onRefresh);
    return () => window.removeEventListener("members:refresh", onRefresh);
  }, []);

  const handleSort = (key: "start_date" | "name" | "due" | "id") => {
    if (sortBy === key) {
      setSortOrder(sortOrder === "asc" ? "desc" : "asc");
    } else {
      setSortBy(key);
      setSortOrder("asc");
    }
  };

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 20,
        width: "100%",
        maxWidth: "100%",
        minWidth: 0,
        boxSizing: "border-box",
      }}
    >
      {/* Header & Add Button */}
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          flexWrap: "wrap",
          gap: 16,
          width: "100%",
        }}
      >
        <div>
          <h2 style={{ margin: 0, fontSize: 20, fontWeight: 700, color: "var(--c-ffffff)", letterSpacing: "-0.01em" }}>
            Members Directory
          </h2>
          <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--c-94a3b8)" }}>
            Manage gym registrations, membership tiers, biometric enrollments, and status updates.
          </p>
        </div>

        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <button
            className="button"
            onClick={() => {
              window.dispatchEvent(
                new CustomEvent("app:openModal", {
                  detail: { modal: "add_member" },
                })
              );
            }}
            style={{ fontSize: 13, padding: "8px 16px", fontWeight: 600 }}
          >
            + Add Member
          </button>
        </div>
      </div>

      {/* Summary KPI Cards */}
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(5, 1fr)",
          gap: 14,
          width: "100%",
          boxSizing: "border-box",
        }}
      >
        <SummaryCard
          label="Total"
          value={canStats ? counts?.total ?? 0 : "—"}
          active={status === "all"}
          onClick={() => {
            setStatus("all");
            setPage(0);
          }}
        />
        <SummaryCard
          label="Active"
          value={canStats ? counts?.active ?? 0 : "—"}
          active={status === "active"}
          accent="var(--c-ffffff)"
          onClick={() => {
            setStatus("active");
            setPage(0);
          }}
        />
        <SummaryCard
          label="Pending"
          value={canStats ? counts?.pending ?? 0 : "—"}
          active={status === "pending"}
          accent="var(--c-fbbf24)"
          onClick={() => {
            setStatus("pending");
            setPage(0);
          }}
        />
        <SummaryCard
          label="Frozen"
          value={canStats ? counts?.frozen ?? 0 : "—"}
          active={status === "frozen"}
          accent="var(--c-38bdf8)"
          onClick={() => {
            setStatus("frozen");
            setPage(0);
          }}
        />
        <SummaryCard
          label="Inactive"
          value={canStats ? counts?.inactive ?? 0 : "—"}
          active={status === "inactive"}
          accent="var(--c-94a3b8)"
          onClick={() => {
            setStatus("inactive");
            setPage(0);
          }}
        />
      </div>

      {/* Toolbar Search & Filters */}
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          gap: 12,
          flexWrap: "wrap",
        }}
      >
        <div style={{ display: "flex", gap: 10, alignItems: "center", flexWrap: "wrap" }}>
          {/* Search Box */}
          <div style={{ position: "relative", width: 320, maxWidth: "100%" }}>
            <input
              className="input"
              placeholder="Search member name, phone, or ID..."
              value={search}
              onChange={(e) => {
                setSearch(e.target.value);
                setPage(0);
              }}
              style={{ paddingLeft: 34, background: "var(--c-141417)", borderColor: "var(--c-27272e)", fontSize: 13 }}
              autoComplete="off"
            />
            <div
              style={{
                position: "absolute",
                left: 10,
                top: "50%",
                transform: "translateY(-50%)",
                color: "var(--c-94a3b8)",
                pointerEvents: "none",
                display: "grid",
                placeItems: "center",
              }}
            >
              <SearchIcon />
            </div>
          </div>

          {/* One Filters button for plans, add-ons, trainers and statuses together. */}
          <button
            type="button"
            className="button ghost"
            onClick={() => setShowFilters(true)}
            style={{
              display: "flex",
              alignItems: "center",
              gap: 7,
              fontSize: 12,
              padding: "7px 12px",
              borderColor: filterCount(filter) > 0 ? "rgba(var(--rgb-silver), 0.45)" : undefined,
            }}
          >
            <FilterIcon />
            Filters
            {filterCount(filter) > 0 && (
              <span
                style={{
                  minWidth: 18,
                  height: 18,
                  borderRadius: 9,
                  background: "var(--c-e2e8f0)",
                  color: "var(--c-09090b)",
                  fontSize: 11,
                  fontWeight: 700,
                  display: "inline-grid",
                  placeItems: "center",
                  padding: "0 5px",
                }}
              >
                {filterCount(filter)}
              </span>
            )}
          </button>

          <button
            type="button"
            className="button ghost"
            onClick={() =>
              window.dispatchEvent(new CustomEvent("app:navigate", { detail: { route: "groups" } }))
            }
            title="Groups registered on a group plan"
            style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, padding: "7px 12px" }}
          >
            Groups
          </button>

          {terminalActive && (
            <button
              className="button ghost"
              onClick={() =>
                window.dispatchEvent(
                  new CustomEvent("app:navigate", { detail: { route: "device_reconcile" } })
                )
              }
              title="Check every member's door record against the app: missing people, names, expiry dates and biometrics"
              style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, padding: "7px 12px" }}
            >
              Terminal audit
            </button>
          )}

          {/* Reload Status Engine */}
          <button
            className="button ghost"
            title="Update Status Engine"
            disabled={reloading}
            onClick={handleReloadStatusEngine}
            style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, padding: "7px 12px" }}
          >
            <ReloadIcon />
            {reloading ? "Updating..." : "Update"}
          </button>
        </div>

        <span style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>
          Showing {items.length}{canStats && <> of {filteredTotal}</>} member(s)
        </span>
      </div>

      {filterCount(filter) > 0 && (
        <ActiveFilterChips
          filter={filter}
          labels={filterLabels}
          onChange={(f) => {
            setFilter(f);
            setPage(0);
          }}
        />
      )}

      {showFilters && (
        <MemberFilterModal
          initial={filter}
          services={services}
          baseParams={{ search: search.trim() || undefined, status_filter: status === "all" ? undefined : status }}
          onClose={() => setShowFilters(false)}
          onApply={(f, labels) => {
            setFilter(f);
            setFilterLabels(labels);
            setPage(0);
            setShowFilters(false);
          }}
        />
      )}

      {/* Members Table */}
      <div style={{ overflowX: "auto", width: "100%", borderRadius: 8, border: "1px solid var(--c-27272e)" }}>
        <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left" }}>
          <thead>
            <tr
              style={{
                background: "var(--c-1c1c22)",
                borderBottom: "1px solid var(--c-2e2e38)",
                color: "var(--c-e2e8f0)",
                fontSize: 12,
                textTransform: "uppercase",
                letterSpacing: "0.05em",
              }}
            >
              <Th sortable onClick={() => handleSort("id")} active={sortBy === "id"} dir={sortOrder} style={{ width: "6%", minWidth: 55, padding: "12px 14px" }}>
                ID
              </Th>
              <Th sortable onClick={() => handleSort("name")} active={sortBy === "name"} dir={sortOrder} style={{ width: "22%", minWidth: 160, padding: "12px 14px" }}>
                Member Name
              </Th>
              <Th style={{ width: "16%", minWidth: 130, padding: "12px 14px" }}>Phone Number</Th>
              <Th sortable onClick={() => handleSort("start_date")} active={sortBy === "start_date"} dir={sortOrder} style={{ width: "14%", minWidth: 120, padding: "12px 14px" }}>
                Start Date
              </Th>
              <Th style={{ width: addonsEnabled ? "14%" : "22%", minWidth: 130, padding: "12px 14px" }}>Membership</Th>
              {addonsEnabled && <Th style={{ width: "14%", minWidth: 140, padding: "12px 14px" }}>Add-ons</Th>}
              <Th style={{ width: "9%", minWidth: 80, padding: "12px 14px" }}>Status</Th>
              <Th sortable onClick={() => handleSort("due")} active={sortBy === "due"} dir={sortOrder} style={{ width: "7%", minWidth: 70, padding: "12px 14px" }}>
                Due / Left
              </Th>
              <Th style={{ width: "4%", minWidth: 50, textAlign: "right", padding: "12px 14px" }}>Actions</Th>
            </tr>
          </thead>
          <tbody>
            {loading ? (
              <tr>
                <td colSpan={addonsEnabled ? 9 : 8} style={{ padding: "36px 16px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13, background: "var(--c-141417)" }}>
                  Loading member records...
                </td>
              </tr>
            ) : items.length === 0 ? (
              <tr>
                <td colSpan={addonsEnabled ? 9 : 8} style={{ padding: "36px 16px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13, background: "var(--c-141417)" }}>
                  No members found matching active filters.
                </td>
              </tr>
            ) : (
              items.map((m) => {
                const statusColor =
                  m.status === "active"
                    ? "var(--c-4ade80)"
                    : m.status === "pending"
                    ? "var(--c-fbbf24)"
                    : m.status === "frozen"
                    ? "var(--c-38bdf8)"
                    : "var(--c-f87171)";

                // Row tints per status, defined per theme in theme.css.
                const statusKey =
                  m.status === "active" || m.status === "pending" || m.status === "frozen" ? m.status : "inactive";
                const rowBackground = `var(--status-${statusKey}-bg)`;
                const rowBorder = `1px solid var(--status-${statusKey}-border)`;

                return (
                  <tr
                    key={m.id}
                    onClick={(e) => {
                      const target = e.target as HTMLElement;
                      if (
                        target.closest("button[data-row-action]") ||
                        target.closest("[data-member-menu]")
                      ) {
                        return;
                      }
                      if (!canDetail) return;
                      window.dispatchEvent(
                        new CustomEvent("app:navigate", {
                          detail: { route: "member_detail", id: m.id },
                        })
                      );
                    }}
                    style={{
                      background: rowBackground,
                      borderBottom: rowBorder,
                      cursor: "pointer",
                      transition: "all 100ms ease",
                    }}
                  >
                      <td style={{ padding: "12px 14px" }}>
                        <span style={{ fontFamily: "monospace", fontSize: 12, fontWeight: 600, color: "var(--c-cbd5e1)" }}>
                          #{m.id}
                        </span>
                      </td>
                      <td style={{ padding: "12px 14px" }}>
                        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                          <span style={{ fontWeight: 600, color: "var(--c-ffffff)", fontSize: 13.5 }}>
                            {m.full_name}
                          </span>
                          <BiometricIcons {...biometricsOf(m)} />
                          {groupOf.has(m.id) && (
                            <span
                              title={`In the group '${groupOf.get(m.id)!.group_name}'`}
                              style={{
                                fontSize: 11,
                                fontWeight: 600,
                                padding: "1px 7px",
                                borderRadius: 999,
                                color: "var(--c-a78bfa)",
                                border: "1px solid color-mix(in srgb, var(--c-a78bfa) 30%, transparent)",
                                background: "color-mix(in srgb, var(--c-a78bfa) 10%, transparent)",
                                whiteSpace: "nowrap",
                                maxWidth: 140,
                                overflow: "hidden",
                                textOverflow: "ellipsis",
                              }}
                            >
                              {groupOf.get(m.id)!.group_name}
                            </span>
                          )}
                          {missingFromDevice(m) && (
                            <span
                              title="Not on the door terminal. See Terminal audit in the toolbar."
                              style={{
                                display: "inline-flex",
                                alignItems: "center",
                                color: "var(--c-f87171)",
                              }}
                            >
                              <NotOnDeviceIcon />
                            </span>
                          )}
                        </div>
                      </td>
                      <td style={{ padding: "12px 14px", color: "var(--c-cbd5e1)", fontSize: 13, fontFamily: "monospace" }}>
                        {m.phone_number}
                      </td>
                      <td style={{ padding: "12px 14px", color: "var(--c-94a3b8)", fontSize: 13 }}>
                        {formatDate(m.subscription_start_date, calendar)}
                      </td>
                      <td style={{ padding: "12px 14px", color: "var(--c-ffffff)", fontSize: 13 }}>
                        {m.service_name ?? "—"}
                      </td>
                      {addonsEnabled && (
                        <td style={{ padding: "10px 14px" }}>
                          <AddonBadges list={addonsByMember.get(m.id) ?? []} calendar={calendar} />
                        </td>
                      )}
                      <td style={{ padding: "12px 14px" }}>
                        <span
                          style={{
                            fontSize: 12,
                            fontWeight: 600,
                            color: statusColor,
                            textTransform: "capitalize",
                          }}
                        >
                          {m.status}
                        </span>
                      </td>
                      <td style={{ padding: "12px 14px", fontSize: 13 }}>
                        {m.status === "active" || m.status === "inactive" ? (
                          <span style={{ fontWeight: 600, color: "var(--c-ffffff)" }}>{m.due}</span>
                        ) : (
                          <span style={{ color: "var(--c-64748b)" }}>—</span>
                        )}
                      </td>
                      <td style={{ padding: "12px 14px", textAlign: "right" }}>
                        {rowHasActions(m.status) && (
                        <div style={{ position: "relative", display: "inline-block" }}>
                          <button
                            data-row-action
                            title="Actions"
                            className="button ghost"
                            style={{
                              width: 32,
                              height: 32,
                              padding: 0,
                              display: "grid",
                              placeItems: "center",
                            }}
                            onClick={() => setMenuFor(menuFor === m.id ? null : m.id)}
                          >
                            <KebabIcon />
                          </button>
                          {menuFor === m.id && (
                            <div
                              data-member-menu
                              onClick={(e) => e.stopPropagation()}
                              style={{
                                position: "absolute",
                                top: 36,
                                right: 0,
                                background: "var(--c-141417)",
                                border: "1px solid var(--c-27272e)",
                                borderRadius: 8,
                                minWidth: 150,
                                boxShadow: "0 8px 24px rgba(var(--rgb-shade), calc(0.5 * var(--shade-k)))",
                                zIndex: 30,
                                display: "flex",
                                flexDirection: "column",
                                overflow: "hidden",
                              }}
                            >
                              {canDetail && (
                                <MenuBtn
                                  onClick={() => {
                                    setMenuFor(null);
                                    window.dispatchEvent(
                                      new CustomEvent("app:navigate", {
                                        detail: { route: "member_detail", id: m.id },
                                      })
                                    );
                                  }}
                                >
                                  View Details
                                </MenuBtn>
                              )}

                              {m.status === "pending" && (
                                <>
                                  {/* Someone in a group starts through the group, which
                                      takes its price once; they can still start on their own day. */}
                                  {groupOf.has(m.id) && can("groups.activate") && (
                                    <MenuBtn
                                      onClick={() => {
                                        window.dispatchEvent(
                                          new CustomEvent("app:navigate", {
                                            detail: {
                                              route: "groups",
                                              params: { groupId: groupOf.get(m.id)!.group_id, startMemberId: m.id },
                                            },
                                          })
                                        );
                                      }}
                                    >
                                      Start in group
                                    </MenuBtn>
                                  )}
                                  {can("members.status") && !groupOf.has(m.id) && (
                                    <MenuBtn
                                      onClick={async () => {
                                        let trainerAddOnAmount = "0";
                                        try {
                                          const s = await settingsGet();
                                          trainerAddOnAmount = String(s.trainer_add_on_default_amount ?? 0);
                                        } catch {
                                          trainerAddOnAmount = "0";
                                        }
                                        // Charge once: if registration already booked it,
                                        // this activation must not book it again.
                                        let alreadyPaid: MemberSubscriptionPayment | null = null;
                                        try {
                                          alreadyPaid = await memberSubscriptionPayment(m.id);
                                        } catch {
                                          alreadyPaid = null;
                                        }
                                        setFieldsConfig(getMemberFieldsConfig());
                                        const full = await memberGetById(m.id).catch(() => null);
                                        setChargeDiscount(null);
                                        setShowActivate({
                                          serviceId: full?.service_id ?? null,
                                          memberId: m.id,
                                          date: mode === "gc" ? new Date().toISOString().slice(0, 10) : formatDateForInput(new Date(), calendar),
                                          paymentMethodId: "",
                                          includesTrainer: false,
                                          trainerAddOnAmount,
                                          // Default follows the books, not a guess.
                                          recordPayment: !alreadyPaid?.recorded,
                                          alreadyPaid,
                                        });
                                      }}
                                    >
                                      Activate Member
                                    </MenuBtn>
                                  )}
                                  {can("members.status") && (
                                    <MenuBtn                                      onClick={() => requestDeactivate(m)}                                    >
                                      Deactivate
                                    </MenuBtn>
                                  )}
                                </>
                              )}

                              {(m.status === "active" || m.status === "frozen") && can("members.renew") && (
                                <MenuBtn
                                  onClick={() => {
                                    setRenewAheadFor(m.id);
                                    setMenuFor(null);
                                  }}
                                >
                                  Renew Early
                                </MenuBtn>
                              )}

                              {m.status === "active" && (
                                <>
                                  {can("members.override") && (
                                    <MenuBtn
                                      onClick={() => {
                                        setChangePlanFor(m.id);
                                        setMenuFor(null);
                                      }}
                                    >
                                      Change Plan
                                    </MenuBtn>
                                  )}
                                  {can("members.freeze") && (
                                    <MenuBtn
                                      onClick={() => {
                                        setShowFreeze({
                                          id: m.id,
                                          full_name: m.full_name,
                                        });
                                        setMenuFor(null);
                                      }}
                                    >
                                      Freeze Membership
                                    </MenuBtn>
                                  )}
                                  {can("members.status") && (
                                    <MenuBtn                                      onClick={() => requestDeactivate(m)}                                    >
                                      Deactivate
                                    </MenuBtn>
                                  )}
                                </>
                              )}

                              {m.status === "frozen" && (
                                <>
                                  {can("members.freeze") && (
                                    <MenuBtn
                                      onClick={() =>
                                        setShowUnfreeze({
                                          memberId: m.id,
                                          fullName: m.full_name,
                                        })
                                      }
                                    >
                                      Unfreeze Member
                                    </MenuBtn>
                                  )}
                                  {can("members.status") && (
                                    <MenuBtn                                      onClick={() => requestDeactivate(m)}                                    >
                                      Deactivate
                                    </MenuBtn>
                                  )}
                                </>
                              )}

                              {m.status === "inactive" && can("members.status") && (
                                <MenuBtn
                                  onClick={async () => {
                                    const [svcs, full, settings] = await Promise.all([
                                      serviceList(),
                                      memberGetById(m.id),
                                      settingsGet().catch(() => null),
                                    ]);
                                    const trainerAddOnAmount = settings ? String(settings.trainer_add_on_default_amount ?? 0) : "0";
                                    setFieldsConfig(getMemberFieldsConfig());
                                    setChargeDiscount(null);
                                    // Group plans renew from the Groups page, together.
                                    const solo = svcs.filter((s) => s.status === "active" && !isGroupPlan(s));
                                    const keep = solo.find((s) => s.id === full.service_id);
                                    setShowReactivate({
                                      memberId: m.id,
                                      serviceId: keep?.id ?? solo[0]?.id ?? null,
                                      date: mode === "gc" ? new Date().toISOString().slice(0, 10) : formatDateForInput(new Date(), calendar),
                                      services: solo,
                                      paymentMethodId: "",
                                      sendThankYouSms: smsOptions.thankYou,
                                      includesTrainer: false,
                                      trainerAddOnAmount,
                                    });
                                  }}
                                >
                                  Reactivate Member
                                </MenuBtn>
                              )}
                            </div>
                          )}
                        </div>
                        )}
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>

        {/* Pagination */}
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            marginTop: 14,
            gap: 8,
            flexWrap: "wrap",
          }}
        >
          <div style={{ fontSize: 13, color: "var(--c-94a3b8)" }}>
            Showing {items.length === 0 ? 0 : page * limit + 1}–{page * limit + items.length}{canStats && <> of {filteredTotal}</>}
          </div>
          <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
            <button
              className="button ghost"
              onClick={() => setPage(Math.max(0, page - 1))}
              disabled={page === 0}
              style={{ fontSize: 12, padding: "6px 14px" }}
            >
              Previous
            </button>
            <button
              className="button ghost"
              onClick={() => setPage(page + 1)}
              disabled={!loading && (items.length < limit || items.length === 0)}
              style={{ fontSize: 12, padding: "6px 14px" }}
            >
              Next
            </button>
            <select
              className="select"
              style={{ width: 80, fontSize: 12, background: "var(--c-141417)", borderColor: "var(--c-27272e)" }}
              value={limit}
              onChange={(e) => {
                setLimit(Number(e.target.value));
                setPage(0);
              }}
            >
              <option value={10}>10</option>
              <option value={20}>20</option>
              <option value={50}>50</option>
              <option value={100}>100</option>
            </select>
          </div>
        </div>

      {/* Modals */}
      {showActivate && (
        <ActionModal
          title="Activate Member"
          onClose={() => {
            setActivateError(null);
            setShowActivate(null);
          }}
          onConfirm={async () => {
            setActivateError(null);
            try {
              if (!showActivate.date) {
                setActivateError("Start date is required");
                return;
              }
              const iso = parseInputToISO(showActivate.date, calendar);
              if (!iso) {
                setActivateError(
                  mode === "gc" ? "Invalid date. Use yyyy-MM-dd." : "Invalid EC date. Use yyyy-MM-dd in Ethiopian calendar."
                );
                return;
              }
              // A hidden control must not bill anyone: with trainer add-ons switched
              // off the checkbox is not rendered, so whatever is left in state is stale.
              const wantsTrainer = fieldsConfig.trainer && showActivate.includesTrainer;
              const trainerParsed = parseFloat(showActivate.trainerAddOnAmount);
              const trainerAmt =
                wantsTrainer && Number.isFinite(trainerParsed) && trainerParsed >= 0
                  ? trainerParsed
                  : 0;
              await activatePendingMember(showActivate.memberId, {
                subscription_start_date: `${iso}T00:00:00Z`,
                payment_method_id: typeof showActivate.paymentMethodId === "number" ? showActivate.paymentMethodId : null,
                includes_trainer: wantsTrainer,
                trainer_add_on_amount: trainerAmt,
                record_payment: showActivate.recordPayment,
                discount_code: showActivate.recordPayment ? chargeDiscount?.discount_code ?? null : null,
                discount_amount: showActivate.recordPayment ? chargeDiscount?.discount_amount ?? null : null,
              });
              setShowActivate(null);
              setMenuFor(null);
              fetchCounts();
              fetchList();
            } catch (e: any) {
              setActivateError(e?.message || "Activation failed");
            }
          }}
        >
          <label className="label">Subscription Start Date</label>
          <input
            type={mode === "gc" ? "date" : "text"}
            className="input"
            value={showActivate.date}
            onChange={(e) => setShowActivate({ ...showActivate, date: e.target.value })}
            placeholder={mode === "gc" ? "yyyy-MM-dd" : "2017-05-15 (Ethiopian)"}
            style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
          />

          <label className="label" style={{ marginTop: 8 }}>
            Payment Method (optional)
          </label>
          <select
            className="select"
            value={showActivate.paymentMethodId}
            onChange={(e) =>
              setShowActivate({
                ...showActivate,
                paymentMethodId: e.target.value === "" ? "" : Number(e.target.value),
              })
            }
            style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
          >
            <option value="">Select payment method</option>
            {paymentMethods.map((pm) => (
              <option key={pm.id} value={pm.id}>
                {pm.name}
              </option>
            ))}
          </select>

          <div style={{ marginTop: 12, display: "flex", alignItems: "center", gap: 8 }}>
            <input
              id="activate-record-payment"
              type="checkbox"
              checked={showActivate.recordPayment}
              // Not optional when nothing has been booked yet: this is the last of the
              // two moments the subscription can be charged.
              disabled={!showActivate.alreadyPaid?.recorded}
              onChange={(e) => setShowActivate({ ...showActivate, recordPayment: e.target.checked })}
              style={{ cursor: showActivate.alreadyPaid?.recorded ? "pointer" : "not-allowed" }}
            />
            <label
              htmlFor="activate-record-payment"
              className="label"
              style={{
                margin: 0,
                cursor: showActivate.alreadyPaid?.recorded ? "pointer" : "default",
                color: showActivate.alreadyPaid?.recorded ? undefined : "var(--c-94a3b8)",
              }}
            >
              {showActivate.alreadyPaid?.recorded
                ? "Take a further payment now"
                : "Record the subscription payment now"}
            </label>
          </div>
          {showActivate.alreadyPaid?.recorded && (
            <div style={{ fontSize: 11.5, color: "var(--c-fbbf24)", marginTop: 4, lineHeight: 1.6 }}>
              Already paid
              {showActivate.alreadyPaid.paid_at
                ? ` on ${formatDate(showActivate.alreadyPaid.paid_at, calendar)}`
                : ""}
              {typeof showActivate.alreadyPaid.amount === "number"
                ? ` (${showActivate.alreadyPaid.amount.toLocaleString()} ETB)`
                : ""}
              . Leave this unticked unless you are taking a further payment.
            </div>
          )}
          {!showActivate.alreadyPaid?.recorded && (
            <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 4, lineHeight: 1.6 }}>
              Nothing was recorded when this member registered, so the subscription is
              booked here.
            </div>
          )}

          {showActivate.recordPayment &&
            showActivate.serviceId != null &&
            (() => {
              const svc = services.find((s) => s.id === showActivate.serviceId);
              if (!svc || Number(svc.price) <= 0) return null;
              return (
                <div style={{ marginTop: 12 }}>
                  <DiscountSelector
                    targetType="membership"
                    targetId={svc.id}
                    originalAmount={Number(svc.price)}
                    appliedDiscount={chargeDiscount}
                    onApplyDiscount={setChargeDiscount}
                  />
                </div>
              );
            })()}

          {fieldsConfig.trainer && (
          <div style={{ marginTop: 12, display: "flex", alignItems: "center", gap: 8 }}>
            <input
              id="activate-list-includes-trainer"
              type="checkbox"
              checked={showActivate.includesTrainer}
              onChange={(e) => setShowActivate({ ...showActivate, includesTrainer: e.target.checked })}
              style={{ cursor: "pointer" }}
            />
            <label htmlFor="activate-list-includes-trainer" className="label" style={{ margin: 0, cursor: "pointer" }}>
              Includes personal trainer for this subscription
            </label>
          </div>
          )}

          {fieldsConfig.trainer && showActivate.includesTrainer && (
          <div style={{ marginTop: 8 }}>
            <label className="label">Trainer Add-on (ETB)</label>
            <input
              className="input"
              type="number"
              min={0}
              step={0.01}
              value={showActivate.trainerAddOnAmount}
              onChange={(e) => setShowActivate({ ...showActivate, trainerAddOnAmount: e.target.value })}
              placeholder="0"
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
            />
          </div>
          )}

          {activateError && <div style={{ color: "var(--c-f87171)", fontSize: 13, marginTop: 6 }}>{activateError}</div>}
        </ActionModal>
      )}

      {showReactivate && (
        <ActionModal
          title="Reactivate Member"
          onClose={() => {
            setReactivateError(null);
            setShowReactivate(null);
          }}
          onConfirm={async () => {
            setReactivateError(null);
            try {
              const sid = showReactivate.serviceId ?? undefined;
              if (!sid) {
                setReactivateError("Service package is required");
                return;
              }
              const iso = parseInputToISO(showReactivate.date, calendar);
              if (!iso) {
                setReactivateError(
                  mode === "gc" ? "Invalid date. Use yyyy-MM-dd." : "Invalid EC date. Use yyyy-MM-dd in Ethiopian calendar."
                );
                return;
              }
              const wantsTrainerRe = fieldsConfig.trainer && showReactivate.includesTrainer;
              const trainerParsedRe = parseFloat(showReactivate.trainerAddOnAmount);
              const trainerAmtRe =
                wantsTrainerRe && Number.isFinite(trainerParsedRe) && trainerParsedRe >= 0
                  ? trainerParsedRe
                  : 0;
              await reactivateMember(showReactivate.memberId, {
                new_service_id: sid,
                subscription_start_date: `${iso}T00:00:00Z`,
                payment_method_id: typeof showReactivate.paymentMethodId === "number" ? showReactivate.paymentMethodId : null,
                includes_trainer: wantsTrainerRe,
                trainer_add_on_amount: trainerAmtRe,
                discount_code: chargeDiscount?.discount_code ?? null,
                discount_amount: chargeDiscount?.discount_amount ?? null,
              });
              if (smsOptions.thankYou && showReactivate.sendThankYouSms) {
                try {
                  await smsSendRenewalThankYou(showReactivate.memberId);
                } catch {}
              }
              setShowReactivate(null);
              setMenuFor(null);
              fetchCounts();
              fetchList();
            } catch (e: any) {
              setReactivateError(e?.message || "Reactivation failed");
            }
          }}
        >
          {groupOf.has(showReactivate.memberId) && (
            <div
              style={{
                fontSize: 12,
                color: "var(--c-fbbf24)",
                marginBottom: 10,
                padding: "8px 10px",
                border: "1px solid color-mix(in srgb, var(--c-fbbf24) 30%, transparent)",
                borderRadius: 6,
              }}
            >
              This member is in the group '{groupOf.get(showReactivate.memberId)!.group_name}'. Renewing here
              continues them on their own and takes them out of the group. To renew together, use Groups.
            </div>
          )}
          <label className="label">Select Service Package</label>
          <select
            className="select"
            value={showReactivate.serviceId ?? ""}
            onChange={(e) => {
              setChargeDiscount(null);
              setShowReactivate({ ...showReactivate, serviceId: Number(e.target.value) });
            }}
            style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
          >
            {showReactivate.services.map((s) => (
              <option key={s.id} value={s.id} disabled={sponsoredBlocked("service", s.id)}>
                {s.name}{isSponsored("service", s.id) ? " · ★ Sponsored" : ""}
              </option>
            ))}
          </select>

          {(() => {
            const svc = showReactivate.services.find((s) => s.id === showReactivate.serviceId);
            if (!svc || Number(svc.price) <= 0) return null;
            return (
              <div style={{ marginTop: 10 }}>
                <DiscountSelector
                  key={svc.id}
                  targetType="membership"
                  targetId={svc.id}
                  originalAmount={Number(svc.price)}
                  appliedDiscount={chargeDiscount}
                  onApplyDiscount={setChargeDiscount}
                />
              </div>
            );
          })()}

          <label className="label" style={{ marginTop: 8 }}>
            Subscription Start Date
          </label>
          <input
            type={mode === "gc" ? "date" : "text"}
            className="input"
            value={showReactivate.date}
            onChange={(e) => setShowReactivate({ ...showReactivate, date: e.target.value })}
            placeholder={mode === "gc" ? "yyyy-MM-dd" : "2017-05-15 (Ethiopian)"}
            style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
          />

          <label className="label" style={{ marginTop: 8 }}>
            Payment Method (optional)
          </label>
          <select
            className="select"
            value={showReactivate.paymentMethodId}
            onChange={(e) =>
              setShowReactivate({
                ...showReactivate,
                paymentMethodId: e.target.value === "" ? "" : Number(e.target.value),
              })
            }
            style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
          >
            <option value="">Select payment method</option>
            {paymentMethods.map((pm) => (
              <option key={pm.id} value={pm.id}>
                {pm.name}
              </option>
            ))}
          </select>

          {fieldsConfig.trainer && (
          <div style={{ marginTop: 12, display: "flex", alignItems: "center", gap: 8 }}>
            <input
              id="reactivate-includes-trainer"
              type="checkbox"
              checked={showReactivate.includesTrainer}
              onChange={(e) => setShowReactivate({ ...showReactivate, includesTrainer: e.target.checked })}
              style={{ cursor: "pointer" }}
            />
            <label htmlFor="reactivate-includes-trainer" className="label" style={{ margin: 0, cursor: "pointer" }}>
              Includes personal trainer for this subscription
            </label>
          </div>
          )}

          {fieldsConfig.trainer && showReactivate.includesTrainer && (
          <div style={{ marginTop: 8 }}>
            <label className="label">Trainer Add-on (ETB)</label>
            <input
              className="input"
              type="number"
              min={0}
              step={0.01}
              value={showReactivate.trainerAddOnAmount}
              onChange={(e) => setShowReactivate({ ...showReactivate, trainerAddOnAmount: e.target.value })}
              placeholder="0"
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
            />
          </div>
          )}

          {smsOptions.thankYou && (
          <div style={{ marginTop: 12, display: "flex", alignItems: "center", gap: 8 }}>
            <input
              id="send-thank-you-sms-reactivate"
              type="checkbox"
              checked={showReactivate.sendThankYouSms ?? false}
              onChange={(e) => setShowReactivate({ ...showReactivate, sendThankYouSms: e.target.checked })}
              style={{ cursor: "pointer" }}
            />
            <label htmlFor="send-thank-you-sms-reactivate" className="label" style={{ margin: 0, cursor: "pointer" }}>
              Send thank-you SMS confirmation
            </label>
          </div>
          )}

          {reactivateError && <div style={{ color: "var(--c-f87171)", fontSize: 13, marginTop: 6 }}>{reactivateError}</div>}
        </ActionModal>
      )}

      <ConfirmModal
        open={confirmDeactivate !== null}
        title="Deactivate this member?"
        message={
          confirmDeactivate
            ? `${confirmDeactivate.name} still has ${confirmDeactivate.days} days left on their membership. ` +
              "Deactivating cancels the membership now; reactivating later starts a new plan, so these days are lost. Deactivate anyway?"
            : ""
        }
        confirmLabel="Deactivate anyway"
        cancelLabel="Keep active"
        danger
        onConfirm={() => {
          const target = confirmDeactivate;
          setConfirmDeactivate(null);
          if (target) void deactivateNow(target.id);
        }}
        onClose={() => setConfirmDeactivate(null)}
      />

      {showFreeze && (
        <MemberFreezeModal
          open={Boolean(showFreeze)}
          member={showFreeze}
          onClose={() => setShowFreeze(null)}
          onFrozen={() => {
            setShowFreeze(null);
            setMenuFor(null);
            fetchCounts();
            fetchList();
          }}
        />
      )}

      {changePlanFor != null && (
        <ChangePlanModal
          memberId={changePlanFor}
          onClose={() => setChangePlanFor(null)}
          onDone={() => {
            fetchCounts();
            fetchList();
          }}
        />
      )}

      {renewAheadFor != null && (
        <RenewAheadModal
          memberId={renewAheadFor}
          groupName={groupOf.get(renewAheadFor)?.group_name ?? null}
          onClose={() => setRenewAheadFor(null)}
          onDone={() => {
            fetchCounts();
            fetchList();
          }}
        />
      )}

      <MemberUnfreezeModal
        open={Boolean(showUnfreeze)}
        member={showUnfreeze ? { id: showUnfreeze.memberId, full_name: showUnfreeze.fullName } : null}
        onClose={() => setShowUnfreeze(null)}
        onUnfrozen={() => {
          setMenuFor(null);
          fetchCounts();
          fetchList();
        }}
      />
    </div>
  );
}

function SummaryCard({
  label,
  value,
  active,
  accent,
  onClick,
}: {
  label: string;
  value: number | string;
  active?: boolean;
  accent?: string;
  onClick?: () => void;
}) {
  return (
    <div
      onClick={onClick}
      style={{
        cursor: "pointer",
        background: active ? "rgba(var(--rgb-ov), 0.08)" : "var(--c-141417)",
        borderRadius: 10,
        padding: "14px 18px",
        minHeight: 72,
        border: active ? "1px solid var(--c-ffffff)" : "1px solid var(--c-27272e)",
        boxShadow: active ? "0 2px 12px rgba(var(--rgb-ov), 0.08)" : "none",
        transition: "all 140ms ease",
        boxSizing: "border-box",
      }}
    >
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
        }}
      >
        <span style={{ fontSize: 13, fontWeight: 500, color: active ? "var(--c-ffffff)" : "var(--c-94a3b8)" }}>{label}</span>
        <div style={{ fontSize: 20, fontWeight: 700, color: accent || "var(--c-ffffff)", fontFamily: "monospace" }}>
          {value}
        </div>
      </div>
    </div>
  );
}

function Th({
  children,
  sortable,
  onClick,
  active,
  dir,
  style: customStyle,
}: {
  children: any;
  sortable?: boolean;
  onClick?: () => void;
  active?: boolean;
  dir?: "asc" | "desc";
  style?: React.CSSProperties;
}) {
  return (
    <th
      onClick={sortable ? onClick : undefined}
      style={{
        padding: "12px 14px",
        userSelect: "none",
        cursor: sortable ? "pointer" : "default",
        color: active ? "var(--c-ffffff)" : "var(--c-94a3b8)",
        ...customStyle,
      }}
    >
      <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
        {children}
        {sortable && (
          <span style={{ color: active ? "var(--c-ffffff)" : "var(--c-64748b)", fontSize: 11 }}>
            {active ? (dir === "asc" ? "▲" : "▼") : "↕"}
          </span>
        )}
      </span>
    </th>
  );
}

function ActionModal({
  title,
  children,
  onClose,
  onConfirm,
}: {
  title: string;
  children: any;
  onClose: () => void;
  onConfirm: () => void | Promise<void>;
}) {
  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal"
        onClick={(e) => e.stopPropagation()}
        style={{
          background: "var(--c-141417)",
          border: "1px solid var(--c-27272e)",
          borderRadius: 12,
          padding: 24,
          maxWidth: 480,
          boxShadow: "0 16px 40px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
        }}
      >
        <h3 style={{ margin: "0 0 16px", fontSize: 17, fontWeight: 700, color: "var(--c-ffffff)" }}>
          {title}
        </h3>
        <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
          {children}
        </div>
        <div
          style={{
            display: "flex",
            justifyContent: "flex-end",
            gap: 10,
            marginTop: 20,
          }}
        >
          <button className="button ghost" onClick={onClose} style={{ fontSize: 13, padding: "8px 16px" }}>
            Cancel
          </button>
          <button className="button" onClick={() => onConfirm()} style={{ fontSize: 13, padding: "8px 16px" }}>
            Confirm
          </button>
        </div>
      </div>
    </div>
  );
}

function MenuBtn({
  onClick,
  children,
}: {
  onClick: () => void | Promise<void>;
  children: any;
}) {
  return (
    <button
      className="button ghost"
      style={{
        justifyContent: "flex-start",
        borderRadius: 0,
        padding: "9px 14px",
        border: "none",
        fontSize: 13,
        width: "100%",
        textAlign: "left",
      }}
      onClick={onClick}
    >
      {children}
    </button>
  );
}

function KebabIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor">
      <circle cx="12" cy="5" r="2" />
      <circle cx="12" cy="12" r="2" />
      <circle cx="12" cy="19" r="2" />
    </svg>
  );
}

function SearchIcon() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="11" cy="11" r="8" />
      <line x1="21" y1="21" x2="16.65" y2="16.65" />
    </svg>
  );
}

function ReloadIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8" />
      <path d="M21 3v5h-5" />
      <path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16" />
      <path d="M3 21v-5h5" />
    </svg>
  );
}

/** Absent from the terminal: a door with a slash, not another warning triangle. */
function NotOnDeviceIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <path d="M3 21h18" />
      <path d="M6 21V5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v16" />
      <line x1="4" y1="3" x2="20" y2="21" />
    </svg>
  );
}

function FilterIcon() {
  return (
    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
      <path d="M3 5h18" />
      <path d="M6 12h12" />
      <path d="M10 19h4" />
    </svg>
  );
}

/** The applied filter as removable chips, so it is always visible what is narrowing the list. */
function ActiveFilterChips({
  filter,
  labels,
  onChange,
}: {
  filter: MemberFilter;
  labels: FilterLabels;
  onChange: (f: MemberFilter) => void;
}) {
  const chips: Array<{ key: string; label: string; remove: () => MemberFilter }> = [];
  const drop = <K extends keyof MemberFilter>(k: K, v: unknown) => () => ({
    ...filter,
    [k]: ((filter[k] as unknown[] | undefined) ?? []).filter((x) => x !== v),
  });
  for (const id of filter.service_ids ?? []) chips.push({ key: `s${id}`, label: labels[`service:${id}`] ?? `Plan #${id}`, remove: drop("service_ids", id) });
  for (const st of filter.member_statuses ?? []) chips.push({ key: `ms${st}`, label: `Membership: ${st}`, remove: drop("member_statuses", st) });
  for (const id of filter.addon_ids ?? []) chips.push({ key: `a${id}`, label: labels[`addon:${id}`] ?? `Add-on #${id}`, remove: drop("addon_ids", id) });
  for (const id of filter.variant_ids ?? []) chips.push({ key: `v${id}`, label: labels[`variant:${id}`] ?? `Option #${id}`, remove: drop("variant_ids", id) });
  for (const st of filter.addon_statuses ?? []) chips.push({ key: `as${st}`, label: `Add-on: ${st}`, remove: drop("addon_statuses", st) });
  for (const id of filter.trainer_ids ?? []) chips.push({ key: `t${id}`, label: `Trainer: ${labels[`trainer:${id}`] ?? `#${id}`}`, remove: drop("trainer_ids", id) });

  return (
    <div style={{ display: "flex", flexWrap: "wrap", gap: 6, alignItems: "center" }}>
      {chips.map((c) => (
        <span
          key={c.key}
          style={{
            display: "inline-flex",
            alignItems: "center",
            gap: 6,
            padding: "3px 4px 3px 10px",
            borderRadius: 999,
            fontSize: 12,
            fontWeight: 600,
            color: "var(--c-e2e8f0)",
            background: "rgba(var(--rgb-silver), 0.07)",
            border: "1px solid rgba(var(--rgb-silver), 0.2)",
            textTransform: "capitalize",
          }}
        >
          {c.label}
          <button
            type="button"
            onClick={() => onChange(c.remove())}
            title="Remove"
            style={{ border: "none", background: "transparent", color: "var(--c-94a3b8)", cursor: "pointer", fontSize: 14, lineHeight: 1, padding: "0 4px" }}
          >
            ×
          </button>
        </span>
      ))}
      <button
        type="button"
        onClick={() => onChange({})}
        style={{ background: "none", border: "none", color: "var(--c-94a3b8)", fontSize: 12, cursor: "pointer", textDecoration: "underline" }}
      >
        Clear filters
      </button>
    </div>
  );
}

import { useEffect, useMemo, useState } from "react";
import type {
  ServiceDto,
  AdditionalServiceDto,
  AdditionalServiceCategory,
  UsageServiceDto,
  UsageServiceCategory,
  ServiceCategoryCountDto,
  DiscountDto,
} from "../api/tauri";
import {
  serviceDelete,
  serviceList,
  serviceCategoryCounts,
  additionalServiceList,
  additionalServiceDelete,
  usageServiceList,
  usageServiceDelete,
  discountList,
  DISCOUNTS_CHANGED_EVENT,
} from "../api/tauri";
import ServiceModal from "../components/ServiceModal";
import AdditionalServiceModal from "../components/AdditionalServiceModal";
import UsageServiceModal from "../components/UsageServiceModal";
import CatalogDeleteModal from "../components/CatalogDeleteModal";
import PriceHistoryModal from "../components/PriceHistoryModal";
import { serviceUpdate, usageServiceUpdate, additionalServiceUpdate } from "../api/tauri";
import DiscountsTab from "../components/DiscountsTab";
import { Badge } from "../components/ui/PageKit";
import { useAddonSubscriptions } from "../utils/addonSubscriptionsConfig";
import { useAuth } from "../AuthContext";

const membershipCategories = [
  "body building",
  "aerobics",
  "with trainer",
  "others",
] as const;

type MembershipCategoryTab = "all" | (typeof membershipCategories)[number];

const addonCategories: { id: "all" | AdditionalServiceCategory; label: string }[] = [
  { id: "all", label: "All Add-Ons" },
  { id: "classes", label: "Classes" },
  { id: "personal_trainer", label: "Personal Trainer" },
  { id: "recovery_wellness", label: "Recovery & Wellness" },
  { id: "beauty_services", label: "Beauty Services" },
  { id: "others", label: "Others" },
];


const usageCategories: { id: "all" | UsageServiceCategory; label: string }[] = [
  { id: "all", label: "All Drop-Ins" },
  { id: "daily_pass", label: "Daily Pass" },
  { id: "spa", label: "Spa" },
  { id: "sauna_steam", label: "Sauna & Steam" },
  { id: "swimming", label: "Pool" },
  { id: "fitness", label: "Fitness" },
  { id: "recovery", label: "Recovery" },
  { id: "beauty", label: "Beauty" },
  { id: "other", label: "Other" },
];

export default function ServicesPage() {
  // Only admins (or whoever an admin granted it) change the catalogue; the backend
  // refuses the changes for anyone else too.
  const { can } = useAuth();
  const canCreate = can("services.create");
  const canEdit = can("services.edit");
  const canDelete = can("services.delete");
  const [priceHistoryFor, setPriceHistoryFor] = useState<{
    itemType: "service" | "additional_service" | "usage_service";
    itemId: number;
    name: string;
  } | null>(null);
  const addonSubscriptionsEnabled = useAddonSubscriptions();
  const [activeTab, setActiveTab] = useState<"memberships" | "addons" | "daily_passes" | "discounts">("memberships");
  const currentTab = !addonSubscriptionsEnabled && activeTab === "addons" ? "memberships" : activeTab;

  // Single-use / Day pass services state
  const [usageServices, setUsageServices] = useState<UsageServiceDto[]>([]);
  const [usageLoading, setUsageLoading] = useState(false);
  const [openUsageModal, setOpenUsageModal] = useState(false);
  const [editingUsage, setEditingUsage] = useState<UsageServiceDto | null>(null);
  const [usageCategory, setUsageCategory] = useState<"all" | UsageServiceCategory>("all");
  const [confirmDeleteUsage, setConfirmDeleteUsage] = useState<number | null>(null);

  // Membership services state
  const [items, setItems] = useState<ServiceDto[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [openModal, setOpenModal] = useState(false);
  const [editing, setEditing] = useState<ServiceDto | null>(null);
  const [search, setSearch] = useState("");
  const [activeCategory, setActiveCategory] = useState<MembershipCategoryTab>("all");
  const [categoryCounts, setCategoryCounts] = useState<ServiceCategoryCountDto[]>([]);
  const [confirmDelete, setConfirmDelete] = useState<number | null>(null);

  // Add-on services state
  const [addons, setAddons] = useState<AdditionalServiceDto[]>([]);
  const [addonsLoading, setAddonsLoading] = useState(false);
  const [openAddonModal, setOpenAddonModal] = useState(false);
  const [editingAddon, setEditingAddon] = useState<AdditionalServiceDto | null>(null);
  const [addonCategory, setAddonCategory] = useState<"all" | AdditionalServiceCategory>("all");
  const [confirmDeleteAddon, setConfirmDeleteAddon] = useState<number | null>(null);

  // Discounts state
  const [discounts, setDiscounts] = useState<DiscountDto[]>([]);

  async function loadMemberships() {
    setError(null);
    try {
      const [list, counts] = await Promise.all([
        serviceList(),
        serviceCategoryCounts(),
      ]);
      setItems(list);
      setCategoryCounts(counts);
    } catch (e: any) {
      setError(e?.message || "Failed to load services");
    }
  }

  async function loadUsageServices() {
    setUsageLoading(true);
    try {
      const list = await usageServiceList();
      setUsageServices(list);
    } catch (e: any) {
      console.error("Failed to load usage services", e);
    } finally {
      setUsageLoading(false);
    }
  }


  async function loadAddons() {
    setAddonsLoading(true);
    try {
      const list = await additionalServiceList();
      setAddons(list);
    } catch (e: any) {
      console.error("Failed to load add-on services", e);
    } finally {
      setAddonsLoading(false);
    }
  }

  async function loadDiscounts() {
    try {
      const list = await discountList();
      setDiscounts(Array.isArray(list) ? list : []);
    } catch (e: any) {
      console.error("Failed to load discounts", e);
    }
  }

  /**
   * Every discount that would be accepted at checkout for this item, largest first.
   *
   * Mirrors the backend's checks in `discount::calculate` (active, started, not
   * ended, uses left, targeted or store-wide), so a badge never promises a
   * discount the till would then refuse.
   */
  const getApplicableDiscounts = (type: "membership" | "addon" | "drop_in", id: number) => {
    const now = Date.now();
    return discounts
      .filter(
        (d) =>
          d.is_active &&
          !d.is_expired &&
          (!d.start_date || new Date(d.start_date).getTime() <= now) &&
          (d.max_uses == null || d.times_used < d.max_uses) &&
          (d.applies_to_all || d.targets?.some((t) => t.target_type === type && t.target_id === id))
      )
      .sort((a, b) => {
        // Percentages first, then the bigger discount within each kind.
        if (a.discount_type !== b.discount_type) return a.discount_type === "percentage" ? -1 : 1;
        return b.value - a.value;
      });
  };

  useEffect(() => {
    loadMemberships();
    loadAddons();
    loadUsageServices();
    loadDiscounts();
  }, []);

  // The Discounts tab edits its own copy, so without this the badges on the other
  // tabs stayed stale until the page was reopened.
  useEffect(() => {
    const onChanged = () => loadDiscounts();
    window.addEventListener(DISCOUNTS_CHANGED_EVENT, onChanged);
    return () => window.removeEventListener(DISCOUNTS_CHANGED_EVENT, onChanged);
  }, []);

  // Also re-read on every tab switch: a discount can start, end or run out of uses
  // with nobody editing it, and switching tabs is when someone looks again.
  useEffect(() => {
    loadDiscounts();
  }, [currentTab]);

  const totalServices = useMemo(
    () => categoryCounts.reduce((acc, c) => acc + c.count, 0),
    [categoryCounts]
  );

  const filteredMemberships = useMemo(() => {
    let result = items;
    if (activeCategory !== "all") {
      result = result.filter(
        (s) => s.category.toLowerCase() === activeCategory.toLowerCase()
      );
    }
    if (search.trim()) {
      const q = search.toLowerCase();
      result = result.filter((s) => s.name.toLowerCase().includes(q));
    }
    return result;
  }, [items, activeCategory, search]);


  const filteredUsageServices = useMemo(() => {
    let result = usageServices;
    if (usageCategory !== "all") {
      result = result.filter((s) => s.category === usageCategory);
    }
    if (search.trim()) {
      const q = search.toLowerCase();
      result = result.filter(
        (s) =>
          s.name.toLowerCase().includes(q) ||
          (s.description && s.description.toLowerCase().includes(q))
      );
    }
    return result;
  }, [usageServices, usageCategory, search]);

  const filteredAddons = useMemo(() => {
    let result = addons;
    if (addonCategory !== "all") {
      result = result.filter(
        (s) => s.category.toLowerCase() === addonCategory.toLowerCase()
      );
    }
    if (search.trim()) {
      const q = search.toLowerCase();
      result = result.filter(
        (s) =>
          s.name.toLowerCase().includes(q) ||
          (s.description && s.description.toLowerCase().includes(q))
      );
    }
    return result;
  }, [addons, addonCategory, search]);

  // The items the delete dialogs are about, looked up from what is already loaded.
  const planToDelete = confirmDelete != null ? items.find((x) => x.id === confirmDelete) ?? null : null;
  const addonToDelete = confirmDeleteAddon != null ? addons.find((x) => x.id === confirmDeleteAddon) ?? null : null;
  const dropInToDelete =
    confirmDeleteUsage != null ? usageServices.find((x) => x.id === confirmDeleteUsage) ?? null : null;

  return (
    <div
      style={{
        padding: "24px 32px",
        display: "flex",
        flexDirection: "column",
        gap: 20,
        width: "100%",
        maxWidth: "100%",
        minWidth: 0,
        boxSizing: "border-box",
      }}
    >
      {/* Top Navigation Tabs or Standard Header */}
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          flexWrap: "wrap",
          gap: 16,
          borderBottom: "1px solid var(--c-27272e)",
          paddingBottom: 16,
        }}
      >
        <div style={{ display: "flex", gap: 8, background: "var(--c-141417)", padding: 4, borderRadius: 8, border: "1px solid var(--c-27272e)" }}>
          <button
            type="button"
            onClick={() => setActiveTab("memberships")}
            style={{
              background: currentTab === "memberships" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
              border: currentTab === "memberships" ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
              color: currentTab === "memberships" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
              borderRadius: 6,
              padding: "7px 16px",
              fontSize: 13,
              fontWeight: currentTab === "memberships" ? 600 : 500,
              cursor: "pointer",
              display: "flex",
              alignItems: "center",
              gap: 8,
              transition: "all 120ms ease",
            }}
          >
            <span>Membership Packages</span>
          </button>

          {addonSubscriptionsEnabled && (
            <button
              type="button"
              onClick={() => setActiveTab("addons")}
              style={{
                background: currentTab === "addons" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
                border: currentTab === "addons" ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
                color: currentTab === "addons" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
                borderRadius: 6,
                padding: "7px 16px",
                fontSize: 13,
                fontWeight: currentTab === "addons" ? 600 : 500,
                cursor: "pointer",
                display: "flex",
                alignItems: "center",
                gap: 8,
                transition: "all 120ms ease",
              }}
            >
              <span>More Subscriptions</span>
            </button>
          )}

          <button
            type="button"
            onClick={() => setActiveTab("daily_passes")}
            style={{
              background: currentTab === "daily_passes" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
              border: currentTab === "daily_passes" ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
              color: currentTab === "daily_passes" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
              borderRadius: 6,
              padding: "7px 16px",
              fontSize: 13,
              fontWeight: currentTab === "daily_passes" ? 600 : 500,
              cursor: "pointer",
              display: "flex",
              alignItems: "center",
              gap: 8,
              transition: "all 120ms ease",
            }}
          >
            <span>Drop-Ins</span>
          </button>

          <button
            type="button"
            onClick={() => setActiveTab("discounts")}
            style={{
              background: currentTab === "discounts" ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
              border: currentTab === "discounts" ? "1px solid rgba(var(--rgb-ov), 0.2)" : "1px solid transparent",
              color: currentTab === "discounts" ? "var(--c-ffffff)" : "var(--c-94a3b8)",
              borderRadius: 6,
              padding: "7px 16px",
              fontSize: 13,
              fontWeight: currentTab === "discounts" ? 600 : 500,
              cursor: "pointer",
              display: "flex",
              alignItems: "center",
              gap: 8,
              transition: "all 120ms ease",
            }}
          >
            <span>Discounts</span>
          </button>
        </div>

        {!canCreate ? null : currentTab === "memberships" ? (
          <button
            className="button"
            onClick={() => {
              setEditing(null);
              setOpenModal(true);
            }}
            style={{ fontSize: 13, padding: "8px 16px", fontWeight: 600 }}
          >
            + Add Membership Package
          </button>
        ) : currentTab === "addons" ? (
          <button
            className="button"
            onClick={() => {
              setEditingAddon(null);
              setOpenAddonModal(true);
            }}
            style={{ fontSize: 13, padding: "8px 16px", fontWeight: 600 }}
          >
            + Add Subscription Offering
          </button>
        ) : currentTab === "daily_passes" ? (
          <button
            className="button"
            onClick={() => {
              setEditingUsage(null);
              setOpenUsageModal(true);
            }}
            style={{ fontSize: 13, padding: "8px 16px", fontWeight: 600 }}
          >
            + Add Drop-In Offering
          </button>
        ) : null}
      </div>

      {error && (
        <div
          style={{
            background: "rgba(239, 68, 68, 0.1)",
            border: "1px solid rgba(239, 68, 68, 0.3)",
            color: "var(--c-f87171)",
            padding: "10px 14px",
            borderRadius: 8,
            fontSize: 13,
          }}
        >
          {error}
        </div>
      )}

      {/* TAB 1: MEMBERSHIP PACKAGES */}
      {currentTab === "memberships" && (
        <>
          {/* Summary Category Cards */}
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
              label="Total Packages"
              value={totalServices}
              active={activeCategory === "all"}
              onClick={() => setActiveCategory("all")}
            />
            {membershipCategories.map((c) => {
              const count = categoryCounts.find((x) => x.category.toLowerCase() === c.toLowerCase())?.count || 0;
              return (
                <SummaryCard
                  key={c}
                  label={c.charAt(0).toUpperCase() + c.slice(1)}
                  value={count}
                  active={activeCategory === c}
                  onClick={() => setActiveCategory(c)}
                />
              );
            })}
          </div>

          {/* Search & Filter Bar */}
          <div
            style={{
              background: "var(--c-141417)",
              border: "1px solid var(--c-27272e)",
              borderRadius: 10,
              padding: "12px 16px",
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              flexWrap: "wrap",
              gap: 14,
              boxShadow: "0 4px 16px rgba(var(--rgb-shade), calc(0.2 * var(--shade-k)))",
            }}
          >
            <div style={{ position: "relative", minWidth: 260, flex: 1, maxWidth: 380 }}>
              <div style={{ position: "absolute", left: 12, top: "50%", transform: "translateY(-50%)", color: "var(--c-64748b)" }}>
                <SearchIcon />
              </div>
              <input
                type="text"
                placeholder="Search packages by name..."
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                className="input"
                style={{ width: "100%", paddingLeft: 34, fontSize: 13 }}
              />
            </div>
          </div>

          {/* Memberships Table */}
          <div
            style={{
              background: "var(--c-141417)",
              border: "1px solid var(--c-27272e)",
              borderRadius: 10,
              overflow: "hidden",
              boxShadow: "0 8px 24px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
            }}
          >
            <div style={{ overflowX: "auto", width: "100%" }}>
              <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left" }}>
                <thead>
                  <tr
                    style={{
                      background: "var(--c-0e0e11)",
                      borderBottom: "1px solid var(--c-27272e)",
                      color: "var(--c-94a3b8)",
                      fontSize: 12,
                      textTransform: "uppercase",
                      letterSpacing: "0.05em",
                    }}
                  >
                    <th style={{ padding: "12px 14px", width: "6%", minWidth: 50 }}>ID</th>
                    <th style={{ padding: "12px 14px", width: "26%", minWidth: 160 }}>Service Plan Name</th>
                    <th style={{ padding: "12px 14px", width: "12%", minWidth: 90 }}>Duration</th>
                    <th style={{ padding: "12px 14px", width: "14%", minWidth: 110 }}>Price (ETB)</th>
                    <th style={{ padding: "12px 14px", width: "12%", minWidth: 100 }}>Usage Limit</th>
                    <th style={{ padding: "12px 14px", width: "14%", minWidth: 110 }}>Category</th>
                    <th style={{ padding: "12px 14px", width: "8%", minWidth: 80 }}>Status</th>
                    <th style={{ padding: "12px 14px", width: "8%", minWidth: 80, textAlign: "right" }}>Actions</th>
                  </tr>
                </thead>
                <tbody>
                  {filteredMemberships.length === 0 ? (
                    <tr>
                      <td colSpan={8} style={{ padding: "36px 16px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
                        No services found matching the selected filter.
                      </td>
                    </tr>
                  ) : (
                    filteredMemberships.map((s) => (
                      <tr
                        key={s.id}
                        style={{
                          borderBottom: "1px solid var(--c-222228)",
                          transition: "background 100ms ease",
                        }}
                      >
                        <td style={{ padding: "12px 14px" }}>
                          <span style={{ fontFamily: "monospace", fontSize: 12, fontWeight: 600, color: "var(--c-cbd5e1)" }}>
                            #{s.id}
                          </span>
                        </td>
                        <td style={{ padding: "12px 14px", fontWeight: 600, color: "var(--c-ffffff)", fontSize: 13.5 }}>
                          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                            <span>{s.name}</span>
                            {s.group_size != null && (
                              <Badge tone="accent">
                                <span style={{ textTransform: "none" }}>
                                  Group of {s.group_size} · {s.group_pricing === "per_person" ? "priced per person" : "priced for the group"}
                                </span>
                              </Badge>
                            )}
                            <DiscountBadges discounts={getApplicableDiscounts("membership", s.id)} />
                          </div>
                        </td>
                        <td style={{ padding: "12px 14px", color: "var(--c-cbd5e1)", fontSize: 13 }}>
                          {s.period} day{s.period !== 1 ? "s" : ""}
                        </td>
                        <td style={{ padding: "12px 14px", fontWeight: 700, color: "var(--c-ffffff)", fontSize: 13, fontFamily: "monospace" }}>
                          {Number(s.price).toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} ETB
                        </td>
                        <td style={{ padding: "12px 14px", color: "var(--c-94a3b8)", fontSize: 13 }}>
                          {s.usage_type === "unlimited" ? "Unlimited" : `${s.max_usage_count} check-ins`}
                        </td>
                        <td style={{ padding: "12px 14px", color: "var(--c-cbd5e1)", fontSize: 13, textTransform: "capitalize" }}>
                          {s.category}
                        </td>
                        <td style={{ padding: "12px 14px" }}>
                          <span
                            style={{
                              fontSize: 12,
                              fontWeight: 600,
                              color: s.status === "active" ? "var(--c-4ade80)" : "var(--c-94a3b8)",
                              textTransform: "capitalize",
                            }}
                          >
                            {s.status}
                          </span>
                        </td>
                        <td style={{ padding: "12px 14px", textAlign: "right" }}>
                          <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
                            <button
                              className="button ghost"
                              onClick={() => setPriceHistoryFor({ itemType: "service", itemId: s.id, name: s.name })}
                              style={{ fontSize: 12, padding: "4px 10px" }}
                            >
                              Price history
                            </button>
                            {canEdit && (
                              <button
                                className="button ghost"
                                onClick={() => {
                                  setEditing(s);
                                  setOpenModal(true);
                                }}
                                style={{ fontSize: 12, padding: "4px 10px" }}
                              >
                                Edit
                              </button>
                            )}
                            {canDelete && (
                              <button
                                className="button ghost"
                                onClick={() => setConfirmDelete(s.id)}
                                style={{ fontSize: 12, padding: "4px 10px", color: "var(--c-f87171)" }}
                              >
                                Delete
                              </button>
                            )}
                          </div>
                        </td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            </div>
          </div>
        </>
      )}

      {/* TAB 2: ADD-ON SUBSCRIPTIONS & SERVICES */}
      {currentTab === "addons" && (
        <>
          {/* Category Pills & Search */}
          <div
            style={{
              background: "var(--c-141417)",
              border: "1px solid var(--c-27272e)",
              borderRadius: 10,
              padding: "14px 18px",
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              flexWrap: "wrap",
              gap: 14,
            }}
          >
            {/* Category Pills */}
            <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
              {addonCategories.map((c) => {
                const isSelected = addonCategory === c.id;
                return (
                  <button
                    key={c.id}
                    type="button"
                    onClick={() => setAddonCategory(c.id)}
                    style={{
                      background: isSelected ? "rgba(var(--rgb-ov), 0.12)" : "rgba(var(--rgb-ov), 0.03)",
                      border: isSelected ? "1px solid var(--c-ffffff)" : "1px solid var(--c-27272e)",
                      color: isSelected ? "var(--c-ffffff)" : "var(--c-94a3b8)",
                      borderRadius: 6,
                      padding: "6px 12px",
                      fontSize: 12.5,
                      fontWeight: isSelected ? 600 : 500,
                      cursor: "pointer",
                      display: "flex",
                      alignItems: "center",
                      gap: 6,
                      transition: "all 120ms ease",
                    }}
                  >
                    <span>{c.label}</span>
                  </button>
                );
              })}
            </div>

            {/* Search */}
            <div style={{ position: "relative", minWidth: 240, flex: 1, maxWidth: 320 }}>
              <div style={{ position: "absolute", left: 12, top: "50%", transform: "translateY(-50%)", color: "var(--c-64748b)" }}>
                <SearchIcon />
              </div>
              <input
                type="text"
                placeholder="Search add-ons..."
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                className="input"
                style={{ width: "100%", paddingLeft: 34, fontSize: 13 }}
              />
            </div>
          </div>

          {/* Add-ons Table */}
          <div
            style={{
              background: "var(--c-141417)",
              border: "1px solid var(--c-27272e)",
              borderRadius: 10,
              overflow: "hidden",
              boxShadow: "0 8px 24px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
            }}
          >
            <div style={{ overflowX: "auto", width: "100%" }}>
              <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left" }}>
                <thead>
                  <tr
                    style={{
                      background: "var(--c-0e0e11)",
                      borderBottom: "1px solid var(--c-27272e)",
                      color: "var(--c-94a3b8)",
                      fontSize: 12,
                      textTransform: "uppercase",
                      letterSpacing: "0.05em",
                    }}
                  >
                    <th style={{ padding: "12px 14px", width: "6%", minWidth: 50 }}>ID</th>
                    <th style={{ padding: "12px 14px", width: "24%", minWidth: 160 }}>Add-On Name</th>
                    <th style={{ padding: "12px 14px", width: "16%", minWidth: 120 }}>Category</th>
                    <th style={{ padding: "12px 14px", width: "18%", minWidth: 170 }}>Variants</th>
                    <th style={{ padding: "12px 14px", width: "20%", minWidth: 140 }}>Membership Access</th>
                    <th style={{ padding: "12px 14px", width: "10%", minWidth: 80 }}>Status</th>
                    <th style={{ padding: "12px 14px", width: "10%", minWidth: 90, textAlign: "right" }}>Actions</th>
                  </tr>
                </thead>
                <tbody>
                  {addonsLoading ? (
                    <tr>
                      <td colSpan={7} style={{ padding: "36px 16px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
                        Loading add-on services...
                      </td>
                    </tr>
                  ) : filteredAddons.length === 0 ? (
                    <tr>
                      <td colSpan={7} style={{ padding: "36px 16px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
                        No add-on services found. Click "+ Add Add-On Service" above to create one.
                      </td>
                    </tr>
                  ) : (
                    filteredAddons.map((ads) => {
                      const catInfo = addonCategories.find((c) => c.id === ads.category);

                      return (
                        <tr
                          key={ads.id}
                          style={{
                            borderBottom: "1px solid var(--c-222228)",
                            transition: "background 100ms ease",
                          }}
                        >
                          <td style={{ padding: "12px 14px" }}>
                            <span style={{ fontFamily: "monospace", fontSize: 12, fontWeight: 600, color: "var(--c-cbd5e1)" }}>
                              #{ads.id}
                            </span>
                          </td>
                          <td style={{ padding: "12px 14px" }}>
                            <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                              <div
                                style={{
                                  width: 10,
                                  height: 10,
                                  borderRadius: "50%",
                                  background: ads.color || "var(--c-38bdf8)",
                                  flexShrink: 0,
                                }}
                              />
                              <div>
                                <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                                  <span style={{ fontWeight: 600, color: "var(--c-ffffff)", fontSize: 13.5 }}>{ads.name}</span>
                                  <DiscountBadges discounts={getApplicableDiscounts("addon", ads.id)} />
                                </div>
                                {ads.description && (
                                  <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 2 }}>
                                    {ads.description}
                                  </div>
                                )}
                              </div>
                            </div>
                          </td>
                          <td style={{ padding: "12px 14px" }}>
                            <span
                              style={{
                                fontSize: 12,
                                fontWeight: 500,
                                color: "var(--c-cbd5e1)",
                                background: "rgba(var(--rgb-ov), 0.05)",
                                padding: "4px 8px",
                                borderRadius: 6,
                                display: "inline-flex",
                                alignItems: "center",
                                gap: 6,
                              }}
                            >
                              <span>{catInfo?.label || ads.category}</span>
                            </span>
                          </td>
                          <td style={{ padding: "10px 14px" }}>
                            {/* One line per variant on sale: name, period, price. */}
                            {(() => {
                              const onSale = (ads.variants ?? []).filter((v) => v.status === "active");
                              if (onSale.length === 0) {
                                return <span style={{ fontSize: 12, color: "var(--c-fbbf24)" }}>No variant on sale</span>;
                              }
                              return (
                                <div style={{ display: "grid", gap: 3 }}>
                                  {onSale.map((v) => (
                                    <div key={v.id} style={{ display: "flex", alignItems: "baseline", gap: 6, fontSize: 12 }}>
                                      <span style={{ color: "var(--c-cbd5e1)", whiteSpace: "nowrap" }}>
                                        {v.name}
                                        <span style={{ color: "var(--c-64748b)" }}> · {v.period_days}d</span>
                                      </span>
                                      <span
                                        style={{
                                          marginLeft: "auto",
                                          fontWeight: 700,
                                          fontFamily: "monospace",
                                          color: v.price === 0 ? "var(--c-4ade80)" : "var(--c-ffffff)",
                                          whiteSpace: "nowrap",
                                        }}
                                      >
                                        {v.price === 0
                                          ? "FREE"
                                          : `${v.price.toLocaleString(undefined, { maximumFractionDigits: 2 })} ETB`}
                                      </span>
                                    </div>
                                  ))}
                                </div>
                              );
                            })()}
                          </td>
                          <td style={{ padding: "12px 14px", fontSize: 12, color: "var(--c-94a3b8)" }}>
                            {ads.allowed_membership_ids && ads.allowed_membership_ids.length > 0 ? (
                              <span style={{ color: "var(--c-ffffff)", fontWeight: 500 }}>
                                Restricted ({ads.allowed_membership_ids.length} package{ads.allowed_membership_ids.length > 1 ? "s" : ""})
                              </span>
                            ) : (
                              <span>All Memberships</span>
                            )}
                          </td>
                          <td style={{ padding: "12px 14px" }}>
                            <span
                              style={{
                                fontSize: 12,
                                fontWeight: 600,
                                color: ads.status === "active" ? "var(--c-4ade80)" : "var(--c-94a3b8)",
                                textTransform: "capitalize",
                              }}
                            >
                              {ads.status}
                            </span>
                          </td>
                          <td style={{ padding: "12px 14px", textAlign: "right" }}>
                            <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
                              <button
                                className="button ghost"
                                onClick={() => setPriceHistoryFor({ itemType: "additional_service", itemId: ads.id, name: ads.name })}
                                style={{ fontSize: 12, padding: "4px 10px" }}
                              >
                                Price history
                              </button>
                              {canEdit && (
                                <button
                                  className="button ghost"
                                  onClick={() => {
                                    setEditingAddon(ads);
                                    setOpenAddonModal(true);
                                  }}
                                  style={{ fontSize: 12, padding: "4px 10px" }}
                                >
                                  Edit
                                </button>
                              )}
                              {canDelete && (
                                <button
                                  className="button ghost"
                                  onClick={() => setConfirmDeleteAddon(ads.id)}
                                  style={{ fontSize: 12, padding: "4px 10px", color: "var(--c-f87171)" }}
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
        </>
      )}

      
      {/* TAB 3: DAILY PASSES & SINGLE-USE SERVICES */}
      {currentTab === "daily_passes" && (
        <>
          {/* Category Pills & Search */}
          <div
            style={{
              background: "var(--c-141417)",
              border: "1px solid var(--c-27272e)",
              borderRadius: 10,
              padding: "14px 18px",
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              flexWrap: "wrap",
              gap: 14,
            }}
          >
            {/* Category Pills */}
            <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
              {usageCategories.map((c) => {
                const isSelected = usageCategory === c.id;
                const count = c.id === "all" ? usageServices.length : usageServices.filter((s) => s.category === c.id).length;
                return (
                  <button
                    key={c.id}
                    type="button"
                    onClick={() => setUsageCategory(c.id)}
                    style={{
                      background: isSelected ? "rgba(var(--rgb-ov), 0.12)" : "rgba(var(--rgb-ov), 0.03)",
                      border: isSelected ? "1px solid var(--c-ffffff)" : "1px solid var(--c-27272e)",
                      color: isSelected ? "var(--c-ffffff)" : "var(--c-94a3b8)",
                      borderRadius: 6,
                      padding: "6px 12px",
                      fontSize: 12.5,
                      fontWeight: isSelected ? 600 : 500,
                      cursor: "pointer",
                      display: "flex",
                      alignItems: "center",
                      gap: 6,
                      transition: "all 120ms ease",
                    }}
                  >
                    <span>{c.label}</span>
                    <span
                      style={{
                        fontSize: 11,
                        padding: "1px 5px",
                        borderRadius: 8,
                        background: isSelected ? "var(--c-ffffff)" : "rgba(var(--rgb-ov), 0.08)",
                        color: isSelected ? "var(--c-000000)" : "var(--c-94a3b8)",
                        fontWeight: 700,
                      }}
                    >
                      {count}
                    </span>
                  </button>
                );
              })}
            </div>

            {/* Search Input */}
            <div style={{ position: "relative", minWidth: 220 }}>
              <div style={{ position: "absolute", left: 10, top: "50%", transform: "translateY(-50%)", color: "var(--c-64748b)" }}>
                <SearchIcon />
              </div>
              <input
                type="text"
                placeholder="Search drop-in offerings..."
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                className="input"
                style={{ width: "100%", paddingLeft: 34, fontSize: 13 }}
              />
            </div>
          </div>

          {/* Drop-In Offerings Table */}
          <div
            style={{
              background: "var(--c-141417)",
              border: "1px solid var(--c-27272e)",
              borderRadius: 10,
              overflow: "hidden",
              boxShadow: "0 8px 24px rgba(var(--rgb-shade), calc(0.25 * var(--shade-k)))",
            }}
          >
            <div style={{ overflowX: "auto", width: "100%" }}>
              <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left" }}>
                <thead>
                  <tr
                    style={{
                      background: "var(--c-0e0e11)",
                      borderBottom: "1px solid var(--c-27272e)",
                      color: "var(--c-94a3b8)",
                      fontSize: 12,
                      textTransform: "uppercase",
                      letterSpacing: "0.05em",
                    }}
                  >
                    <th style={{ padding: "14px", width: 60 }}>ID</th>
                    <th style={{ padding: "14px" }}>Offering Name</th>
                    <th style={{ padding: "14px", width: 180 }}>Category</th>
                    <th style={{ padding: "14px", width: 140 }}>Price (ETB)</th>
                    <th style={{ padding: "14px", width: 100 }}>Status</th>
                    <th style={{ padding: "14px", width: 140, textAlign: "right" }}>Actions</th>
                  </tr>
                </thead>
                <tbody>
                  {usageLoading ? (
                    <tr>
                      <td colSpan={6} style={{ padding: "36px 16px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
                        Loading drop-in offerings...
                      </td>
                    </tr>
                  ) : filteredUsageServices.length === 0 ? (
                    <tr>
                      <td colSpan={6} style={{ padding: "36px 16px", textAlign: "center", color: "var(--c-94a3b8)", fontSize: 13 }}>
                        No drop-in offerings found. Click "+ Add Drop-In Offering" above to create one.
                      </td>
                    </tr>
                  ) : (
                    filteredUsageServices.map((usg) => {
                      const catInfo = usageCategories.find((c) => c.id === usg.category);

                      return (
                        <tr
                          key={usg.id}
                          style={{
                            borderBottom: "1px solid var(--c-222228)",
                            transition: "background 100ms ease",
                          }}
                        >
                          <td style={{ padding: "12px 14px" }}>
                            <span style={{ fontFamily: "monospace", fontSize: 12, fontWeight: 600, color: "var(--c-cbd5e1)" }}>
                              #{usg.id}
                            </span>
                          </td>
                          <td style={{ padding: "12px 14px" }}>
                            <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                              <div
                                style={{
                                  width: 10,
                                  height: 10,
                                  borderRadius: "50%",
                                  background: usg.color || "var(--c-38bdf8)",
                                  flexShrink: 0,
                                }}
                              />
                              <div>
                                <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                                  <span style={{ fontWeight: 600, color: "var(--c-ffffff)", fontSize: 13.5 }}>{usg.name}</span>
                                  <DiscountBadges discounts={getApplicableDiscounts("drop_in", usg.id)} />
                                </div>
                                {usg.description && (
                                  <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 2 }}>
                                    {usg.description}
                                  </div>
                                )}
                              </div>
                            </div>
                          </td>
                          <td style={{ padding: "12px 14px" }}>
                            <span
                              style={{
                                fontSize: 12,
                                fontWeight: 500,
                                color: "var(--c-cbd5e1)",
                                background: "rgba(var(--rgb-ov), 0.05)",
                                padding: "4px 8px",
                                borderRadius: 6,
                                display: "inline-flex",
                                alignItems: "center",
                                gap: 6,
                              }}
                            >
                              <span>{catInfo?.label || usg.category}</span>
                            </span>
                          </td>
                          <td style={{ padding: "12px 14px" }}>
                            <span style={{ fontWeight: 700, color: "var(--c-ffffff)", fontSize: 13, fontFamily: "monospace" }}>
                              {Number(usg.price).toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} ETB
                            </span>
                          </td>
                          <td style={{ padding: "12px 14px" }}>
                            <span
                              style={{
                                fontSize: 12,
                                fontWeight: 600,
                                color: usg.status === "active" ? "var(--c-4ade80)" : "var(--c-94a3b8)",
                                textTransform: "capitalize",
                              }}
                            >
                              {usg.status}
                            </span>
                          </td>
                          <td style={{ padding: "12px 14px", textAlign: "right" }}>
                            <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
                              <button
                                className="button ghost"
                                onClick={() => setPriceHistoryFor({ itemType: "usage_service", itemId: usg.id, name: usg.name })}
                                style={{ fontSize: 12, padding: "4px 10px" }}
                              >
                                Price history
                              </button>
                              {canEdit && (
                                <button
                                  className="button ghost"
                                  onClick={() => {
                                    setEditingUsage(usg);
                                    setOpenUsageModal(true);
                                  }}
                                  style={{ fontSize: 12, padding: "4px 10px" }}
                                >
                                  Edit
                                </button>
                              )}
                              {canDelete && (
                                <button
                                  className="button ghost"
                                  onClick={() => setConfirmDeleteUsage(usg.id)}
                                  style={{ fontSize: 12, padding: "4px 10px", color: "var(--c-f87171)" }}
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
        </>
      )}

      {/* TAB 4: PROMOTIONAL DISCOUNTS */}
      {currentTab === "discounts" && <DiscountsTab />}

      {/* Modals */}
      <ServiceModal
        open={openModal}
        initial={editing}
        onClose={() => {
          setOpenModal(false);
          setEditing(null);
        }}
        onSaved={loadMemberships}
      />

      <AdditionalServiceModal
        open={openAddonModal}
        service={editingAddon}
        onClose={() => {
          setOpenAddonModal(false);
          setEditingAddon(null);
        }}
        onSaved={loadAddons}
      />

      {planToDelete && (
        <CatalogDeleteModal
          kind="membership"
          id={planToDelete.id}
          name={planToDelete.name}
          isActive={planToDelete.status === "active"}
          onClose={() => setConfirmDelete(null)}
          onDelete={async () => {
            await serviceDelete(planToDelete.id);
            loadMemberships();
          }}
          onDeactivate={async () => {
            await serviceUpdate(planToDelete.id, {
              name: planToDelete.name,
              period: planToDelete.period,
              price: planToDelete.price,
              category: planToDelete.category,
              color: planToDelete.color ?? null,
              description: planToDelete.description ?? null,
              max_usage_count: planToDelete.max_usage_count ?? null,
              usage_type: planToDelete.usage_type === "limited" ? "limited" : "unlimited",
              group_size: planToDelete.group_size ?? null,
              group_pricing: planToDelete.group_pricing ?? null,
              status: "inactive",
            });
            loadMemberships();
          }}
        />
      )}

      
      <UsageServiceModal
        open={openUsageModal}
        initial={editingUsage}
        onClose={() => {
          setOpenUsageModal(false);
          setEditingUsage(null);
        }}
        onSaved={loadUsageServices}
      />

      {dropInToDelete && (
        <CatalogDeleteModal
          kind="drop_in"
          id={dropInToDelete.id}
          name={dropInToDelete.name}
          isActive={dropInToDelete.status === "active"}
          onClose={() => setConfirmDeleteUsage(null)}
          onDelete={async () => {
            await usageServiceDelete(dropInToDelete.id);
            await loadUsageServices();
          }}
          onDeactivate={async () => {
            await usageServiceUpdate(dropInToDelete.id, {
              name: dropInToDelete.name,
              category: dropInToDelete.category,
              description: dropInToDelete.description ?? null,
              price: dropInToDelete.price,
              status: "inactive",
              color: dropInToDelete.color ?? null,
            });
            await loadUsageServices();
          }}
        />
      )}

      {addonToDelete && (
        <CatalogDeleteModal
          kind="addon"
          id={addonToDelete.id}
          name={addonToDelete.name}
          isActive={addonToDelete.status === "active"}
          onClose={() => setConfirmDeleteAddon(null)}
          onDelete={async () => {
            await additionalServiceDelete(addonToDelete.id);
            loadAddons();
          }}
          onDeactivate={async () => {
            // Variants are left out, so the server keeps them as they are.
            await additionalServiceUpdate(addonToDelete.id, {
              name: addonToDelete.name,
              category: addonToDelete.category,
              description: addonToDelete.description ?? null,
              price: addonToDelete.price,
              is_free: addonToDelete.is_free,
              status: "inactive",
              color: addonToDelete.color ?? null,
              allowed_membership_ids: addonToDelete.allowed_membership_ids,
            });
            loadAddons();
          }}
        />
      )}
      {priceHistoryFor && (
        <PriceHistoryModal
          itemType={priceHistoryFor.itemType}
          itemId={priceHistoryFor.itemId}
          name={priceHistoryFor.name}
          onClose={() => setPriceHistoryFor(null)}
        />
      )}
    </div>
  );
}

function SummaryCard({
  label,
  value,
  active,
  onClick,
}: {
  label: string;
  value: number;
  active?: boolean;
  onClick?: () => void;
}) {
  return (
    <div
      onClick={onClick}
      style={{
        cursor: onClick ? "pointer" : "default",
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
        <div style={{ fontSize: 20, fontWeight: 700, color: "var(--c-ffffff)", fontFamily: "monospace" }}>{value}</div>
      </div>
    </div>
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

/**
 * All discounts that apply to one service, as compact badges.
 *
 * Each badge carries the amount and the code, since the code is what staff type at
 * checkout; the name, end date and remaining uses are in the tooltip.
 */
function DiscountBadges({ discounts }: { discounts: DiscountDto[] }) {
  if (discounts.length === 0) return null;
  return (
    <span style={{ display: "inline-flex", flexWrap: "wrap", gap: 4 }}>
      {discounts.map((d) => {
        const amount = d.discount_type === "percentage" ? `-${d.value}%` : `-${d.value} ETB`;
        const details = [
          `${d.name} (${d.code})`,
          d.applies_to_all ? "Applies to all services" : null,
          d.end_date ? `Ends ${new Date(d.end_date).toLocaleDateString()}` : null,
          d.max_uses != null ? `${d.max_uses - d.times_used} of ${d.max_uses} uses left` : null,
        ]
          .filter(Boolean)
          .join("\n");
        return (
          <span
            key={d.id}
            title={details}
            style={{
              background: "rgba(var(--rgb-green), 0.12)",
              border: "1px solid rgba(var(--rgb-green), 0.3)",
              color: "var(--c-4ade80)",
              fontSize: 11,
              fontWeight: 600,
              padding: "2px 6px",
              borderRadius: 4,
              display: "inline-flex",
              alignItems: "center",
              gap: 5,
              whiteSpace: "nowrap",
            }}
          >
            <span>{amount}</span>
            <span style={{ fontFamily: "monospace", fontSize: 10, color: "rgba(var(--rgb-green), 0.75)" }}>
              {d.code}
            </span>
          </span>
        );
      })}
    </span>
  );
}

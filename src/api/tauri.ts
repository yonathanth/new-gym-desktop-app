import { invoke } from "@tauri-apps/api/core";

export type ApiError =
  | { type: "Validation"; message: string }
  | { type: "NotFound" }
  | { type: "Conflict"; message: string }
  | { type: "Database" }
  | { type: "Unknown" };

export interface ServiceDto {
  id: number;
  name: string;
  period: number;
  price: number;
  category: string;
  color?: string | null;
  description?: string | null;
  max_usage_count?: number | null;
  usage_type: string;
  status: string;
  /** Set on a group plan: how many people take it together (exactly, or at least when `group_open_ended`). */
  group_size?: number | null;
  /** On a group plan, what `price` means. */
  group_pricing?: GroupPricing | null;
  /** On a group plan: `group_size` is a minimum ("N or more") and the price is per person. */
  group_open_ended?: boolean;
}

export type GroupPricing = "total" | "per_person";

/** Group plans are only given out through the Groups page. */
export function isGroupPlan(s: Pick<ServiceDto, "group_size">): boolean {
  return s.group_size != null;
}

/** "3 people" or "3+ people" for a group plan. */
export function groupSizeLabel(s: { group_size?: number | null; group_open_ended?: boolean }): string {
  if (s.group_size == null) return "";
  return `${s.group_size}${s.group_open_ended ? "+" : ""} people`;
}

/** Whether `people` is a size a group plan accepts. */
export function groupSizeFits(
  s: { group_size?: number | null; group_open_ended?: boolean },
  people: number,
): boolean {
  if (s.group_size == null) return false;
  return s.group_open_ended ? people >= s.group_size && people <= 50 : people === s.group_size;
}

export async function fingerprintStatusGet(): Promise<{
  type?: string;
  mode?: string;
  templates?: number;
  scanning?: boolean;
  [key: string]: any;
}> {
  return await invoke<{
    type?: string;
    mode?: string;
    templates?: number;
    scanning?: boolean;
    [key: string]: any;
  }>("fingerprint_status_get");
}

export async function fingerprintReloadTemplates(): Promise<string> {
  return await invoke<string>("api_fingerprint_reload_templates");
}

export async function fingerprintRetryDevice(): Promise<boolean> {
  return await invoke<boolean>("api_fingerprint_retry_device");
}

export interface CreateServiceInput {
  name: string;
  period: number;
  price: number;
  category: string;
  color?: string | null;
  description?: string | null;
  max_usage_count?: number | null;
  usage_type: "limited" | "unlimited";
  status: "active" | "inactive";
  group_size?: number | null;
  group_pricing?: GroupPricing | null;
  group_open_ended?: boolean;
}

export interface UpdateServiceInput extends CreateServiceInput {}

export interface ServiceCategoryCountDto {
  category: string;
  count: number;
}

export async function serviceCreate(
  input: CreateServiceInput
): Promise<ServiceDto> {
  return await invoke<ServiceDto>("api_service_create", { input });
}

export async function serviceList(params?: {
  limit?: number;
  offset?: number;
}): Promise<ServiceDto[]> {
  return await invoke<ServiceDto[]>("api_service_list", { params });
}

export async function serviceUpdate(
  id: number,
  input: UpdateServiceInput
): Promise<ServiceDto> {
  return await invoke<ServiceDto>("api_service_update", { id, input });
}

export async function serviceDelete(id: number): Promise<number> {
  return await invoke<number>("api_service_delete", { id });
}

export interface PriceHistoryRow {
  id: number;
  item_type: string;
  item_id: number;
  /** Set for an add-on variant's price. */
  variant_name: string | null;
  price: number;
  /** null: already the price when history began (recorded_at). */
  valid_from: string | null;
  /** null: still the price today. */
  valid_to: string | null;
  changed_by: string | null;
  recorded_at: string;
}

export async function priceHistory(
  itemType: "service" | "additional_service" | "usage_service",
  itemId: number,
): Promise<PriceHistoryRow[]> {
  return await invoke<PriceHistoryRow[]>("api_price_history", { itemType, itemId });
}

export type CatalogItemType = "service" | "additional_service" | "usage_service";

/** Ids of the sponsored plans (service), add-ons and drop-in types. */
export interface SponsoredIds {
  plans: number[];
  addons: number[];
  dropins: number[];
}

export async function sponsoredList(): Promise<SponsoredIds> {
  return await invoke<SponsoredIds>("api_sponsored_list");
}

export async function sponsoredSet(itemType: CatalogItemType, itemId: number, sponsored: boolean): Promise<void> {
  await invoke("api_sponsored_set", { itemType, itemId, sponsored });
}

export async function serviceCategoryCounts(): Promise<
  ServiceCategoryCountDto[]
> {
  return await invoke<ServiceCategoryCountDto[]>("api_service_category_counts");
}

// Member Types
export interface MemberDto {
  id: number;
  full_name: string;
  phone_number: string;
  email?: string | null;
  first_registered_at: string;
  membership_tier?: string | null;
  profile_image_url?: string | null;
  fingerprint_template?: number[] | null;
  subscription_start_date: string;
  subscription_end_date: string;
  subscription_used_count: number;
  subscription_status: string;
  frozen: number;
  frozen_start_date?: string | null;
  frozen_until_date?: string | null;
  frozen_reason?: string | null;
  freeze_duration_requested?: number | null;
  status: string;
  service_id?: number | null;
  external_member_id?: string | null;
  date_of_birth?: string | null;
  gender?: string | null;
  organization_name?: string | null;
  card_no?: string | null;
  goals?: string | null;
  blood_type?: string | null;
  age?: number | null;
  height?: string | null;
  telegram_username?: string | null;
  remark?: string | null;
  objective?: string | null;
  /** How they heard about the gym; null when not recorded. */
  heard_from?: string | null;
  created_at: string;
  updated_at: string;
}

export interface MemberSummaryDto {
  id: number;
  full_name: string;
  phone_number: string;
  subscription_start_date: string;
  service_name?: string | null;
  status: string;
  due: number; // days left
  has_fingerprint: boolean;
  fingerprint_corrupted: boolean;
}

export interface CreateMemberInput {
  full_name: string;
  service_id: number;
  phone_number: string;
  email?: string | null;
  profile_image_url?: string | null;
  fingerprint_template?: number[] | null;
  status?: string | null; // defaults to "pending"
  subscription_start_date?: string | null;
  payment_method_id?: number | null;
  registration_fee_amount?: number | null;
  includes_trainer?: boolean | null;
  trainer_add_on_amount?: number | null;
  /** Books the income even when the member is only pending. */
  record_payment?: boolean | null;
  external_member_id?: string | null;
  date_of_birth?: string | null;
  gender?: string | null;
  organization_name?: string | null;
  card_no?: string | null;
  goals?: string | null;
  blood_type?: string | null;
  age?: number | null;
  height?: string | null;
  telegram_username?: string | null;
  remark?: string | null;
  objective?: string | null;
  heard_from?: string | null;
}

export interface UpdateMemberInput {
  full_name: string;
  service_id?: number | null;
  phone_number: string;
  email?: string | null;
  profile_image_url?: string | null;
  fingerprint_template?: number[] | null;
  subscription_start_date?: string | null;
  subscription_used_count?: number | null;
  // Frozen edit fields (only used when current status is 'frozen')
  freeze_duration_requested?: number | null;
  frozen_start_date?: string | null;
  frozen_reason?: string | null;
  external_member_id?: string | null;
  date_of_birth?: string | null;
  gender?: string | null;
  organization_name?: string | null;
  card_no?: string | null;
  goals?: string | null;
  blood_type?: string | null;
  age?: number | null;
  height?: string | null;
  telegram_username?: string | null;
  remark?: string | null;
  objective?: string | null;
  /** Leave out to keep what is there; "" clears it. */
  heard_from?: string | null;
  /** Why the plan, start date or visit count changed. Required for those, which only admins and supervisors may change. */
  change_reason?: string | null;
}

/**
 * The members list's combined filter. Each list means "any of these"; the lists
 * combine with AND. Empty lists do not filter.
 */
export interface MemberFilter {
  service_ids?: number[];
  addon_ids?: number[];
  variant_ids?: number[];
  /** The member's own trainer, or the trainer on any of their add-ons. */
  trainer_ids?: number[];
  member_statuses?: string[];
  /** Combined with the add-on choices: "has one of those add-ons in this state". */
  addon_statuses?: string[];
}

export interface MemberListParams {
  search?: string;
  service_filter?: number;
  status_filter?: string;
  filter?: MemberFilter;
  sort_by?: string;
  sort_order?: string;
  limit?: number;
  offset?: number;
}

export interface MemberCountsDto {
  total: number;
  active: number;
  inactive: number;
  frozen: number;
  pending: number;
}

// Member API Functions
export async function memberCreate(
  input: CreateMemberInput
): Promise<MemberDto> {
  return await invoke<MemberDto>("api_member_create", { input });
}

export interface PaginatedMemberList {
  data: MemberSummaryDto[];
  total: number;
  page: number;
  limit: number;
}

export async function memberList(
  params?: MemberListParams
): Promise<PaginatedMemberList> {
  return await invoke<PaginatedMemberList>("api_member_list", { params });
}

export async function memberCounts(): Promise<MemberCountsDto> {
  return await invoke<MemberCountsDto>("api_member_counts");
}

export async function memberGetById(id: number): Promise<MemberDto> {
  return await invoke<MemberDto>("api_member_get_by_id", { id });
}

export async function memberUpdate(
  id: number,
  input: UpdateMemberInput
): Promise<MemberDto> {
  return await invoke<MemberDto>("api_member_update", { id, input });
}

export async function memberDelete(id: number): Promise<number> {
  return await invoke<number>("api_member_delete", { id });
}

// Fingerprint API
export async function fingerprintEnrollRequest(): Promise<boolean> {
  return await invoke<boolean>("api_fingerprint_enroll_request");
}

// Attendance API
export interface AttendanceResultDto {
  member_id: number;
  full_name: string;
  status: string;
  days_left: number;
  checked_in_today: boolean;
  was_recorded_now: boolean;
  message: string;
  service_name?: string | null;
  service_color?: string | null;
  subject_type?: "member" | "staff";
  staff_id?: number;
  scanned_at?: string;
}

export async function attendanceCheckInByMemberId(
  member_id: number
): Promise<AttendanceResultDto> {
  return await invoke<AttendanceResultDto>(
    "api_attendance_check_in_by_member_id",
    { memberId: member_id, member_id }
  );
}

export interface AttendanceListItemDto {
  id: number;
  full_name: string;
  phone_number: string;
  status: string;
  start_date: string;
  days_left: number;
  checked_in_at: string;
  session_on_floor: boolean;
  /** Member's assigned service / package name */
  service_name?: string | null;
  service_color?: string | null;
}

export type AttendanceSessionFilter = "all" | "on_floor" | "likely_left";

export interface AttendanceListParams {
  date: string; // yyyy-MM-dd (Gregorian)
  search?: string;
  sort_by?: "name" | "id" | "due" | "checked_in_at";
  sort_order?: "asc" | "desc";
  limit?: number;
  offset?: number;
  start_hour?: number | null;
  end_hour?: number | null;
  session_filter?: AttendanceSessionFilter;
}

export async function attendanceListByDate(
  params: AttendanceListParams
): Promise<AttendanceListItemDto[]> {
  return await invoke<AttendanceListItemDto[]>("api_attendance_list_by_date", {
    params,
  });
}

export async function attendanceCountByDate(params: {
  date: string;
  start_hour?: number | null;
  end_hour?: number | null;
  session_filter?: AttendanceSessionFilter;
}): Promise<{ date: string; count: number }> {
  return await invoke<{ date: string; count: number }>(
    "api_attendance_count_by_date",
    {
      date: params.date,
      start_hour: params.start_hour ?? null,
      end_hour: params.end_hour ?? null,
      session_filter:
        params.session_filter && params.session_filter !== "all"
          ? params.session_filter
          : null,
    }
  );
}

export interface AttendanceServiceCountDto {
  service_id?: number | null;
  service_name?: string | null;
  count: number;
}

export interface AttendanceStatsDto {
  total: number;
  unique_members: number;
  service_counts: AttendanceServiceCountDto[];
}

export async function attendanceStatsByDate(params: {
  date: string;
  start_hour?: number | null;
  end_hour?: number | null;
  session_filter?: AttendanceSessionFilter;
}): Promise<AttendanceStatsDto> {
  return await invoke<AttendanceStatsDto>("api_attendance_stats_by_date", {
    params: {
      ...params,
      session_filter:
        params.session_filter && params.session_filter !== "all"
          ? params.session_filter
          : null,
    },
  });
}

// Staff API
export type StaffStatus = "active" | "suspended" | "terminated";

export interface StaffDto {
  id: number;
  full_name: string;
  phone_number: string | null;
  role: string | null;
  has_fingerprint: boolean;
  expected_check_in_by: string | null;
  status: StaffStatus;
  created_at: string;
  updated_at: string;
}

export interface StaffListParams {
  search?: string;
  limit?: number;
  offset?: number;
}

export async function staffList(params?: StaffListParams): Promise<StaffDto[]> {
  return await invoke<StaffDto[]>("api_staff_list", { params: params ?? {} });
}

export async function staffCount(search?: string): Promise<number> {
  return await invoke<number>("api_staff_count", { search: search ?? null });
}

export async function staffGetById(id: number): Promise<StaffDto> {
  return await invoke<StaffDto>("api_staff_get_by_id", { id });
}

export interface CreateStaffInput {
  full_name: string;
  phone_number?: string | null;
  role?: string | null;
  fingerprint_template?: number[] | null;
  expected_check_in_by?: string | null;
}

export interface UpdateStaffInput {
  full_name?: string | null;
  phone_number?: string | null;
  role?: string | null;
  fingerprint_template?: number[] | null;
  expected_check_in_by?: string | null;
}

export async function staffCreate(input: CreateStaffInput): Promise<StaffDto> {
  return await invoke<StaffDto>("api_staff_create", { input });
}

export async function staffUpdate(
  id: number,
  input: UpdateStaffInput
): Promise<StaffDto> {
  return await invoke<StaffDto>("api_staff_update", { id, input });
}

/**
 * Sets employment status.
 *
 * Suspending or terminating revokes door access immediately while keeping the
 * person and their attendance history - deleting them was the only way before.
 */
export async function staffSetStatus(
  id: number,
  status: StaffStatus
): Promise<StaffDto> {
  return await invoke<StaffDto>("api_staff_set_status", { id, status });
}

export async function staffDelete(id: number): Promise<void> {
  return await invoke<void>("api_staff_delete", { id });
}

export interface StaffAttendanceRecordDto {
  id: number;
  staff_id: number;
  full_name: string;
  scanned_at: string;
}

export interface StaffAttendanceDaysDto {
  days_with_attendance: number;
  total_days_in_range: number;
}

export async function staffAttendanceRecordScan(
  staff_id: number
): Promise<{ staff_id: number; full_name: string; scanned_at: string; message: string }> {
  return await invoke("api_staff_attendance_record_scan", { staff_id });
}

export async function staffAttendanceListByStaffAndRange(
  staff_id: number,
  from_date: string,
  to_date: string
): Promise<StaffAttendanceRecordDto[]> {
  return await invoke<StaffAttendanceRecordDto[]>(
    "api_staff_attendance_list_by_staff_and_range",
    { staffId: staff_id, fromDate: from_date, toDate: to_date }
  );
}

export async function staffAttendanceListByDate(
  date: string
): Promise<StaffAttendanceRecordDto[]> {
  return await invoke<StaffAttendanceRecordDto[]>(
    "api_staff_attendance_list_by_date",
    { date }
  );
}

export async function staffAttendanceDaysInRange(
  staff_id: number,
  from_date: string,
  to_date: string
): Promise<StaffAttendanceDaysDto> {
  return await invoke<StaffAttendanceDaysDto>(
    "api_staff_attendance_days_in_range",
    { staffId: staff_id, fromDate: from_date, toDate: to_date }
  );
}

// Potential Customer Types
export interface PotentialCustomerDto {
  id: number;
  cloud_id: number;
  full_name: string;
  phone_number: string;
  email?: string | null;
  registered_at: string;
  status: string;
  converted_at?: string | null;
  converted_to_member_id?: number | null;
  service_id?: number | null;
  notes?: string | null;
  age?: number | null;
  height?: string | null;
  telegram_username?: string | null;
  remark?: string | null;
  objective?: string | null;
  /** "local" when added at the desk, "cloud" when it came from the website. */
  source?: "local" | "cloud";
  /** SMS sent to them that did not fail, and when the last went out (ISO). */
  sms_count?: number;
  last_sms_at?: string | null;
}

/** What the prospects list is narrowed to. Every part is optional. */
export interface LeadFilter {
  status?: string;
  search?: string;
  /** Which date the range applies to: when they were added, or when they joined. */
  date_field?: "added" | "joined";
  from?: string;
  to?: string;
  /** The plans they said they were interested in; any of them matches. */
  service_ids?: number[];
  source?: "local" | "cloud";
}

export interface PotentialCustomerListParams extends LeadFilter {
  limit?: number;
  offset?: number;
}

export interface ConvertToMemberInput {
  potential_customer_id: number;
  service_id: number;
  subscription_start_date?: string;
  payment_method_id?: number;
  status?: string;
  goals?: string | null;
  blood_type?: string | null;
  fingerprint_template?: number[] | null;
  date_of_birth?: string | null;
  gender?: string | null;
  registration_fee_amount?: number | null;
  includes_trainer?: boolean | null;
  trainer_add_on_amount?: number | null;
  /** Books the income even when the converted member stays pending. */
  record_payment?: boolean | null;
  age?: number | null;
  height?: string | null;
  telegram_username?: string | null;
  remark?: string | null;
  objective?: string | null;
  heard_from?: string | null;
}

export async function potentialCustomerFetch(): Promise<number> {
  return await invoke<number>("api_potential_customer_fetch");
}

export async function potentialCustomerList(
  params?: PotentialCustomerListParams
): Promise<PotentialCustomerDto[]> {
  return await invoke<PotentialCustomerDto[]>("api_potential_customer_list", {
    params: params || {},
  });
}

/** A lead entered at the desk, or edits to any lead. */
export interface LeadInput {
  full_name: string;
  phone_number: string;
  email?: string | null;
  service_id?: number | null;
  notes?: string | null;
  age?: number | null;
  height?: string | null;
  telegram_username?: string | null;
  remark?: string | null;
  objective?: string | null;
}

export async function potentialCustomerCreate(input: LeadInput): Promise<PotentialCustomerDto> {
  return await invoke<PotentialCustomerDto>("api_potential_customer_create", { input });
}

export async function potentialCustomerUpdate(id: number, input: LeadInput): Promise<PotentialCustomerDto> {
  return await invoke<PotentialCustomerDto>("api_potential_customer_update", { id, input });
}

/** "pending" = still interested, "ignored" = not interested. */
export async function potentialCustomerSetStatus(id: number, status: "pending" | "ignored"): Promise<PotentialCustomerDto> {
  return await invoke<PotentialCustomerDto>("api_potential_customer_set_status", { id, status });
}

export interface LeadCounts {
  all: number;
  pending: number;
  converted: number;
  ignored: number;
  local: number;
  this_week: number;
  /** Rows matching the given status and search, for paging. */
  matching: number;
}

/** Counts within the filter: per status (ignoring the filter's status) and matching all of it. */
export async function potentialCustomerCounts(filter: LeadFilter): Promise<LeadCounts> {
  return await invoke<LeadCounts>("api_potential_customer_counts", { filter });
}

export async function potentialCustomerDelete(id: number): Promise<void> {
  return await invoke<void>("api_potential_customer_delete", { id });
}

export async function potentialCustomerConvert(
  input: ConvertToMemberInput
): Promise<MemberDto> {
  return await invoke<MemberDto>("api_potential_customer_convert", { input });
}

// Status Management Types
export interface StatusEngineResult {
  transitions_processed: number;
  members_updated: number;
  errors: string[];
}

export interface ActivateMemberInput {
  subscription_start_date: string;
  payment_method_id?: number | null;
  includes_trainer?: boolean | null;
  trainer_add_on_amount?: number | null;
  /** Omit or true to book the subscription income, as activation has always done. */
  record_payment?: boolean | null;
  /** A discount on the subscription payment taken at activation. */
  discount_code?: string | null;
  discount_amount?: number | null;
}

export interface FreezeMemberInput {
  freeze_type?: "period" | "date_range" | "indefinite";
  freeze_duration_days?: number | null;
  frozen_start_date?: string | null;
  frozen_until_date?: string | null;
  reason?: string | null;
}

export interface UnfreezeMemberInput {
  extend_subscription: boolean;
}

export interface DeactivateMemberInput {
  reason: string;
}

export interface ReactivateMemberInput {
  new_service_id: number;
  subscription_start_date: string;
  payment_method_id?: number | null;
  includes_trainer?: boolean | null;
  trainer_add_on_amount?: number | null;
  /** A discount on the renewal payment; recorded on the transaction and counted as a use. */
  discount_code?: string | null;
  discount_amount?: number | null;
}

// Status Management API Functions
export async function triggerStatusEngine(): Promise<StatusEngineResult> {
  return await invoke<StatusEngineResult>("api_trigger_status_engine");
}

export async function activatePendingMember(
  memberId: number,
  input: ActivateMemberInput
): Promise<MemberDto> {
  return await invoke<MemberDto>("api_activate_pending_member", {
    member_id: memberId,
    memberId,
    input,
  });
}

function formatToFullISO(dStr?: string | null): string | null {
  if (!dStr) return null;
  const trimmed = dStr.trim();
  if (!trimmed) return null;
  if (trimmed.includes("T")) return trimmed;
  return `${trimmed}T00:00:00.000Z`;
}

export async function freezeMember(
  memberId: number,
  input: FreezeMemberInput
): Promise<MemberDto> {
  const startDate = formatToFullISO(input.frozen_start_date) || new Date().toISOString();
  const untilDate = formatToFullISO(input.frozen_until_date);

  const payload = {
    freeze_duration_days:
      input.freeze_duration_days != null && input.freeze_duration_days > 0
        ? input.freeze_duration_days
        : 365,
    reason:
      input.reason && input.reason.trim()
        ? input.reason.trim()
        : input.freeze_type === "indefinite"
        ? "Indefinite freeze"
        : "Member requested freeze",
    freeze_type: input.freeze_type || (input.freeze_duration_days ? "period" : "indefinite"),
    frozen_start_date: startDate,
    frozen_until_date: untilDate,
  };

  return await invoke<MemberDto>("api_freeze_member", {
    member_id: memberId,
    memberId,
    input: payload,
  });
}

export async function unfreezeMember(
  memberId: number,
  input: UnfreezeMemberInput
): Promise<MemberDto> {
  return await invoke<MemberDto>("api_unfreeze_member", {
    member_id: memberId,
    memberId,
    input,
  });
}

export async function deactivateMember(
  memberId: number,
  input: DeactivateMemberInput
): Promise<MemberDto> {
  return await invoke<MemberDto>("api_deactivate_member", {
    member_id: memberId,
    memberId,
    input,
  });
}

export async function reactivateMember(
  memberId: number,
  input: ReactivateMemberInput
): Promise<MemberDto> {
  return await invoke<MemberDto>("api_reactivate_member", {
    member_id: memberId,
    memberId,
    input,
  });
}

// Notifications API
export interface NotificationDto {
  id: number;
  title: string;
  message: string;
  type: string;
  read: boolean;
  created_at: string;
  updated_at: string;
}

export async function notificationList(params?: {
  unread?: boolean;
  notif_type?: string;
  limit?: number;
  offset?: number;
}): Promise<NotificationDto[]> {
  return await invoke<NotificationDto[]>("api_notification_list", { params });
}

export async function notificationDelete(id: number): Promise<number> {
  return await invoke<number>("api_notification_delete", { id });
}

export async function notificationMarkRead(
  id: number,
  read: boolean
): Promise<number> {
  return await invoke<number>("api_notification_mark_read", { id, read });
}

export async function notificationMarkAllRead(): Promise<number> {
  return await invoke<number>("api_notification_mark_all_read");
}

export async function notificationUnreadCount(): Promise<number> {
  return await invoke<number>("api_notification_unread_count");
}

export const countUnreadNotifications = notificationUnreadCount;

// Analytics API
export interface AnalyticsUserDto {
  id: number;
  full_name: string;
  email?: string | null;
  phone_number: string;
  first_registered_at: string;
  status: string;
  service_id?: number | null;
}

export interface AnalyticsDataDto {
  period: string;
  start_date: string;
  end_date: string;
  total_new_members: number;
  new_members: AnalyticsUserDto[];
  daily_breakdown: { date: string; count: number }[];
}

export interface OverallStatsDto {
  total_members: number;
  active_members: number;
  pending_members: number;
  frozen_members: number;
  inactive_members: number;
}

export async function analyticsOverallStats(): Promise<OverallStatsDto> {
  return await invoke<OverallStatsDto>("api_analytics_overall_stats");
}

export async function analyticsGet(period: string): Promise<AnalyticsDataDto> {
  return await invoke<AnalyticsDataDto>("api_analytics_get", {
    params: { period },
  });
}

export interface SliceDto {
  label: string;
  count: number;
}

// Reports
export interface ReportSegmentInput {
  label: string;
  start_date: string; // ISO
  end_date: string; // ISO
}

export interface ReportColumnDto {
  key: string;
  label: string;
}

export interface ReportRowDto {
  payment_method_id?: number | null;
  label: string;
}

export interface ReportTableDto {
  label: string;
  start_date: string;
  end_date: string;
  columns: ReportColumnDto[];
  rows: ReportRowDto[];
  values: number[][];
  row_totals: number[];
  col_totals: number[];
  grand_total: number;
}

export async function reportsFinancialTables(
  segments: ReportSegmentInput[]
): Promise<ReportTableDto[]> {
  return await invoke<ReportTableDto[]>("api_reports_financial_tables", {
    segments,
  });
}
export async function analyticsMemberDistributionByStatus(): Promise<
  SliceDto[]
> {
  return await invoke<SliceDto[]>("api_analytics_member_distribution_status");
}
export async function analyticsMemberDistributionByService(): Promise<
  SliceDto[]
> {
  return await invoke<SliceDto[]>("api_analytics_member_distribution_service");
}
export async function analyticsAttendance(
  period: "week" | "month" | "year"
): Promise<{ label: string; count: number }[]> {
  return await invoke<{ label: string; count: number }[]>(
    "api_analytics_attendance",
    { params: { period } }
  );
}

export async function analyticsHourlyAttendance(
  period: string
): Promise<{ label: string; count: number }[]> {
  return await invoke<{ label: string; count: number }[]>(
    "api_analytics_hourly_attendance",
    { params: { period } }
  );
}

export async function analyticsOverallForPeriod(
  period: string
): Promise<OverallStatsDto> {
  return await invoke<OverallStatsDto>("api_analytics_overall_for_period", {
    period,
  });
}

// Settings API
export interface SystemSettingsDto {
  installation_code: string;
  gym_name?: string | null;
  website_url?: string | null;
  calendar_system: "gc" | "et";
  attendance_session_timeout_minutes: number;
  trainer_add_on_default_amount: number;
  registration_fee_default_amount: number;
  /** Whether anyone may group members who are already registered. */
  group_assign_enabled?: boolean;
  /** Whether "Relink all" is offered on the terminal audit page. */
  relink_enabled?: boolean;
}

export async function settingsGet(): Promise<SystemSettingsDto> {
  return await invoke<SystemSettingsDto>("api_settings_get");
}

export async function settingsUpdateAttendanceSessionTimeout(
  attendance_session_timeout_minutes: number
): Promise<SystemSettingsDto> {
  return await invoke<SystemSettingsDto>(
    "api_settings_update_attendance_session_timeout",
    { input: { attendance_session_timeout_minutes } }
  );
}

export async function settingsUpdateTrainerAddOnDefault(
  trainer_add_on_default_amount: number
): Promise<SystemSettingsDto> {
  return await invoke<SystemSettingsDto>(
    "api_settings_update_trainer_add_on_default",
    { input: { trainer_add_on_default_amount } }
  );
}

export async function settingsUpdateRegistrationFeeDefault(
  registration_fee_default_amount: number
): Promise<SystemSettingsDto> {
  return await invoke<SystemSettingsDto>(
    "api_settings_update_registration_fee_default",
    { input: { registration_fee_default_amount } }
  );
}

/** Managers only. */
export async function settingsUpdateRelink(relink_enabled: boolean): Promise<SystemSettingsDto> {
  return await invoke<SystemSettingsDto>("api_settings_update_relink", { input: { relink_enabled } });
}

/** Managers only. */
export async function settingsUpdateGroupAssign(group_assign_enabled: boolean): Promise<SystemSettingsDto> {
  return await invoke<SystemSettingsDto>("api_settings_update_group_assign", {
    input: { group_assign_enabled },
  });
}

export async function settingsUpdateCalendar(
  calendar_system: "gc" | "et"
): Promise<SystemSettingsDto> {
  return await invoke<SystemSettingsDto>("api_settings_update_calendar", {
    input: { calendar_system },
  });
}

export async function settingsUpdateGymName(
  gym_name: string
): Promise<SystemSettingsDto> {
  return await invoke<SystemSettingsDto>("api_settings_update_gym_name", {
    input: { gym_name },
  });
}

// Import/Export API
export interface HealthMetricReminderDto {
  id: number;
  reminder_type: string;
  days_interval: number;
  enabled: number;
  created_at: string;
  updated_at: string;
}

export interface ExportBundleV1 {
  version: number;
  services: ServiceDto[];
  // members in export include full fields; reuse MemberDto for strong typing
  members: MemberDto[];
  payment_methods?: PaymentMethodDto[];
  income_categories?: IncomeCategoryDto[];
  expense_categories?: ExpenseCategoryDto[];
  transactions?: TransactionDto[];
  health_metric_history?: HealthMetricHistoryDto[];
  health_metric_standards?: HealthMetricStandardDto[];
  health_metric_reminders?: HealthMetricReminderDto[];
}

export async function exportData(): Promise<ExportBundleV1> {
  return await invoke<ExportBundleV1>("api_export_data");
}

export async function importData(bundle: ExportBundleV1): Promise<boolean> {
  return await invoke<boolean>("api_import_data", { input: { bundle } });
}

// Licensing API
export interface LicenseStatusDto {
  licensed: boolean;
  mode?: string | null;
  expires_at?: string | null;
  installation_code: string;
  gym_name?: string | null;
}
export interface ApplyLicenseInput {
  token: string;
}
export interface ApplyRecoveryInput {
  token: string;
}

export async function licenseStatus(): Promise<LicenseStatusDto> {
  return await invoke<LicenseStatusDto>("api_license_status");
}
export async function licenseApply(input: ApplyLicenseInput) {
  return await invoke<{ token: string }>("api_license_apply", { input });
}
export async function licenseClear() {
  return await invoke<LicenseStatusDto>("api_license_clear");
}
export interface RootSetLicenseInput {
  licensed: boolean;
  mode: "unlimited" | "periodic" | string;
  expires_at?: string | null;
}
export async function licenseRootSet(input: RootSetLicenseInput): Promise<LicenseStatusDto> {
  return await invoke<LicenseStatusDto>("api_license_root_set", { input });
}
export async function recoveryApply(input: ApplyRecoveryInput) {
  return await invoke<boolean>("api_recovery_apply", { input });
}

// PIN API
export async function pinStatus(): Promise<boolean> {
  return await invoke<boolean>("api_pin_status");
}
export async function pinEnable(pin: string): Promise<boolean> {
  return await invoke<boolean>("api_pin_enable", { input: { pin } });
}
export async function pinDisable(): Promise<boolean> {
  return await invoke<boolean>("api_pin_disable");
}
export async function pinVerify(pin: string): Promise<boolean> {
  return await invoke<boolean>("api_pin_verify", { input: { pin } });
}

// Multi-role Users & Authentication API

/**
 * The accounts every installation starts with. They keep their name and role;
 * shalops-ad is never deleted, the other two only once someone else has their role.
 * The backend enforces this; these only shape the screens.
 */
export const DEFAULT_ACCOUNT_ROLES: Record<string, "admin" | "supervisor" | "staff"> = {
  "shalops-ad": "admin",
  "shalops-sv": "supervisor",
  "shalops-st": "staff",
};

export function isDefaultAccount(username: string): boolean {
  return username.trim().toLowerCase() in DEFAULT_ACCOUNT_ROLES;
}

export function isDefaultAdmin(username: string): boolean {
  return username.trim().toLowerCase() === "shalops-ad";
}

export interface UserDto {
  id: number;
  username: string;
  role: "admin" | "staff" | string;
  created_at: string;
  updated_at: string;
  /** Kept from signing in and off the sign-in screen */
  login_disabled?: boolean;
}

/** Admins block supervisors and staff; supervisors block staff. */
export async function userSetSignInAllowed(id: number, allowed: boolean): Promise<UserDto> {
  return await invoke<UserDto>("api_user_set_sign_in_allowed", { id, allowed });
}

export interface CreateUserInput {
  username: string;
  pin: string;
  role?: string;
}

export interface UpdateUserInput {
  username?: string;
  pin?: string;
  role?: string;
}

export interface UpdateSelfInput {
  username?: string;
  old_pin?: string;
  pin?: string;
}

export interface AuthenticateInput {
  username: string;
  pin: string;
}

export async function userList(): Promise<UserDto[]> {
  return await invoke<UserDto[]>("api_user_list");
}

export interface LoginAccount {
  id: number;
  username: string;
}

/** Accounts for the sign-in picker. Callable before anyone is signed in. */
export async function userLoginAccounts(): Promise<LoginAccount[]> {
  return await invoke<LoginAccount[]>("api_user_login_accounts");
}

export async function userListAllRoot(): Promise<UserDto[]> {
  return await invoke<UserDto[]>("api_user_list_all_root");
}

export async function userGetById(id: number): Promise<UserDto> {
  return await invoke<UserDto>("api_user_get_by_id", { id });
}

export async function userCreate(input: CreateUserInput): Promise<UserDto> {
  return await invoke<UserDto>("api_user_create", { input });
}

export async function userUpdate(
  id: number,
  input: UpdateUserInput
): Promise<UserDto> {
  return await invoke<UserDto>("api_user_update", { id, input });
}

export async function userUpdateRoot(
  id: number,
  username: string,
  pin?: string
): Promise<UserDto> {
  return await invoke<UserDto>("api_user_update_root", { id, username, pin });
}

export async function userDelete(id: number): Promise<boolean> {
  return await invoke<boolean>("api_user_delete", { id });
}

export async function userAuthenticate(
  input: AuthenticateInput
): Promise<UserDto> {
  return await invoke<UserDto>("api_user_authenticate", { input });
}

export async function userUpdateSelf(
  userId: number,
  input: UpdateSelfInput
): Promise<UserDto> {
  return await invoke<UserDto>("api_user_update_self", { userId, input });
}

// Logging API
export interface LogEntry {
  timestamp: string;
  level: string;
  component: string;
  operation: string;
  message: string;
  error_id?: string;
  member_id?: number;
  service_id?: number;
  error_type?: string;
  additional_data?: any;
}

export interface LogsResponse {
  logs: LogEntry[];
  total_count: number;
}

export interface LogStatsResponse {
  total_logs: number;
  error_logs: number;
  log_directory: string;
  recent_errors: LogEntry[];
}

export interface LogParams {
  limit?: number;
  error_id?: string;
}

export async function getRecentLogs(params?: LogParams): Promise<LogsResponse> {
  return await invoke<LogsResponse>("api_logs_get_recent", { params });
}

export async function getErrorLogs(params?: LogParams): Promise<LogsResponse> {
  return await invoke<LogsResponse>("api_logs_get_errors", { params });
}

export async function searchLogsByErrorId(
  errorId: string
): Promise<LogsResponse> {
  return await invoke<LogsResponse>("api_logs_search_by_error_id", { errorId });
}

export async function getLogStats(): Promise<LogStatsResponse> {
  return await invoke<LogStatsResponse>("api_logs_get_stats");
}

export async function clearOldLogs(daysToKeep?: number): Promise<string> {
  return await invoke<string>("api_logs_clear_old", { daysToKeep });
}

// Financial Types
export interface TransactionDto {
  id: number;
  transaction_type: string;
  amount: number;
  transaction_date: string;
  description: string;
  member_id?: number | null;
  service_id?: number | null;
  payment_method_id?: number | null;
  income_category_id?: number | null;
  payment_status: string;
  subscription_period_start?: string | null;
  subscription_period_end?: string | null;
  expense_category_id?: number | null;
  vendor?: string | null;
  receipt_url?: string | null;
  notes?: string | null;
  reference_transaction_id?: number | null;
  original_amount?: number | null;
  discount_amount?: number | null;
  discount_id?: number | null;
  discount_code?: string | null;
  additional_service_id?: number | null;
  usage_service_id?: number | null;
  /** The group this payment was taken for. A group paid in one sum has no member. */
  member_group_id?: number | null;
  created_at: string;
  updated_at: string;
  // Joined fields
  member_name?: string | null;
  group_name?: string | null;
  service_name?: string | null;
  payment_method_name?: string | null;
  income_category_name?: string | null;
  expense_category_name?: string | null;
}

export interface PaymentMethodDto {
  id: number;
  name: string;
  description?: string | null;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface IncomeCategoryDto {
  id: number;
  name: string;
  description?: string | null;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface ExpenseCategoryDto {
  id: number;
  name: string;
  description?: string | null;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface RevenueSummaryDto {
  total_revenue: number;
  revenue_by_service: ServiceRevenue[];
  payment_method_breakdown: PaymentMethodBreakdown[];
}

export interface ServiceRevenue {
  service_name: string;
  revenue: number;
}

export interface PaymentMethodBreakdown {
  method_name: string;
  count: number;
  total: number;
}

export interface PaymentStatusDto {
  expected_amount: number;
  paid_amount: number;
  status: string;
}

export interface CreateTransactionInput {
  transaction_type: string;
  amount: number;
  transaction_date: string;
  description: string;
  member_id?: number | null;
  service_id?: number | null;
  payment_method_id?: number | null;
  income_category_id?: number | null;
  payment_status?: string | null;
  subscription_period_start?: string | null;
  subscription_period_end?: string | null;
  expense_category_id?: number | null;
  vendor?: string | null;
  receipt_url?: string | null;
  notes?: string | null;
  reference_transaction_id?: number | null;
  original_amount?: number | null;
  discount_amount?: number | null;
  discount_id?: number | null;
  discount_code?: string | null;
  additional_service_id?: number | null;
  usage_service_id?: number | null;
}

export interface UpdateTransactionInput {
  transaction_type?: string | null;
  amount?: number | null;
  transaction_date?: string | null;
  description?: string | null;
  member_id?: number | null;
  service_id?: number | null;
  payment_method_id?: number | null;
  income_category_id?: number | null;
  payment_status?: string | null;
  subscription_period_start?: string | null;
  subscription_period_end?: string | null;
  expense_category_id?: number | null;
  vendor?: string | null;
  receipt_url?: string | null;
  notes?: string | null;
  reference_transaction_id?: number | null;
}

export interface TransactionListParams {
  transaction_type?: string | null;
  start_date?: string | null;
  end_date?: string | null;
  member_id?: number | null;
  service_id?: number | null;
  payment_method_id?: number | null;
  income_category_id?: number | null;
  expense_category_id?: number | null;
  sort_by?: string | null;
  sort_order?: string | null;
  limit?: number | null;
  offset?: number | null;
}

export interface CreatePaymentMethodInput {
  name: string;
  description?: string | null;
}

export interface UpdatePaymentMethodInput {
  name?: string | null;
  description?: string | null;
  is_active?: boolean | null;
}

export interface CreateIncomeCategoryInput {
  name: string;
  description?: string | null;
}

export interface UpdateIncomeCategoryInput {
  name?: string | null;
  description?: string | null;
  is_active?: boolean | null;
}

export interface CreateExpenseCategoryInput {
  name: string;
  description?: string | null;
}

export interface UpdateExpenseCategoryInput {
  name?: string | null;
  description?: string | null;
  is_active?: boolean | null;
}

// Financial API Functions
export async function transactionCreate(
  input: CreateTransactionInput
): Promise<TransactionDto> {
  return await invoke<TransactionDto>("api_transaction_create", { input });
}

export async function transactionGet(id: number): Promise<TransactionDto> {
  return await invoke<TransactionDto>("api_transaction_get", { id });
}

/** What clearing the finance records would remove. Admin only. */
export interface FinanceResetSummary {
  count: number;
  income_count: number;
  expense_count: number;
  reversal_count: number;
  income_total: number;
  expense_total: number;
  first_date: string | null;
  last_date: string | null;
  max_id: number | null;
}

export async function financeResetSummary(): Promise<FinanceResetSummary> {
  return await invoke<FinanceResetSummary>("api_finance_reset_summary");
}

/** Checks the signed-in admin's own PIN without signing them out on a mistake. */
export async function financeResetVerifyPin(pin: string): Promise<void> {
  return await invoke<void>("api_finance_reset_verify_pin", { pin });
}

/** Every finance record, oldest first, for the export before a reset. */
export async function financeExportAll(): Promise<TransactionDto[]> {
  return await invoke<TransactionDto[]>("api_finance_export_all");
}

/** Deletes finance records up to the last exported id. Returns how many went. */
export async function financeReset(pin: string, upToId: number): Promise<number> {
  return await invoke<number>("api_finance_reset", { pin, upToId });
}

/** Where the finance records on file begin, and when older ones were last cleared. */
export interface FinanceDataSince {
  first_date: string | null;
  cleared_at: string | null;
}

export async function financeDataSince(): Promise<FinanceDataSince> {
  return await invoke<FinanceDataSince>("api_finance_data_since");
}

/** The start-up check that the computer's date looks right. */
export interface ClockCheck {
  status: "ok" | "behind" | "ahead" | "disabled";
  now: string;
  last_trusted_at: string | null;
  enabled: boolean;
}

export async function clockCheck(): Promise<ClockCheck> {
  return await invoke<ClockCheck>("api_clock_check");
}

/** Moves the trusted time up to now; does nothing while the date looks wrong. */
export async function clockTrustNow(): Promise<void> {
  return await invoke<void>("api_clock_trust_now");
}

/** Records that the date warning was seen and the desk carried on. */
export async function clockWarningIgnored(): Promise<void> {
  return await invoke<void>("api_clock_warning_ignored");
}

/** Says the date is right after all; resets the reference to now. */
export async function clockConfirmCorrect(): Promise<void> {
  return await invoke<void>("api_clock_confirm_correct");
}

/** Opens Windows' Date & time settings. */
export async function clockOpenSettings(): Promise<void> {
  return await invoke<void>("api_clock_open_settings");
}

/** Switches the start-up date warning on or off. Admins only. */
export async function clockCheckSetEnabled(enabled: boolean): Promise<void> {
  return await invoke<void>("api_clock_check_set_enabled", { enabled });
}

/** Refunds recorded against one income (negative returns) or expense (positive returns). */
export async function transactionReturns(id: number): Promise<TransactionDto[]> {
  return await invoke<TransactionDto[]>("api_transaction_returns", { id });
}

/** Whether a reversal can be undone, and the record that undid it if it was. */
export interface ReversalUndoDto {
  can_undo: boolean;
  why_not: string | null;
  undone_by: TransactionDto | null;
}

export async function transactionReversalUndoState(id: number): Promise<ReversalUndoDto> {
  return await invoke<ReversalUndoDto>("api_transaction_reversal_undo_state", { id });
}

/** Undoes a reversal recorded by mistake: books the amount again, erasing nothing. */
export async function transactionUndoReversal(id: number, reason: string): Promise<TransactionDto> {
  return await invoke<TransactionDto>("api_transaction_undo_reversal", { id, reason });
}

/** A note on a transaction. Permanent: notes can be added but never edited or deleted. */
export interface TransactionNoteDto {
  id: number;
  transaction_id: number;
  body: string;
  author_name: string;
  author_role: string | null;
  /** "YYYY-MM-DD HH:MM:SS", UTC. */
  created_at: string;
}

export async function transactionNotes(transactionId: number): Promise<TransactionNoteDto[]> {
  return await invoke<TransactionNoteDto[]>("api_transaction_notes", { transactionId });
}

/** Note counts by transaction id; transactions without notes are left out. */
export async function transactionNoteCounts(transactionIds: number[]): Promise<Record<number, number>> {
  return await invoke<Record<number, number>>("api_transaction_note_counts", { transactionIds });
}

export async function transactionNoteAdd(transactionId: number, body: string): Promise<TransactionNoteDto> {
  return await invoke<TransactionNoteDto>("api_transaction_note_add", { transactionId, body });
}

/** Records matching the filters, grouped and counted for the finance cards. No limit. */
export interface TransactionSummaryGroup {
  transaction_type: string;
  amount: number;
  service_id: number | null;
  additional_service_id: number | null;
  usage_service_id: number | null;
  /** Books a reversed amount again; the original already had its cuts taken. */
  undoes_reversal: boolean;
  count: number;
}

/** The date finances are counted from (YYYY-MM-DD), or null when everything counts. */
export async function financeStartDateGet(): Promise<string | null> {
  return await invoke<string | null>("api_finance_start_date_get");
}

/** Sets (YYYY-MM-DD) or clears (null) the finance start date. Managers only. */
export async function financeStartDateSet(date: string | null): Promise<string | null> {
  return await invoke<string | null>("api_finance_start_date_set", { date });
}

export async function transactionSummary(params?: TransactionListParams): Promise<TransactionSummaryGroup[]> {
  return await invoke<TransactionSummaryGroup[]>("api_transaction_summary", { params });
}

export async function transactionList(
  params?: TransactionListParams
): Promise<TransactionDto[]> {
  return await invoke<TransactionDto[]>("api_transaction_list", { params });
}

export async function transactionUpdate(
  id: number,
  input: UpdateTransactionInput
): Promise<TransactionDto> {
  return await invoke<TransactionDto>("api_transaction_update", { id, input });
}

/** Puts right a record's payment method, category, description or vendor; never its
 * amount or date. The reason is kept on the record as a note. */
export interface CorrectDetailsInput {
  payment_method_id?: number | null;
  income_category_id?: number | null;
  expense_category_id?: number | null;
  description?: string | null;
  vendor?: string | null;
  reason: string;
}

export async function transactionCorrectDetails(id: number, input: CorrectDetailsInput): Promise<TransactionDto> {
  return await invoke<TransactionDto>("api_transaction_correct_details", { id, input });
}

export async function transactionDelete(id: number): Promise<void> {
  return await invoke<void>("api_transaction_delete", { id });
}

// Payment Methods API
export async function paymentMethodList(
  includeInactive?: boolean
): Promise<PaymentMethodDto[]> {
  return await invoke<PaymentMethodDto[]>("api_payment_method_list", {
    includeInactive,
  });
}

export async function paymentMethodCreate(
  input: CreatePaymentMethodInput
): Promise<PaymentMethodDto> {
  return await invoke<PaymentMethodDto>("api_payment_method_create", { input });
}

export async function paymentMethodUpdate(
  id: number,
  input: UpdatePaymentMethodInput
): Promise<PaymentMethodDto> {
  return await invoke<PaymentMethodDto>("api_payment_method_update", {
    id,
    input,
  });
}

export async function paymentMethodDelete(id: number): Promise<void> {
  return await invoke<void>("api_payment_method_delete", { id });
}

// Income Categories API
export async function incomeCategoryList(
  includeInactive?: boolean
): Promise<IncomeCategoryDto[]> {
  return await invoke<IncomeCategoryDto[]>("api_income_category_list", {
    includeInactive,
  });
}

export async function incomeCategoryCreate(
  input: CreateIncomeCategoryInput
): Promise<IncomeCategoryDto> {
  return await invoke<IncomeCategoryDto>("api_income_category_create", {
    input,
  });
}

export async function incomeCategoryUpdate(
  id: number,
  input: UpdateIncomeCategoryInput
): Promise<IncomeCategoryDto> {
  return await invoke<IncomeCategoryDto>("api_income_category_update", {
    id,
    input,
  });
}

export async function incomeCategoryDelete(id: number): Promise<void> {
  return await invoke<void>("api_income_category_delete", { id });
}

// Expense Categories API
export async function expenseCategoryList(
  includeInactive?: boolean
): Promise<ExpenseCategoryDto[]> {
  return await invoke<ExpenseCategoryDto[]>("api_expense_category_list", {
    includeInactive,
  });
}

export async function expenseCategoryCreate(
  input: CreateExpenseCategoryInput
): Promise<ExpenseCategoryDto> {
  return await invoke<ExpenseCategoryDto>("api_expense_category_create", {
    input,
  });
}

export async function expenseCategoryUpdate(
  id: number,
  input: UpdateExpenseCategoryInput
): Promise<ExpenseCategoryDto> {
  return await invoke<ExpenseCategoryDto>("api_expense_category_update", {
    id,
    input,
  });
}

export async function expenseCategoryDelete(id: number): Promise<void> {
  return await invoke<void>("api_expense_category_delete", { id });
}

// Health Metrics Types
export interface HealthMetricHistoryDto {
  id: number;
  member_id: number;
  measured_at: string;
  weight?: number | null;
  bmi?: number | null;
  body_fat_percent?: number | null;
  heart_rate?: number | null;
  muscle_mass?: number | null;
  lean_body_mass?: number | null;
  bone_mass?: number | null;
  skeletal_muscle_mass?: number | null;
  visceral_fat?: number | null;
  subcutaneous_fat_percent?: number | null;
  protein_percent?: number | null;
  bmr?: number | null;
  body_age?: number | null;
  body_type?: string | null;
  created_at: string;
}

export interface HealthMetricWithStatusDto {
  metric: HealthMetricHistoryDto;
  statuses: Record<string, string>; // metric_name -> status
}

export interface HealthMetricStandardDto {
  id: number;
  metric_name: string;
  age_min?: number | null;
  age_max?: number | null;
  gender?: string | null;
  low_max?: number | null;
  standard_min?: number | null;
  standard_max?: number | null;
  high_min?: number | null;
  excellent_min?: number | null;
  created_at: string;
  updated_at: string;
}

export interface CreateHealthMetricInput {
  member_id: number;
  measured_at?: string | null;
  weight?: number | null;
  bmi?: number | null;
  body_fat_percent?: number | null;
  heart_rate?: number | null;
  muscle_mass?: number | null;
  lean_body_mass?: number | null;
  bone_mass?: number | null;
  skeletal_muscle_mass?: number | null;
  visceral_fat?: number | null;
  subcutaneous_fat_percent?: number | null;
  protein_percent?: number | null;
  bmr?: number | null;
  body_age?: number | null;
  body_type?: string | null;
}

export interface UpdateHealthMetricStandardInput {
  age_min?: number | null;
  age_max?: number | null;
  gender?: string | null;
  low_max?: number | null;
  standard_min?: number | null;
  standard_max?: number | null;
  high_min?: number | null;
  excellent_min?: number | null;
}

export interface GetHealthMetricHistoryParams {
  member_id: number;
  limit?: number | null;
  offset?: number | null;
}

// Health Metrics API Functions
export async function healthMetricCreate(
  input: CreateHealthMetricInput
): Promise<HealthMetricHistoryDto> {
  return await invoke<HealthMetricHistoryDto>("api_health_metric_create", { input });
}

export async function healthMetricGetHistory(
  params: GetHealthMetricHistoryParams
): Promise<HealthMetricHistoryDto[]> {
  return await invoke<HealthMetricHistoryDto[]>("api_health_metric_get_history", { params });
}

export async function healthMetricGetLatest(
  memberId: number
): Promise<HealthMetricWithStatusDto | null> {
  return await invoke<HealthMetricWithStatusDto | null>("api_health_metric_get_latest", {
    memberId,
  });
}

export async function healthMetricStandardList(): Promise<HealthMetricStandardDto[]> {
  return await invoke<HealthMetricStandardDto[]>("api_health_metric_standard_list");
}

export async function healthMetricStandardCreate(
  metric_name: string,
  input: UpdateHealthMetricStandardInput
): Promise<HealthMetricStandardDto> {
  return await invoke<HealthMetricStandardDto>("api_health_metric_standard_create", {
    params: {
      metric_name,
      input,
    },
  });
}

export async function healthMetricStandardUpdate(
  id: number,
  input: UpdateHealthMetricStandardInput
): Promise<HealthMetricStandardDto> {
  return await invoke<HealthMetricStandardDto>("api_health_metric_standard_update", {
    id,
    input,
  });
}

export async function healthMetricShouldRemind(
  member_id: number,
  reminder_type: string
): Promise<boolean> {
  return await invoke<boolean>("api_health_metric_should_remind", {
    member_id,
    reminder_type,
  });
}

export async function healthMetricMembersDueForReminder(
  reminder_type: string
): Promise<number[]> {
  return await invoke<number[]>("api_health_metric_members_due_for_reminder", {
    reminder_type,
  });
}

// Financial Summaries API
export async function financialRevenueSummary(
  startDate: string,
  endDate: string
): Promise<RevenueSummaryDto> {
  return await invoke<RevenueSummaryDto>("api_financial_revenue_summary", {
    startDate,
    endDate,
  });
}

export async function financialPaymentStatus(
  memberId: number,
  subscriptionStart: string,
  subscriptionEnd: string
): Promise<PaymentStatusDto> {
  return await invoke<PaymentStatusDto>("api_financial_payment_status", {
    memberId,
    subscriptionStart,
    subscriptionEnd,
  });
}

// Sync API
export interface SyncConfig {
  enabled: boolean;
  api_url: string;
  api_key: string;
}

export interface SyncResult {
  success: boolean;
  members_synced: number;
  attendance_synced: number;
  transactions_synced: number;
  services_synced: number;
  health_metrics_synced: number;
  staff_synced: number;
  staff_attendance_synced: number;
  errors: string[];
  timestamp: string;
}

export interface SyncStatus {
  last_successful_sync: string | null;
  last_attempted_sync: string | null;
  sync_in_progress: boolean;
  last_error: string | null;
}

export interface SyncConnectionTestResult {
  success: boolean;
  message: string;
  timestamp: string;
}

export async function syncConfigGet(): Promise<SyncConfig> {
  return await invoke<SyncConfig>("api_sync_config_get");
}

export async function syncConfigUpdate(
  enabled: boolean,
  apiUrl?: string,
  apiKey?: string
): Promise<void> {
  return await invoke<void>("api_sync_config_update", {
    enabled,
    // Tauri command args are camelCased on the JS side.
    apiUrl,
    apiKey,
  });
}

// --- Access-control device (ZKTeco terminal) ---

export type DeviceKind = "senseface7a" | "zk9500" | "dsf881";
export type DeviceTransport = "push" | "pull";

export interface DeviceConfig {
  id: number;
  name: string;
  kind: DeviceKind;
  enabled: boolean;
  transport: DeviceTransport;
  ip_address: string;
  port: number;
  serial_number: string;
  comm_key: string;
  push_server_port: number;
  unlock_duration_ms: number;
  last_seen_at: string | null;
  last_error: string | null;
  sync_paused: boolean;
  /** Heard from recently enough to count as connected; the window is set by the backend. */
  connected: boolean;
}

export interface DeviceConnectionTestResult {
  ok: boolean;
  reachable: boolean;
  latency_ms: number | null;
  last_seen_at: string | null;
  message: string;
}

export async function deviceConfigGet(): Promise<DeviceConfig> {
  return await invoke<DeviceConfig>("api_device_config_get");
}

export async function deviceConfigUpdate(input: {
  name: string;
  kind: DeviceKind;
  enabled: boolean;
  transport: DeviceTransport;
  ipAddress?: string;
  port?: number;
  serialNumber?: string;
  commKey?: string;
  pushServerPort?: number;
  unlockDurationMs?: number;
}): Promise<DeviceConfig> {
  // Tauri command args are camelCased on the JS side.
  return await invoke<DeviceConfig>("api_device_config_update", {
    name: input.name,
    kind: input.kind,
    enabled: input.enabled,
    transport: input.transport,
    ipAddress: input.ipAddress,
    port: input.port,
    serialNumber: input.serialNumber,
    commKey: input.commKey,
    pushServerPort: input.pushServerPort,
    unlockDurationMs: input.unlockDurationMs,
  });
}

export interface DeviceLogEntry {
  at: string;
  level: "info" | "warn" | "error";
  message: string;
}

/** Recent device activity, newest first. */
export async function deviceActivityLog(limit?: number): Promise<DeviceLogEntry[]> {
  return await invoke<DeviceLogEntry[]>("api_device_activity_log", { limit });
}

/** Starts a raw TCP capture on a spare port to see exactly what the device sends. */
export async function deviceRawCaptureStart(port?: number): Promise<boolean> {
  return await invoke<boolean>("api_device_raw_capture_start", { port });
}

export async function deviceRawCaptureStop(): Promise<boolean> {
  return await invoke<boolean>("api_device_raw_capture_stop");
}

export async function deviceRawCaptureRunning(): Promise<boolean> {
  return await invoke<boolean>("api_device_raw_capture_running");
}

/** This PC's LAN address, to type into the terminal's cloud-server setting. */
export async function deviceHostIp(): Promise<string | null> {
  return await invoke<string | null>("api_device_host_ip");
}

/** The port the PUSH listener bound, or null if it never started. */
export async function deviceListenerPort(): Promise<number | null> {
  return await invoke<number | null>("api_device_listener_port");
}

export async function deviceTestConnection(): Promise<DeviceConnectionTestResult> {
  return await invoke<DeviceConnectionTestResult>("api_device_test_connection");
}

// --- DS-F881 terminals (several per gym, app dials each one) ---

export interface Dsf881Terminal {
  id: number;
  name: string;
  ip_address: string;
  port: number;
  /** A password is stored. The password itself is never sent to the UI. */
  has_password: boolean;
  serial_number: string;
  is_primary: boolean;
  last_seen_at: string | null;
  last_error: string | null;
  /** Offered first for enrolment on the member screen. */
  is_enroll_default: boolean;
  connected: boolean;
  /** Changes waiting to be written to this terminal. */
  pending: number;
  /** People automatic retrying gave up on for this terminal. */
  blocked: number;
}

export interface Dsf881TestResult {
  ok: boolean;
  serial_number: string | null;
  latency_ms: number | null;
  message: string;
}

export async function dsf881TerminalsList(): Promise<Dsf881Terminal[]> {
  return await invoke<Dsf881Terminal[]>("api_dsf881_terminals_list");
}

/** Adds a terminal when `id` is omitted. A blank password keeps the stored one. */
export async function dsf881TerminalSave(input: {
  id?: number;
  name: string;
  ipAddress: string;
  port?: number;
  password?: string;
}): Promise<Dsf881Terminal> {
  return await invoke<Dsf881Terminal>("api_dsf881_terminal_save", {
    id: input.id ?? null,
    name: input.name,
    ipAddress: input.ipAddress,
    port: input.port ?? null,
    password: input.password ?? null,
  });
}

export async function dsf881TerminalRemove(id: number): Promise<void> {
  await invoke<void>("api_dsf881_terminal_remove", { id });
}

export async function dsf881TerminalTest(id: number): Promise<Dsf881TestResult> {
  return await invoke<Dsf881TestResult>("api_dsf881_terminal_test", { id });
}

export async function dsf881SetEnrollDefault(id: number): Promise<void> {
  await invoke<void>("api_dsf881_set_enroll_default", { id });
}

/** Queues everyone onto one terminal. Returns how many people were queued. */
export async function dsf881LoadTerminal(id: number): Promise<number> {
  return await invoke<number>("api_dsf881_load_terminal", { id });
}

/** Opens one terminal's door, or the default terminal's. Returns the terminal name. */
export async function dsf881Unlock(terminalId?: number): Promise<string> {
  return await invoke<string>("api_dsf881_unlock", { terminalId: terminalId ?? null });
}

export interface Dsf881TerminalCredential {
  method: AccessMethodKind;
  finger_index: number;
  /** "enrolled" = on this terminal; "pending" = waiting to be written. */
  state: string;
}

export interface Dsf881SubjectTerminal {
  terminal_id: number;
  name: string;
  connected: boolean;
  is_enroll_default: boolean;
  on_terminal: boolean;
  pending: boolean;
  last_pushed_at: string | null;
  last_error: string | null;
  blocked: boolean;
  credentials: Dsf881TerminalCredential[];
}

export interface Dsf881SubjectMethod {
  method: AccessMethodKind;
  finger_index: number;
  /** Card number. A PIN is never sent back. */
  value: string | null;
  on_terminals: number;
  pending_terminals: number;
}

export interface Dsf881SubjectAccess {
  device_pin: string;
  terminal_count: number;
  /** Unix seconds written to the terminals. */
  expiration: number | null;
  enabled: boolean;
  reason: string;
  methods: Dsf881SubjectMethod[];
  terminals: Dsf881SubjectTerminal[];
}

export async function dsf881SubjectAccess(
  subjectType: DeviceSubjectType,
  subjectId: number
): Promise<Dsf881SubjectAccess> {
  return await invoke<Dsf881SubjectAccess>("api_dsf881_subject_access", { subjectType, subjectId });
}

export interface Dsf881SubjectPhoto {
  mime: string;
  /** Base64 of the image. */
  data: string;
  terminal_id: number;
}

/** The photo a DS-F881 terminal holds of this person, or null. Read live from the terminals. */
export async function dsf881SubjectPhoto(
  subjectType: DeviceSubjectType,
  subjectId: number
): Promise<Dsf881SubjectPhoto | null> {
  return await invoke<Dsf881SubjectPhoto | null>("api_dsf881_subject_photo", { subjectType, subjectId });
}

export interface Dsf881EnrollOutcome {
  ok: boolean;
  device_pin: string;
  message: string;
  copied_to: number;
  /** The terminal the capture ran on. */
  terminal_id: number;
  /** When the face or finger already belongs to another terminal user: their ID. */
  duplicate_pin: string | null;
  /** That user is linked to nobody in the app, so it may be removed to free the face. */
  duplicate_removable: boolean;
}

/** Captures at a terminal and waits for the person to present (up to ~90 s). */
export async function dsf881Enroll(input: {
  subjectType: DeviceSubjectType;
  subjectId: number;
  terminalId?: number;
  method: "face" | "finger";
  fingerIndex?: number;
}): Promise<Dsf881EnrollOutcome> {
  return await invoke<Dsf881EnrollOutcome>("api_dsf881_enroll", {
    subjectType: input.subjectType,
    subjectId: input.subjectId,
    terminalId: input.terminalId ?? null,
    method: input.method,
    fingerIndex: input.fingerIndex ?? null,
  });
}

export async function dsf881SetValue(
  subjectType: DeviceSubjectType,
  subjectId: number,
  method: "card" | "password",
  value: string
): Promise<string> {
  return await invoke<string>("api_dsf881_set_value", { subjectType, subjectId, method, value });
}

export async function dsf881RemoveCredential(
  subjectType: DeviceSubjectType,
  subjectId: number,
  method: AccessMethodKind,
  fingerIndex: number
): Promise<boolean> {
  return await invoke<boolean>("api_dsf881_remove_credential", { subjectType, subjectId, method, fingerIndex });
}

/** Re-sends a person to every terminal now, clearing stopped retries. */
export async function dsf881ResyncSubject(subjectType: DeviceSubjectType | "day_pass", subjectId: number): Promise<void> {
  await invoke<void>("api_dsf881_resync_subject", { subjectType, subjectId });
}

export interface Dsf881AuditRow {
  /** 'other': a user the app never created (added on the terminal itself, a test, ...). */
  kind: "missing" | "different" | "not_in_app" | "other";
  device_pin: string;
  /** 'day_pass': a walk-in let in on a day pass (the id is the drop-in). */
  subject_type: DeviceSubjectType | "day_pass" | null;
  subject_id: number | null;
  name: string;
  details: string[];
}

export interface Dsf881AuditResult {
  terminal_id: number;
  terminal_name: string;
  checked_at: string;
  expected: number;
  matching: number;
  other_users: number;
  rows: Dsf881AuditRow[];
}

export async function dsf881Audit(terminalId: number): Promise<Dsf881AuditResult> {
  return await invoke<Dsf881AuditResult>("api_dsf881_audit", { terminalId });
}

export async function dsf881RemoveUnlinked(terminalId: number, devicePin: string): Promise<void> {
  await invoke<void>("api_dsf881_remove_unlinked", { terminalId, devicePin });
}

/** Removes from one terminal a user nobody in the app is linked to, including users
 * added on the terminal itself. Managers only; logged. */
export async function dsf881RemoveStray(terminalId: number, devicePin: string, name?: string | null): Promise<void> {
  await invoke<void>("api_dsf881_remove_stray", { terminalId, devicePin, name: name ?? null });
}

/** A removal from a terminal that has not happened yet (terminal offline, or it failed). */
export interface Dsf881PendingRemoval {
  terminal_id: number;
  terminal_name: string;
  device_pin: string;
  subject_type: DeviceSubjectType | "day_pass" | null;
  subject_id: number | null;
  name: string | null;
  state: "queued" | "sent" | "failed";
  attempts: number;
  last_error: string | null;
  queued_at: string;
}

/** How day passes open the door: hours after purchase, and PIN digits (4 or 6). */
export interface DayPassSettings {
  hours: number;
  pin_length: number;
}

export async function dayPassSettingsGet(): Promise<DayPassSettings> {
  return await invoke<DayPassSettings>("api_day_pass_settings_get");
}

export async function dayPassSettingsSet(hours: number, pinLength: number): Promise<DayPassSettings> {
  return await invoke<DayPassSettings>("api_day_pass_settings_set", { hours, pinLength });
}

export async function dsf881PendingRemovals(): Promise<Dsf881PendingRemoval[]> {
  return await invoke<Dsf881PendingRemoval[]>("api_dsf881_pending_removals");
}

/** "day_pass": a visitor let in on a drop-in; the id is that drop-in (service_usage). */
export type DeviceSubjectType = "member" | "staff" | "day_pass";
export type DeviceModality = "face" | "finger";

export interface DeviceReconcileResult {
  members_queued: number;
  staff_queued: number;
  errors: string[];
}

export interface DoorEventDto {
  id: number;
  action: string;
  actor_user_id: number | null;
  actor_username: string | null;
  subject_type: string | null;
  subject_id: number | null;
  reason: string | null;
  result: string;
  detail: string | null;
  created_at: string;
}

/**
 * Puts the terminal into enrollment mode for one subject and returns the device
 * PIN they were assigned. The member then presents their face at the terminal.
 */
export async function deviceEnrollRequest(
  subjectType: DeviceSubjectType,
  subjectId: number,
  modality: DeviceModality = "face"
): Promise<string> {
  return await invoke<string>("api_device_enroll_request", {
    subjectType,
    subjectId,
    modality,
  });
}

export async function deviceSyncSubject(
  subjectType: DeviceSubjectType,
  subjectId: number
): Promise<boolean> {
  return await invoke<boolean>("api_device_sync_subject", { subjectType, subjectId });
}

/** Asks the terminal to report what it holds. Changes nothing on the terminal. */
export async function deviceReadRoster(): Promise<boolean> {
  return await invoke<boolean>("api_device_read_roster");
}

export async function deviceReconcile(): Promise<DeviceReconcileResult> {
  return await invoke<DeviceReconcileResult>("api_device_reconcile");
}

/** Opens the gate. Attributed to the signed-in user in the door audit log. */
export async function deviceUnlockDoor(): Promise<boolean> {
  return await invoke<boolean>("api_device_unlock_door");
}

export async function deviceDoorLog(limit?: number): Promise<DoorEventDto[]> {
  return await invoke<DoorEventDto[]>("api_device_door_log", { limit });
}

// --- Access methods (multi-credential) ---

export type AccessMethodKind = "face" | "finger" | "card" | "password";

export interface AccessMethodRequest {
  method: AccessMethodKind;
  /** Finger index 0-9, so a member can register more than one finger. */
  finger_index?: number;
  /** Card number or PIN. Required for those methods, ignored for biometrics. */
  value?: string;
}

export interface EnrollmentPlan {
  device_pin: string;
  /** Methods the member must present at the terminal, in the order they'll be asked. */
  terminal_steps: string[];
  /** Methods granted instantly by pushing a value — no terminal visit. */
  pushed: string[];
  /**
   * False when the terminal is not switched on. The choice is stored either way and
   * applied once the terminal is enabled, but nobody should be sent to stand at it yet.
   */
  terminal_enabled: boolean;
}

export interface DeviceCredentialDto {
  id: number;
  method: AccessMethodKind;
  finger_index: number;
  state: "pending" | "enrolled" | "failed";
  value: string | null;
  has_value: boolean;
  enrolled_at: string | null;
  device_pin: string;
}

export interface DeviceDriftDto {
  id: number;
  kind: "unknown_on_device" | "missing_on_device" | "state_mismatch";
  device_pin: string | null;
  subject_type: string | null;
  subject_id: number | null;
  detail: string | null;
  detected_at: string;
}

export async function deviceGrantAccessMethods(
  subjectType: DeviceSubjectType,
  subjectId: number,
  methods: AccessMethodRequest[]
): Promise<EnrollmentPlan> {
  return await invoke<EnrollmentPlan>("api_device_grant_access_methods", {
    subjectType,
    subjectId,
    methods,
  });
}

export async function deviceListCredentials(
  subjectType: DeviceSubjectType,
  subjectId: number
): Promise<DeviceCredentialDto[]> {
  return await invoke<DeviceCredentialDto[]>("api_device_list_credentials", {
    subjectType,
    subjectId,
  });
}

export async function deviceRemoveCredential(
  subjectType: DeviceSubjectType,
  subjectId: number,
  method: AccessMethodKind,
  fingerIndex?: number
): Promise<boolean> {
  return await invoke<boolean>("api_device_remove_credential", {
    subjectType,
    subjectId,
    method,
    fingerIndex,
  });
}

/** Cancels an enrolment waiting at the terminal. */
export async function deviceCancelEnrollment(
  subjectType: DeviceSubjectType,
  subjectId: number,
  method: AccessMethodKind,
  fingerIndex?: number
): Promise<boolean> {
  return await invoke<boolean>("api_device_cancel_enrollment", {
    subjectType,
    subjectId,
    method,
    fingerIndex,
  });
}

export interface DeviceSubjectSnapshot {
  terminal_name: string;
  device_pin: string;
  /** The device's own values, not what the app intended. */
  device_name: string | null;
  device_start_time: string | null;
  device_end_time: string | null;
  device_disabled: boolean | null;
  device_snapshot_at: string | null;
  expected_valid_to: string | null;
  /** The exact StartTime/EndTime the app last sent, as the device stores them. */
  sent_start_time: string | null;
  sent_end_time: string | null;
  /** The name the app sends, for when the device has not reported one back. */
  sent_name: string | null;
  last_pushed_at: string | null;
  push_failures: number;
  credentials: { method: AccessMethodKind; finger_index: number; state: string }[];
}

/** What the door terminal itself holds for this person. */
export async function deviceSubjectSnapshot(
  subjectType: DeviceSubjectType,
  subjectId: number
): Promise<DeviceSubjectSnapshot | null> {
  return await invoke<DeviceSubjectSnapshot | null>("api_device_subject_snapshot", {
    subjectType,
    subjectId,
  });
}

export async function deviceEnrolledSubjectIds(
  subjectType: DeviceSubjectType
): Promise<number[]> {
  return await invoke<number[]>("api_device_enrolled_subject_ids", { subjectType });
}

/** Registered biometrics for one person; people with neither are left out. */
export interface DeviceBiometricSummary {
  id: number;
  face: boolean;
  /** How many fingerprints are registered. */
  fingers: number;
}

export async function deviceBiometricSummary(
  subjectType: DeviceSubjectType
): Promise<DeviceBiometricSummary[]> {
  return await invoke<DeviceBiometricSummary[]>("api_device_biometric_summary", { subjectType });
}

/** Whole-team staff totals for the summary card, independent of paging and search. */
export interface StaffBiometricCounts {
  total: number;
  /** Staff with a fingerprint stored for the USB reader. */
  usb_enrolled: number;
  /** Staff with a face or fingerprint registered on the terminal. */
  terminal_enrolled: number;
}

export async function staffBiometricCounts(): Promise<StaffBiometricCounts> {
  return await invoke<StaffBiometricCounts>("api_staff_biometric_counts");
}

/** Drops every undelivered command. Use when the terminal is stuck on a backlog. */
export async function deviceClearQueue(): Promise<number> {
  return await invoke<number>("api_device_clear_queue");
}

export interface DeviceBlockedSubjectDto {
  subject_type: string;
  subject_id: number;
  device_pin: string;
  failures: number;
  last_error: string | null;
}

/** Halts or resumes outbound roster commands. Inbound scans keep working. */
export async function deviceSetSyncPaused(paused: boolean): Promise<boolean> {
  return await invoke<boolean>("api_device_set_sync_paused", { paused });
}

/** Subjects automatic retrying has given up on. */
export async function deviceBlockedSubjects(): Promise<DeviceBlockedSubjectDto[]> {
  return await invoke<DeviceBlockedSubjectDto[]>("api_device_blocked_subjects");
}

/** Clears the breaker for one subject and pushes it again. */
export async function deviceRetrySubject(
  subjectType: DeviceSubjectType,
  subjectId: number
): Promise<boolean> {
  return await invoke<boolean>("api_device_retry_subject", { subjectType, subjectId });
}

export async function deviceDriftList(): Promise<DeviceDriftDto[]> {
  return await invoke<DeviceDriftDto[]>("api_device_drift_list");
}

export async function deviceDriftDismiss(id: number): Promise<boolean> {
  return await invoke<boolean>("api_device_drift_dismiss", { id });
}

export async function syncTrigger(): Promise<SyncResult> {
  return await invoke<SyncResult>("api_sync_trigger");
}

/** Queues all data to be sent to the website again (for a new or emptied website). */
export async function syncResendAll(): Promise<void> {
  await invoke("api_sync_resend_all");
}

export async function syncTestConnection(): Promise<SyncConnectionTestResult> {
  return await invoke<SyncConnectionTestResult>("api_sync_test_connection");
}

export async function syncStatus(): Promise<SyncStatus> {
  return await invoke<SyncStatus>("api_sync_status");
}

// SMS (through SMS Ethiopia)
export interface SmsConfigDto {
  reminder_days: number[];
  /** Automatic renewal reminders */
  auto_send_enabled: boolean;
  has_token: boolean;
  renewal_template: string | null;
  registration_template: string | null;
  renewal_thank_you_template: string | null;
  measurement_progress_template: string | null;
  /** Welcome SMS box starts ticked when registering a member; hidden when off */
  welcome_enabled: boolean;
  /** Thank-you SMS box starts ticked on renewals and payments; hidden when off */
  thank_you_enabled: boolean;
  /** Progress SMS box starts ticked when saving a measurement; hidden when off */
  progress_enabled: boolean;
  renewal_last_run: string | null;
}

export async function smsConfigGet(): Promise<SmsConfigDto> {
  return await invoke<SmsConfigDto>("api_sms_config_get");
}

export async function smsConfigUpdate(options: {
  /** Only sent when changing the API key */
  token?: string;
  auto_send_enabled: boolean;
  reminder_days: number[];
  renewal_template?: string | null;
  registration_template?: string | null;
  renewal_thank_you_template?: string | null;
  measurement_progress_template?: string | null;
  welcome_enabled: boolean;
  thank_you_enabled: boolean;
  progress_enabled: boolean;
}): Promise<void> {
  return await invoke<void>("api_sms_config_update", {
    payload: {
      token: options.token,
      autoSendEnabled: options.auto_send_enabled,
      reminderDays: options.reminder_days,
      renewalTemplate: options.renewal_template ?? undefined,
      registrationTemplate: options.registration_template ?? undefined,
      renewalThankYouTemplate: options.renewal_thank_you_template ?? undefined,
      measurementProgressTemplate: options.measurement_progress_template ?? undefined,
      welcomeEnabled: options.welcome_enabled,
      thankYouEnabled: options.thank_you_enabled,
      progressEnabled: options.progress_enabled,
    },
  });
}

export async function smsSendSingle(
  phone: string,
  message: string,
  memberId?: number
): Promise<{ id: number; status: string; message_id: string | null }> {
  return await invoke("api_sms_send_single", { phone, message, member_id: memberId });
}

/** How a batch went; failed messages and their reasons are in the history. */
export interface SmsBatchResult {
  sent: number;
  failed: number;
  first_error: string | null;
}

export async function smsSendBulk(phones: string[], message: string): Promise<SmsBatchResult> {
  return await invoke<SmsBatchResult>("api_sms_send_bulk", { phones, message });
}

export async function smsSendPersonalized(
  recipients: Array<{ phone: string; message: string; member_id?: number }>
): Promise<SmsBatchResult> {
  return await invoke<SmsBatchResult>("api_sms_send_personalized", { recipients });
}

export interface SmsHistoryItem {
  id: number;
  phone_number: string;
  message: string;
  status: string;
  sent_at: string | null;
  member_id: number | null;
  /** Set when it went to a prospect */
  potential_customer_id?: number | null;
  created_at: string;
  /** Why a failed message failed */
  error_message: string | null;
}

/** Looks up the delivery of recent unsettled messages now; returns how many changed. */
export async function smsRefreshStatuses(): Promise<number> {
  return await invoke<number>("api_sms_refresh_statuses");
}

export async function smsHistory(
  days?: number,
  limit?: number,
  offset?: number
): Promise<{ items: SmsHistoryItem[]; total: number }> {
  const result = await invoke<[SmsHistoryItem[], number]>("api_sms_history", {
    days,
    limit,
    offset,
  });
  if (!Array.isArray(result) || result.length < 2) {
    throw new Error("Invalid SMS history response");
  }
  return { items: result[0] ?? [], total: result[1] ?? 0 };
}

export interface RenewalCandidateDto {
  id: number;
  full_name: string;
  phone_number: string;
  subscription_end_date: string;
  remaining_days: number;
}

export async function smsRenewalCandidates(
  reminderDays?: number[]
): Promise<RenewalCandidateDto[]> {
  return await invoke<RenewalCandidateDto[]>("api_sms_renewal_candidates", {
    // Commands take camelCase arguments; "reminder_days" never arrived, so the preview
    // always used the saved days.
    reminderDays: reminderDays ?? undefined,
  });
}

/** One membership package and the days its renewal reminders go on. */
export interface ServiceReminderDaysDto {
  service_id: number;
  name: string;
  period_days: number;
  status: string;
  /** null: the gym-wide days in Settings → SMS apply. */
  reminder_days: number[] | null;
}

/** Furthest ahead a renewal reminder can go, in days. */
export const MAX_REMINDER_DAYS = 90;

export async function smsServiceReminderDaysList(): Promise<ServiceReminderDaysDto[]> {
  return await invoke<ServiceReminderDaysDto[]>("api_sms_service_reminder_days_list");
}

/** Sets a package's reminder days; null or [] goes back to the gym-wide days. */
export async function smsServiceReminderDaysSet(
  serviceId: number,
  reminderDays: number[] | null
): Promise<ServiceReminderDaysDto> {
  return await invoke<ServiceReminderDaysDto>("api_sms_service_reminder_days_set", {
    serviceId,
    reminderDays: reminderDays && reminderDays.length ? reminderDays : null,
  });
}

export async function smsSendRegistrationWelcome(memberId: number): Promise<{ id: number; status: string; message_id: string | null }> {
  return await invoke("api_sms_send_registration_welcome", { memberId });
}

export async function smsSendRenewalThankYou(memberId: number): Promise<{ id: number; status: string; message_id: string | null }> {
  return await invoke("api_sms_send_renewal_thank_you", { memberId });
}

export async function smsSendMeasurementProgress(memberId: number): Promise<{ id: number; status: string; message_id: string | null }> {
  return await invoke("api_sms_send_measurement_progress", { memberId });
}

export async function smsSendRenewalToMembers(
  memberIds: number[]
): Promise<{ success: number; failed: number }> {
  const [success, failed] = await invoke<[number, number]>("api_sms_send_renewal_to_members", {
    memberIds,
  });
  return { success, failed };
}

// SMS to absent and inactive members
export type OutreachKind = "absent" | "inactive";

export interface OutreachConfig {
  absenceEnabled: boolean;
  absenceDays: number[];
  absenceTemplate: string | null;
  absenceLastRun: string | null;
  inactiveEnabled: boolean;
  inactiveFrequency: "weekly" | "monthly";
  /** At least this many days since the membership ended; null = all inactive members */
  inactiveMinDays: number | null;
  /** At most this many days; null = no upper limit */
  inactiveMaxDays: number | null;
  inactiveTemplate: string | null;
  inactiveLastRun: string | null;
}

export interface OutreachCandidate {
  id: number;
  fullName: string;
  phoneNumber: string;
  serviceName: string | null;
  /** Days since last visit (absent) or since the membership ended (inactive) */
  days: number;
}

export async function smsOutreachConfigGet(): Promise<OutreachConfig> {
  return await invoke<OutreachConfig>("api_sms_outreach_config_get");
}

export async function smsOutreachConfigUpdate(
  input: Omit<OutreachConfig, "absenceLastRun" | "inactiveLastRun">
): Promise<void> {
  await invoke("api_sms_outreach_config_update", { input });
}

export async function smsOutreachCandidates(
  kind: OutreachKind,
  opts: { days?: number[]; minDays?: number | null; maxDays?: number | null }
): Promise<OutreachCandidate[]> {
  return await invoke<OutreachCandidate[]>("api_sms_outreach_candidates", {
    kind,
    days: opts.days,
    minDays: opts.minDays ?? undefined,
    maxDays: opts.maxDays ?? undefined,
  });
}

export async function smsOutreachSend(
  kind: OutreachKind,
  memberIds: number[],
  opts: { days?: number[]; minDays?: number | null; maxDays?: number | null; template?: string | null }
): Promise<{ success: number; failed: number }> {
  const [success, failed] = await invoke<[number, number]>("api_sms_outreach_send", {
    kind,
    memberIds,
    days: opts.days,
    minDays: opts.minDays ?? undefined,
    maxDays: opts.maxDays ?? undefined,
    template: opts.template || undefined,
  });
  return { success, failed };
}

// SMS to prospects (potential customers)
export interface ProspectSmsConfig {
  /** Automatic welcome soon after they sign up */
  welcomeEnabled: boolean;
  welcomeTemplate: string | null;
  /** Automatic follow-ups, once for each number of days after signing up */
  followupEnabled: boolean;
  followupDays: number[];
  followupTemplate: string | null;
}

export interface ProspectSmsCandidate {
  id: number;
  fullName: string;
  phoneNumber: string;
  serviceName: string | null;
  status: string;
  /** Days since they were added */
  days: number;
  /** Last SMS that did not fail (ISO) */
  lastSmsAt: string | null;
  smsCount: number;
}

export interface ProspectSmsAudience {
  /** "pending" (default), "ignored" or "all"; joined prospects are never listed */
  status?: "pending" | "ignored" | "all";
  serviceId?: number;
  /** Added at least / at most this many days ago */
  minDays?: number;
  maxDays?: number;
  /** Leave out anyone texted within this many days */
  notTextedDays?: number;
}

export async function smsProspectConfigGet(): Promise<ProspectSmsConfig> {
  return await invoke<ProspectSmsConfig>("api_sms_prospect_config_get");
}

export async function smsProspectConfigUpdate(input: ProspectSmsConfig): Promise<void> {
  await invoke("api_sms_prospect_config_update", { input });
}

export async function smsProspectCandidates(audience: ProspectSmsAudience): Promise<ProspectSmsCandidate[]> {
  return await invoke<ProspectSmsCandidate[]>("api_sms_prospect_candidates", { audience });
}

/** Sends the template to each prospect with {name}, {days}, {service}, {gym} filled in. */
export async function smsProspectSend(prospectIds: number[], template: string): Promise<SmsBatchResult> {
  return await invoke<SmsBatchResult>("api_sms_prospect_send", { prospectIds, template });
}

// ---------------------------------------------------------------------------
// Additional Services & Subscriptions
// ---------------------------------------------------------------------------

export type AdditionalServiceCategory =
  | "classes"
  | "personal_trainer"
  | "recovery_wellness"
  | "beauty_services"
  | "others";

export interface AdditionalServiceDto {
  id: number;
  name: string;
  category: AdditionalServiceCategory | string;
  description?: string | null;
  price: number;
  is_free: boolean;
  status: "active" | "inactive" | string;
  allowed_membership_ids: number[];
  color?: string | null;
  created_at: string;
  updated_at: string;
  /** How the add-on is sold: each variant has its own period and price. */
  variants: AdditionalServiceVariantDto[];
}

export interface AdditionalServiceVariantDto {
  id: number;
  name: string;
  period_days: number;
  price: number;
  status: "active" | "inactive" | string;
}

/** A variant as sent from the add-on form; `id` is set for an existing one. */
export interface AdditionalServiceVariantInput {
  id?: number | null;
  name: string;
  period_days: number;
  price: number;
  status?: "active" | "inactive";
}

export interface CreateAdditionalServiceInput {
  name: string;
  category: string;
  description?: string | null;
  price?: number;
  is_free?: boolean;
  status?: string;
  allowed_membership_ids?: number[];
  color?: string | null;
  variants?: AdditionalServiceVariantInput[];
}

export interface UpdateAdditionalServiceInput {
  name: string;
  category: string;
  description?: string | null;
  price?: number;
  is_free?: boolean;
  status?: string;
  allowed_membership_ids?: number[];
  color?: string | null;
  variants?: AdditionalServiceVariantInput[];
}

export interface MemberAdditionalSubscriptionDto {
  id: number;
  member_id: number;
  additional_service_id: number;
  service_name: string;
  service_category: string;
  service_color?: string | null;
  member_name: string;
  start_date: string;
  end_date: string;
  price_paid: number;
  payment_method_id?: number | null;
  payment_method_name?: string | null;
  status: "active" | "expired" | "frozen" | "canceled" | string;
  remaining_days: number;
  frozen: boolean;
  frozen_start_date?: string | null;
  frozen_until_date?: string | null;
  freeze_duration_requested?: number | null;
  frozen_reason?: string | null;
  notes?: string | null;
  created_at: string;
  updated_at: string;
  variant_id?: number | null;
  variant_name?: string | null;
  trainer_staff_id?: number | null;
  trainer_name?: string | null;
}

export interface CreateMemberSubscriptionInput {
  member_id: number;
  additional_service_id: number;
  start_date: string; // ISO datetime
  /** Only without a variant; with one the end date is start + the variant's period. */
  end_date?: string | null;
  price_paid?: number;
  payment_method_id?: number | null;
  notes?: string | null;
  variant_id?: number | null;
  trainer_staff_id?: number | null;
  discount_code?: string | null;
  discount_amount?: number | null;
  /** Why the price or dates differ from the variant's. Admins and supervisors only. */
  override_reason?: string | null;
}

export interface RenewMemberSubscriptionInput {
  /** Only without a variant; with one the new end is derived from its period. */
  new_end_date?: string | null;
  price_paid?: number;
  payment_method_id?: number | null;
  notes?: string | null;
  variant_id?: number | null;
  /** Renew from this day (e.g. after a lapse); the new end is start + the variant's period. */
  start_date?: string | null;
  discount_code?: string | null;
  discount_amount?: number | null;
  /** Why the price or start differ from the default. Admins and supervisors only. */
  override_reason?: string | null;
}

export interface FreezeMemberSubscriptionInput {
  freeze_type: "period" | "date_range" | "indefinite";
  freeze_duration_days?: number | null;
  frozen_start_date?: string | null;
  frozen_until_date?: string | null;
  frozen_reason?: string | null;
}

export async function additionalServiceList(
  category?: string,
  status?: string
): Promise<AdditionalServiceDto[]> {
  return await invoke<AdditionalServiceDto[]>("api_additional_service_list", {
    category: category || undefined,
    status: status || undefined,
  });
}

export async function additionalServiceGet(id: number): Promise<AdditionalServiceDto> {
  return await invoke<AdditionalServiceDto>("api_additional_service_get", { id });
}

export async function additionalServiceCreate(
  input: CreateAdditionalServiceInput
): Promise<AdditionalServiceDto> {
  return await invoke<AdditionalServiceDto>("api_additional_service_create", { input });
}

export async function additionalServiceUpdate(
  id: number,
  input: UpdateAdditionalServiceInput
): Promise<AdditionalServiceDto> {
  return await invoke<AdditionalServiceDto>("api_additional_service_update", { id, input });
}

export async function additionalServiceDelete(id: number): Promise<void> {
  return await invoke<void>("api_additional_service_delete", { id });
}

export async function memberSubscriptionList(
  memberId: number
): Promise<MemberAdditionalSubscriptionDto[]> {
  return await invoke<MemberAdditionalSubscriptionDto[]>("api_member_subscription_list", {
    memberId,
  });
}

export async function memberSubscriptionCreate(
  input: CreateMemberSubscriptionInput
): Promise<MemberAdditionalSubscriptionDto> {
  return await invoke<MemberAdditionalSubscriptionDto>("api_member_subscription_create", {
    input,
  });
}

export async function memberSubscriptionRenew(
  id: number,
  input: RenewMemberSubscriptionInput
): Promise<MemberAdditionalSubscriptionDto> {
  return await invoke<MemberAdditionalSubscriptionDto>("api_member_subscription_renew", {
    id,
    input,
  });
}

export async function memberSubscriptionSetTrainer(
  id: number,
  trainerStaffId: number | null
): Promise<MemberAdditionalSubscriptionDto> {
  return await invoke<MemberAdditionalSubscriptionDto>("api_member_subscription_set_trainer", {
    id,
    trainerStaffId,
  });
}

/** One add-on on a member's row in the members list. */
export interface MemberAddonBadgeDto {
  member_id: number;
  service_name: string;
  service_color?: string | null;
  variant_name?: string | null;
  status: "active" | "expired" | "frozen" | "canceled" | string;
  end_date: string;
}

/** Latest subscription per add-on, for the members shown on one page. */
export async function memberAddonBadges(memberIds: number[]): Promise<MemberAddonBadgeDto[]> {
  if (memberIds.length === 0) return [];
  return await invoke<MemberAddonBadgeDto[]>("api_member_addon_badges", { memberIds });
}

export async function memberSubscriptionFreeze(
  id: number,
  input: FreezeMemberSubscriptionInput
): Promise<MemberAdditionalSubscriptionDto> {
  return await invoke<MemberAdditionalSubscriptionDto>("api_member_subscription_freeze", {
    id,
    input,
  });
}

export async function memberSubscriptionUnfreeze(
  id: number
): Promise<MemberAdditionalSubscriptionDto> {
  return await invoke<MemberAdditionalSubscriptionDto>("api_member_subscription_unfreeze", {
    id,
  });
}

export async function memberSubscriptionCancel(
  id: number,
  reason?: string
): Promise<MemberAdditionalSubscriptionDto> {
  return await invoke<MemberAdditionalSubscriptionDto>("api_member_subscription_cancel", {
    id,
    reason: reason || undefined,
  });
}

// ---------------------------------------------------------------------------
// Service Usage & Single-Use Offerings Types & APIs
// ---------------------------------------------------------------------------

export type UsageServiceCategory =
  | "daily_pass"
  | "spa"
  | "sauna_steam"
  | "swimming"
  | "fitness"
  | "recovery"
  | "beauty"
  | "other";

export interface UsageServiceDto {
  id: number;
  name: string;
  category: UsageServiceCategory;
  description?: string | null;
  price: number;
  status: "active" | "inactive";
  color?: string | null;
  created_at: string;
  updated_at: string;
  /**
   * Hours a drop-in of this service opens the door. null: a Daily pass uses the hours
   * in Settings → Access Device and anything else opens nothing; 0: never opens it.
   */
  door_access_hours?: number | null;
}

/** Longest a drop-in may open the door (a week). */
export const MAX_DOOR_ACCESS_HOURS = 168;

export interface CreateUsageServiceInput {
  name: string;
  category: UsageServiceCategory;
  description?: string | null;
  price: number;
  color?: string | null;
  door_access_hours?: number | null;
}

export interface UpdateUsageServiceInput {
  name: string;
  category: UsageServiceCategory;
  description?: string | null;
  price: number;
  status: "active" | "inactive";
  color?: string | null;
  door_access_hours?: number | null;
}

export interface ServiceUsageDto {
  id: number;
  usage_service_id: number;
  customer_type: "member" | "walk_in";
  member_id?: number | null;
  customer_name: string;
  customer_phone?: string | null;
  quantity: number;
  unit_price: number;
  total_amount: number;
  payment_method_id?: number | null;
  payment_status: string;
  usage_date: string;
  notes?: string | null;
  transaction_id?: number | null;
  created_at: string;
  updated_at: string;
  service_name: string;
  service_category: string;
  service_color?: string | null;
  payment_method_name?: string | null;
  /** The staff member who ran it, or the typed name of someone off the list. */
  trainer_name?: string | null;
  /** Door access opened by a day pass just recorded (DS-F881 terminals only). */
  door_access?: { pin: string | null; until: string } | null;
  /** Why a day pass just recorded did not open the door. */
  door_access_error?: string | null;
}

export interface RecordServiceUsageInput {
  usage_service_id: number;
  customer_type: "member" | "walk_in";
  member_id?: number | null;
  customer_name?: string | null;
  customer_phone?: string | null;
  quantity?: number;
  payment_method_id?: number | null;
  usage_date?: string | null;
  notes?: string | null;
  trainer_staff_id?: number | null;
  trainer_name?: string | null;
  /** The server checks the code and works out what it takes off. */
  discount_code?: string | null;
}

/** A drop-in visit of one or more services. No amount: the server prices it. */
export interface RecordVisitInput {
  items: { usage_service_id: number; quantity: number }[];
  customer_type: "member" | "walk_in";
  member_id?: number | null;
  customer_name?: string | null;
  customer_phone?: string | null;
  payment_method_id?: number | null;
  usage_date?: string | null;
  notes?: string | null;
  trainer_staff_id?: number | null;
  trainer_name?: string | null;
  discount_code?: string | null;
}

export interface ServiceUsageListParams {
  start_date?: string | null;
  end_date?: string | null;
  customer_type?: "member" | "walk_in" | null;
  usage_service_id?: number | null;
  member_id?: number | null;
  /** Matches customer, service, phone, notes or trainer. */
  search?: string | null;
  limit?: number;
  offset?: number;
}

/** Count and takings for every drop-in matching the filters. */
export interface ServiceUsageTotals {
  count: number;
  revenue: number;
  walk_ins: number;
  members: number;
}

export async function serviceUsageTotals(params?: ServiceUsageListParams): Promise<ServiceUsageTotals> {
  return await invoke<ServiceUsageTotals>("api_service_usage_totals", {
    startDate: params?.start_date || undefined,
    endDate: params?.end_date || undefined,
    customerType: params?.customer_type || undefined,
    usageServiceId: params?.usage_service_id || undefined,
    memberId: params?.member_id || undefined,
    search: params?.search || undefined,
  });
}

export interface ServiceUsageStatsDto {
  today_count: number;
  today_revenue: number;
  total_count: number;
  member_count: number;
  walk_in_count: number;
}

export async function usageServiceList(
  category?: string,
  status?: string
): Promise<UsageServiceDto[]> {
  return await invoke<UsageServiceDto[]>("api_usage_service_list", {
    category: category || undefined,
    status: status || undefined,
  });
}

export async function usageServiceGet(id: number): Promise<UsageServiceDto> {
  return await invoke<UsageServiceDto>("api_usage_service_get", { id });
}

export async function usageServiceCreate(
  input: CreateUsageServiceInput
): Promise<UsageServiceDto> {
  return await invoke<UsageServiceDto>("api_usage_service_create", { input });
}

export async function usageServiceUpdate(
  id: number,
  input: UpdateUsageServiceInput
): Promise<UsageServiceDto> {
  return await invoke<UsageServiceDto>("api_usage_service_update", { id, input });
}

export async function usageServiceDelete(id: number): Promise<boolean> {
  return await invoke<boolean>("api_usage_service_delete", { id });
}

export async function serviceUsageRecord(
  input: RecordServiceUsageInput
): Promise<ServiceUsageDto> {
  return await invoke<ServiceUsageDto>("api_service_usage_record", { input });
}

/** Records a whole drop-in visit, all or nothing, priced by the server. */
export async function serviceUsageRecordVisit(input: RecordVisitInput): Promise<ServiceUsageDto[]> {
  return await invoke<ServiceUsageDto[]>("api_service_usage_record_visit", { input });
}

/** The door pass of a drop-in already sold (PIN and end time), to show it again. Null when it opens no door. */
export async function serviceUsageDoorPass(id: number): Promise<{ pin: string | null; until: string } | null> {
  return await invoke<{ pin: string | null; until: string } | null>("api_service_usage_door_pass", { id });
}

export async function serviceUsageList(
  params?: ServiceUsageListParams
): Promise<ServiceUsageDto[]> {
  return await invoke<ServiceUsageDto[]>("api_service_usage_list", {
    startDate: params?.start_date || undefined,
    endDate: params?.end_date || undefined,
    customerType: params?.customer_type || undefined,
    usageServiceId: params?.usage_service_id || undefined,
    memberId: params?.member_id || undefined,
    search: params?.search || undefined,
    limit: params?.limit || undefined,
    offset: params?.offset || undefined,
  });
}

export async function serviceUsageStats(): Promise<ServiceUsageStatsDto> {
  return await invoke<ServiceUsageStatsDto>("api_service_usage_stats");
}

// ---------------------------------------------------------------------------
// Discounts API
// ---------------------------------------------------------------------------

export interface DiscountTargetDto {
  target_type: "membership" | "addon" | "drop_in";
  target_id: number;
}

export interface DiscountDto {
  id: number;
  code: string;
  name: string;
  description: string | null;
  discount_type: "percentage" | "flat";
  value: number;
  start_date: string | null;
  end_date: string | null;
  is_active: boolean;
  is_expired: boolean;
  max_uses: number | null;
  times_used: number;
  applies_to_all: boolean;
  targets: DiscountTargetDto[];
  created_at: string;
  updated_at: string;
}

export interface CreateDiscountInput {
  code: string;
  name: string;
  description?: string | null;
  discount_type: "percentage" | "flat";
  value: number;
  start_date?: string | null;
  end_date?: string | null;
  max_uses?: number | null;
  applies_to_all?: boolean;
  targets?: DiscountTargetDto[];
}

export interface UpdateDiscountInput {
  code: string;
  name: string;
  description?: string | null;
  discount_type: "percentage" | "flat";
  value: number;
  start_date?: string | null;
  end_date?: string | null;
  is_active: boolean;
  max_uses?: number | null;
  applies_to_all?: boolean;
  targets?: DiscountTargetDto[];
}

export interface CalculateDiscountResult {
  discount_id: number;
  discount_code: string;
  discount_name: string;
  discount_type: "percentage" | "flat";
  discount_value: number;
  original_amount: number;
  discount_amount: number;
  final_amount: number;
  is_valid: boolean;
  error_message: string | null;
}

export async function discountList(): Promise<DiscountDto[]> {
  return await invoke<DiscountDto[]>("api_discount_list");
}

export async function discountGetById(id: number): Promise<DiscountDto> {
  return await invoke<DiscountDto>("api_discount_get_by_id", { id });
}

export async function discountGetByCode(code: string): Promise<DiscountDto | null> {
  return await invoke<DiscountDto | null>("api_discount_get_by_code", { code });
}

/**
 * Fired after any discount is created, edited, toggled or deleted, so every screen
 * showing discount badges refreshes without having to be reopened.
 */
export const DISCOUNTS_CHANGED_EVENT = "discounts:changed";

function notifyDiscountsChanged(): void {
  window.dispatchEvent(new CustomEvent(DISCOUNTS_CHANGED_EVENT));
}

export async function discountCreate(input: CreateDiscountInput): Promise<DiscountDto> {
  const created = await invoke<DiscountDto>("api_discount_create", { input });
  notifyDiscountsChanged();
  return created;
}

export async function discountUpdate(
  id: number,
  input: UpdateDiscountInput
): Promise<DiscountDto> {
  const updated = await invoke<DiscountDto>("api_discount_update", { id, input });
  notifyDiscountsChanged();
  return updated;
}

export interface DiscountUsagePerson {
  /** Null for the combined walk-in row. */
  member_id: number | null;
  full_name: string;
  phone_number?: string | null;
  uses: number;
  total_discounted: number;
  last_used_at?: string | null;
}

export interface DiscountUsageDto {
  code: string;
  total_uses: number;
  unique_members: number;
  walk_in_uses: number;
  total_discounted: number;
  /** Rows available for paging (members, plus one walk-in row if any). */
  people_count: number;
  people: DiscountUsagePerson[];
}

/** Who used a discount, how often, and how much it took off. Paged by person. */
export async function discountUsage(id: number, limit = 20, offset = 0): Promise<DiscountUsageDto> {
  return await invoke<DiscountUsageDto>("api_discount_usage", { id, limit, offset });
}

export async function discountDelete(id: number): Promise<boolean> {
  const deleted = await invoke<boolean>("api_discount_delete", { id });
  notifyDiscountsChanged();
  return deleted;
}

export async function discountGetForTarget(
  targetType: "membership" | "addon" | "drop_in",
  targetId: number
): Promise<DiscountDto[]> {
  return await invoke<DiscountDto[]>("api_discount_get_for_target", {
    target_type: targetType,
    target_id: targetId,
    targetType,
    targetId,
  });
}

export async function discountCalculate(
  code: string,
  targetType?: string,
  targetId?: number,
  originalAmount: number = 0
): Promise<CalculateDiscountResult> {
  return await invoke<CalculateDiscountResult>("api_discount_calculate", {
    code,
    target_type: targetType,
    targetType,
    target_id: targetId,
    targetId,
    original_amount: originalAmount,
    originalAmount,
  });
}

// ---------------------------------------------------------------------------
// Finance Cuts & Deductions
// ---------------------------------------------------------------------------

export interface FinanceCutTargetDto {
  target_type: "membership" | "addon" | "drop_in";
  target_id: number;
}

export interface FinanceCutDto {
  id: number;
  name: string;
  description?: string | null;
  cut_type: "percentage" | "flat";
  value: number;
  applies_to_all: boolean;
  is_active: boolean;
  targets: FinanceCutTargetDto[];
  created_at: string;
  updated_at: string;
}

export interface CreateFinanceCutInput {
  name: string;
  description?: string;
  cut_type: "percentage" | "flat";
  value: number;
  applies_to_all: boolean;
  is_active?: boolean;
  targets?: FinanceCutTargetDto[];
}

export interface UpdateFinanceCutInput {
  name: string;
  description?: string;
  cut_type: "percentage" | "flat";
  value: number;
  applies_to_all: boolean;
  is_active: boolean;
  targets?: FinanceCutTargetDto[];
}

export interface AppliedCutDto {
  cut_id: number;
  cut_name: string;
  cut_type: "percentage" | "flat";
  cut_value: number;
  deduction_amount: number;
}

export interface TransactionCutsBreakdownDto {
  gross_amount: number;
  applied_cuts: AppliedCutDto[];
  total_cuts: number;
  net_amount: number;
}

export async function financeCutList(): Promise<FinanceCutDto[]> {
  return await invoke<FinanceCutDto[]>("api_finance_cut_list");
}

export async function financeCutGetActive(): Promise<FinanceCutDto[]> {
  return await invoke<FinanceCutDto[]>("api_finance_cut_get_active");
}

export async function financeCutGetById(id: number): Promise<FinanceCutDto> {
  return await invoke<FinanceCutDto>("api_finance_cut_get_by_id", { id });
}

export async function financeCutCreate(input: CreateFinanceCutInput): Promise<FinanceCutDto> {
  return await invoke<FinanceCutDto>("api_finance_cut_create", { input });
}

export async function financeCutUpdate(id: number, input: UpdateFinanceCutInput): Promise<FinanceCutDto> {
  return await invoke<FinanceCutDto>("api_finance_cut_update", { id, input });
}

export async function financeCutToggleActive(id: number): Promise<boolean> {
  return await invoke<boolean>("api_finance_cut_toggle_active", { id });
}

export async function financeCutDelete(id: number): Promise<void> {
  return await invoke<void>("api_finance_cut_delete", { id });
}

export async function financeCutCalculate(
  grossAmount: number,
  serviceId?: number,
  additionalServiceId?: number,
  usageServiceId?: number
): Promise<TransactionCutsBreakdownDto> {
  return await invoke<TransactionCutsBreakdownDto>("api_finance_cut_calculate", {
    gross_amount: grossAmount,
    grossAmount,
    service_id: serviceId,
    serviceId,
    additional_service_id: additionalServiceId,
    additionalServiceId,
    usage_service_id: usageServiceId,
    usageServiceId,
  });
}

// ---------------------------------------------------------------------------
// Schedules & Timetable
// ---------------------------------------------------------------------------

export interface ScheduleDto {
  id: number;
  name: string;
  description?: string | null;
  is_main: boolean;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface CreateScheduleInput {
  name: string;
  description?: string;
  is_main?: boolean;
}

export interface UpdateScheduleInput {
  name: string;
  description?: string;
  is_main: boolean;
  is_active: boolean;
}

export interface DuplicateScheduleInput {
  new_name: string;
}

export interface ScheduleItemDto {
  id: number;
  schedule_id: number;
  day_of_week: number; // 1 = Monday, ..., 7 = Sunday
  title: string;
  start_time: string; // "06:00"
  end_time: string;   // "07:30"
  time_period: "morning" | "afternoon";
  staff_id?: number | null;
  custom_trainer_name?: string | null;
  room?: string | null;
  color?: string | null;
  capacity?: number | null;
  notes?: string | null;
  staff_name?: string | null;
  staff_role?: string | null;
  created_at: string;
  updated_at: string;
}

export interface CreateScheduleItemInput {
  schedule_id: number;
  day_of_week: number;
  title: string;
  start_time: string;
  end_time: string;
  time_period?: string;
  staff_id?: number | null;
  custom_trainer_name?: string | null;
  room?: string | null;
  color?: string | null;
  capacity?: number | null;
  notes?: string | null;
}

export interface UpdateScheduleItemInput {
  day_of_week: number;
  title: string;
  start_time: string;
  end_time: string;
  time_period?: string;
  staff_id?: number | null;
  custom_trainer_name?: string | null;
  room?: string | null;
  color?: string | null;
  capacity?: number | null;
  notes?: string | null;
}

export async function scheduleList(): Promise<ScheduleDto[]> {
  return await invoke<ScheduleDto[]>("api_schedule_list");
}

export async function scheduleGet(id: number): Promise<ScheduleDto> {
  return await invoke<ScheduleDto>("api_schedule_get", { id });
}

export async function scheduleGetMain(): Promise<ScheduleDto | null> {
  return await invoke<ScheduleDto | null>("api_schedule_get_main");
}

export async function scheduleCreate(input: CreateScheduleInput): Promise<ScheduleDto> {
  return await invoke<ScheduleDto>("api_schedule_create", { input });
}

export async function scheduleUpdate(id: number, input: UpdateScheduleInput): Promise<ScheduleDto> {
  return await invoke<ScheduleDto>("api_schedule_update", { id, input });
}

export async function scheduleSetMain(id: number): Promise<void> {
  return await invoke<void>("api_schedule_set_main", { id });
}

export async function scheduleDelete(id: number): Promise<void> {
  return await invoke<void>("api_schedule_delete", { id });
}

export async function scheduleDuplicate(sourceId: number, newName: string): Promise<ScheduleDto> {
  return await invoke<ScheduleDto>("api_schedule_duplicate", {
    source_id: sourceId,
    sourceId,
    input: { new_name: newName },
  });
}

export async function scheduleItemList(
  scheduleId: number,
  dayOfWeek?: number,
  timePeriod?: string
): Promise<ScheduleItemDto[]> {
  return await invoke<ScheduleItemDto[]>("api_schedule_item_list", {
    schedule_id: scheduleId,
    scheduleId,
    day_of_week: dayOfWeek,
    dayOfWeek,
    time_period: timePeriod,
    timePeriod,
  });
}

export async function scheduleItemCreate(input: CreateScheduleItemInput): Promise<ScheduleItemDto> {
  return await invoke<ScheduleItemDto>("api_schedule_item_create", { input });
}

export async function scheduleItemUpdate(id: number, input: UpdateScheduleItemInput): Promise<ScheduleItemDto> {
  return await invoke<ScheduleItemDto>("api_schedule_item_update", { id, input });
}

export async function scheduleItemDelete(id: number): Promise<void> {
  return await invoke<void>("api_schedule_item_delete", { id });
}




/** One side of the app-vs-device comparison: an app record the terminal does not hold. */
export interface DeviceUnmatchedSubject {
  subject_type: DeviceSubjectType;
  subject_id: number;
  full_name: string;
  status: string | null;
  device_pin: string | null;
  last_pushed_at: string | null;
  push_failures: number;
}

/** The other side: a user on the terminal that no app record claims. */
export interface DeviceUnmatchedUser {
  device_pin: string;
  device_name: string | null;
  start_time: string | null;
  end_time: string | null;
  disabled: boolean;
  seen_at: string | null;
}

/** A field on which the terminal's record of a person disagrees with the app. */
export type DeviceAuditIssueKind =
  | "name"
  | "expiry"
  | "access"
  | "disabled"
  | "bio_missing"
  | "bio_extra";

export interface DeviceAuditIssue {
  kind: DeviceAuditIssueKind;
  /** What the app holds, formatted for display. */
  app: string;
  /** What the terminal holds, formatted for display. */
  device: string;
}

/** A person on both sides whose records disagree. */
export interface DeviceAuditDifference {
  subject_type: DeviceSubjectType;
  subject_id: number;
  full_name: string;
  status: string | null;
  device_pin: string;
  issues: DeviceAuditIssue[];
}

export interface DeviceAudit {
  differences: DeviceAuditDifference[];
  /** People on both sides whose records match in every field checked. */
  in_sync: number;
  /** False when the terminal reported no biometrics, so they were not compared. */
  biometrics_compared: boolean;
}

export interface DeviceReconcileLists {
  configured: boolean;
  terminal_name?: string;
  /** Users the terminal currently reports holding. Zero means it has never answered. */
  roster_size?: number;
  /** A fresh list was requested and has not started arriving; the lists show the previous one. */
  awaiting_roster?: boolean;
  /** When the list being shown began arriving from the terminal (UTC, SQLite format). */
  roster_answered_at?: string | null;
  audit?: DeviceAudit;
  /** Everyone in the app, whatever their status. */
  in_app?: { members: number; staff: number };
  /** The terminal is in contact, so a requested list can actually be answered. */
  connected?: boolean;
  app_only: DeviceUnmatchedSubject[];
  device_only: DeviceUnmatchedUser[];
}

export async function deviceReconcileLists(): Promise<DeviceReconcileLists> {
  return await invoke<DeviceReconcileLists>("api_device_reconcile_lists");
}

/** Pairs an app record with a user already on the terminal. Refused if either is taken. */
export interface RelinkItem {
  device_pin: string;
  device_name?: string | null;
  subject_type?: DeviceSubjectType | null;
  subject_id?: number | null;
  app_name?: string | null;
}

export interface RelinkResult {
  linked: RelinkItem[];
  /** The ID points at someone whose name differs from the terminal's. */
  name_mismatch: RelinkItem[];
  /** No member or staff record has this device user's ID. */
  no_record: RelinkItem[];
  /** The person is already linked to a different device user. */
  already_linked_elsewhere: RelinkItem[];
  roster_size: number;
  roster_read_at?: string | null;
}

/** Links unlinked device users to the app records their IDs belong to, when the names
 * agree. Writes app records only; nothing is sent to the terminal. */
export async function deviceRelinkAll(): Promise<RelinkResult> {
  return await invoke<RelinkResult>("api_device_relink_all");
}

export async function deviceLinkSubject(
  subjectType: DeviceSubjectType,
  subjectId: number,
  devicePin: string
): Promise<void> {
  await invoke("api_device_link_subject", { subjectType, subjectId, devicePin });
}

/** Breaks the pairing. The terminal keeps its own record. */
export async function deviceUnlinkSubject(
  subjectType: DeviceSubjectType,
  subjectId: number
): Promise<void> {
  await invoke("api_device_unlink_subject", { subjectType, subjectId });
}

/** Subject ids the terminal has confirmed holding. Invert it to find who it does not. */
export async function deviceOnDeviceSubjectIds(
  subjectType: DeviceSubjectType
): Promise<number[]> {
  return await invoke<number[]>("api_device_on_device_subject_ids", { subjectType });
}

/** What the books already hold for a member's subscription. */
export interface MemberSubscriptionPayment {
  recorded: boolean;
  paid_at?: string;
  amount?: number;
}

/**
 * Whether this member's subscription has already been paid for.
 *
 * Lets the Activate modal say "already paid on the 3rd" rather than offering a second
 * charge. Activation applies the same rule itself, so this is for the operator's
 * benefit, not the safeguard.
 */
export async function memberSubscriptionPayment(
  memberId: number
): Promise<MemberSubscriptionPayment> {
  return await invoke<MemberSubscriptionPayment>("api_member_subscription_payment", {
    memberId,
  });
}

/** How two members are connected, labelled from the viewing member's side. */
export interface MemberRelationDto {
  member_id: number;
  full_name: string;
  relation: string;
  note: string | null;
}

export interface MemberOnPhoneDto {
  id: number;
  full_name: string;
  status: string;
}

export const MEMBER_RELATIONS = [
  "parent",
  "child",
  "guardian",
  "dependent",
  "spouse",
  "sibling",
  "other",
] as const;

/** Members already registered under a phone number. */
export async function membersOnPhone(
  phoneNumber: string,
  excludeId?: number
): Promise<MemberOnPhoneDto[]> {
  return await invoke<MemberOnPhoneDto[]>("api_members_on_phone", {
    phoneNumber,
    excludeId: excludeId ?? null,
  });
}

export async function memberRelations(memberId: number): Promise<MemberRelationDto[]> {
  return await invoke<MemberRelationDto[]>("api_member_relations", { memberId });
}

export async function memberLinkRelation(
  memberId: number,
  relatedMemberId: number,
  relation: string,
  note?: string | null
): Promise<void> {
  await invoke("api_member_link_relation", {
    memberId,
    relatedMemberId,
    relation,
    note: note ?? null,
  });
}

export async function memberUnlinkRelation(
  memberId: number,
  relatedMemberId: number
): Promise<void> {
  await invoke("api_member_unlink_relation", { memberId, relatedMemberId });
}

/**
 * Forgets the signed-in user on the backend.
 *
 * The backend keeps its own record of who is at the till so role checks have
 * something trustworthy to ask. Without this it would keep honouring the last
 * person's role after they walked away.
 */
export async function userSignOut(): Promise<void> {
  await invoke("api_user_sign_out");
}

/** What the signed-in person may do (permission keys). The backend checks again. */
export async function sessionPermissions(): Promise<string[]> {
  return await invoke<string[]>("api_session_permissions");
}

export type PermissionAction = "view" | "create" | "edit" | "delete" | "approve" | "manage";

export interface PermissionDef {
  key: string;
  area: string;
  action: PermissionAction;
  label: string;
  supervisor: boolean;
  staff: boolean;
  admin_only: boolean;
}

export interface UserPermissionRow extends PermissionDef {
  role_default: boolean;
  override: "grant" | "deny" | null;
  effective: boolean;
}

export interface UserPermissions {
  user_id: number;
  username: string;
  role: string;
  rows: UserPermissionRow[];
}

export async function userPermissionsGet(userId: number): Promise<UserPermissions> {
  return await invoke<UserPermissions>("api_user_permissions_get", { userId });
}

/** `changes` maps a key to "grant", "deny" or null (back to the role default). */
export async function userPermissionsSet(
  userId: number,
  changes: Record<string, "grant" | "deny" | null>,
): Promise<UserPermissions> {
  return await invoke<UserPermissions>("api_user_permissions_set", { userId, changes });
}

export interface AuditEntryDto {
  id: number;
  actor_user_id: number | null;
  actor_username: string | null;
  actor_role: string | null;
  area: string;
  action: string;
  entity_type: string | null;
  entity_id: number | null;
  summary: string;
  /** JSON string of changed fields, when the change had a before and after. */
  detail: string | null;
  created_at: string;
}

export interface AuditLogPage {
  entries: AuditEntryDto[];
  total: number;
  /** Entries older than this many days are deleted automatically. */
  retention_days?: number;
}

export interface AuditFacets {
  /** user_id -1 means nobody was signed in (failed sign-ins, background jobs). */
  actors: Array<{ user_id: number; username: string; role: string | null; count: number }>;
  areas: Array<{ area: string; count: number }>;
  actions: Array<{ action: string; count: number }>;
}

/** Who, where and what the log holds, with counts, for the filters. */
export async function auditLogFacets(): Promise<AuditFacets> {
  return await invoke<AuditFacets>("api_audit_log_facets");
}

/**
 * Records a change to a setting kept only on this computer, so the log still shows
 * who changed it. Never throws: auditing must not break the setting itself.
 */
export function auditNote(area: string, summary: string, action: "update" | "status_change" = "update"): void {
  invoke("api_audit_note", { area, action, summary }).catch(() => {});
}

export const AUDIT_AREAS = [
  "finance",
  "member",
  "staff",
  "service",
  "settings",
  "sms",
  "drop_in",
  "addon",
  "user",
  "device",
  "discount",
] as const;

/** Reads the audit history. Refused by the backend for anyone but an admin. */
export async function auditLogList(params: {
  area?: string;
  action?: string;
  /** -1 for "nobody signed in". */
  actorUserId?: number;
  search?: string;
  /** yyyy-mm-dd, inclusive. */
  from?: string;
  to?: string;
  limit?: number;
  offset?: number;
}): Promise<AuditLogPage> {
  return await invoke<AuditLogPage>("api_audit_log_list", {
    area: params.area ?? null,
    action: params.action ?? null,
    actorUserId: params.actorUserId ?? null,
    from: params.from ?? null,
    to: params.to ?? null,
    search: params.search ?? null,
    limit: params.limit ?? 100,
    offset: params.offset ?? 0,
  });
}

// ---------------------------------------------------------------------------
// Staff roles, trainers, and catalog usage
// ---------------------------------------------------------------------------

export interface StaffRoleDto {
  id: number;
  name: string;
  /** Holders of this role appear in trainer pickers. */
  is_trainer: boolean;
  staff_count: number;
}

export async function staffRoleList(): Promise<StaffRoleDto[]> {
  return await invoke<StaffRoleDto[]>("api_staff_role_list");
}

export interface PersonRefDto {
  id: number;
  full_name: string;
  role?: string | null;
}

/** Active staff whose role is marked as a trainer role. */
export async function staffTrainers(): Promise<PersonRefDto[]> {
  return await invoke<PersonRefDto[]>("api_staff_trainers");
}

/** All active staff, for pickers that accept anyone. */
export async function staffActivePeople(): Promise<PersonRefDto[]> {
  return await invoke<PersonRefDto[]>("api_staff_active_people");
}

export async function memberTrainerGet(memberId: number): Promise<PersonRefDto | null> {
  return await invoke<PersonRefDto | null>("api_member_trainer_get", { memberId });
}

/** Last day of the personal training that holds the member's trainer, or null. */
export async function memberTrainerLock(memberId: number): Promise<string | null> {
  return await invoke<string | null>("api_member_trainer_lock", { memberId });
}

export async function memberTrainerSet(memberId: number, trainerStaffId: number | null): Promise<void> {
  await invoke("api_member_trainer_set", { memberId, trainerStaffId });
}

/** Records pointing at a catalog item: `total` ever, `active` now. */
export async function catalogUsage(
  kind: "membership" | "addon" | "drop_in",
  id: number
): Promise<{ total: number; active: number }> {
  return await invoke<{ total: number; active: number }>("api_catalog_usage", { kind, id });
}

// ---------------------------------------------------------------------------
// Freeze rules & history
// ---------------------------------------------------------------------------

/** How much freezing a plan or add-on allows per subscription period. */
export interface FreezeRule {
  /** The shortest a single freeze should be; judged per freeze, whatever `mode` is. */
  min_days?: number | null;
  max_days: number | null;
  max_count: number | null;
  /** "any": warn when either limit is passed; "all": only when both are. */
  mode: "any" | "all" | string;
}

/** One membership period: which plan, from when to when. */
export interface PlanHistoryDto {
  id: number;
  member_id: number;
  service_id: number | null;
  service_name: string;
  start_date: string;
  end_date: string;
  transaction_id: number | null;
  /** What was paid for the period, while its payment is still on the books. */
  amount_paid: number | null;
  created_at: string;
}

/** A member's membership periods, newest first. */
export async function memberPlanHistory(memberId: number): Promise<PlanHistoryDto[]> {
  return await invoke<PlanHistoryDto[]>("api_member_plan_history", { memberId });
}

// Renewals paid ahead, add-on periods and corrections

export interface RenewAheadInput {
  new_service_id: number;
  payment_method_id?: number | null;
  includes_trainer?: boolean | null;
  trainer_add_on_amount?: number | null;
  discount_code?: string | null;
  discount_amount?: number | null;
}

/** A renewal paid ahead, waiting to take over when the current period ends. */
export interface QueuedPlanDto {
  member_id: number;
  service_id: number;
  service_name: string;
  period_days: number;
  transaction_id: number | null;
  trainer_transaction_id: number | null;
  amount_paid: number | null;
  queued_by: string | null;
  created_at: string;
  /** As things stand: the current period's end. A freeze, or visits running out, moves it. */
  expected_start: string;
  expected_end: string;
}

export async function memberRenewAhead(memberId: number, input: RenewAheadInput): Promise<QueuedPlanDto> {
  return await invoke<QueuedPlanDto>("api_member_renew_ahead", { memberId, input });
}

export async function memberQueuedPlan(memberId: number): Promise<QueuedPlanDto | null> {
  return await invoke<QueuedPlanDto | null>("api_member_queued_plan", { memberId });
}

/** Cancels a renewal paid ahead and refunds it. Admins and supervisors only. */
export async function memberCancelRenewal(memberId: number, reason: string): Promise<void> {
  await invoke("api_member_cancel_renewal", { memberId, reason });
}

/** A hand-made change to a plan or add-on period, with who made it and why. */
export interface SubscriptionCorrectionDto {
  id: number;
  member_id: number;
  kind: "plan" | "addon";
  subscription_id: number | null;
  summary: string;
  reason: string;
  detail: string | null;
  corrected_by: string | null;
  created_at: string;
}

export async function memberCorrections(memberId: number): Promise<SubscriptionCorrectionDto[]> {
  return await invoke<SubscriptionCorrectionDto[]>("api_member_corrections", { memberId });
}

/** One period of an add-on subscription. */
export interface AddonPeriodDto {
  id: number;
  subscription_id: number;
  member_id: number;
  additional_service_id: number | null;
  service_name: string;
  variant_name: string | null;
  start_date: string;
  end_date: string;
  price_paid: number;
  transaction_id: number | null;
  created_at: string;
}

export async function memberAddonPeriods(memberId: number): Promise<AddonPeriodDto[]> {
  return await invoke<AddonPeriodDto[]>("api_member_addon_periods", { memberId });
}

/** Moves an add-on's dates by hand. Admins and supervisors only, with a reason. */
export async function memberSubscriptionCorrect(
  id: number,
  input: { start_date: string; end_date: string; reason: string }
): Promise<MemberAdditionalSubscriptionDto> {
  return await invoke<MemberAdditionalSubscriptionDto>("api_member_subscription_correct", { id, input });
}

export interface FreezeHistoryDto {
  id: number;
  kind: "membership" | "addon" | string;
  subscription_id: number | null;
  plan_name: string | null;
  start_date: string;
  planned_until: string | null;
  planned_days: number | null;
  ended_at: string | null;
  days_used: number;
  ongoing: boolean;
  reason: string | null;
}

export interface FreezeCheckDto {
  rule: FreezeRule;
  period_start: string;
  used_days: number;
  used_count: number;
  projected_days: number | null;
  projected_count: number;
  /** One line per limit this freeze would pass. Advisory only. */
  warnings: string[];
  over_limit: boolean;
  /** Days the running freeze has lasted, if one is running. */
  current_frozen_days?: number | null;
  /** Unfreezing now would end the running freeze before the minimum. */
  early_unfreeze?: boolean;
  history: FreezeHistoryDto[];
}

/** The rule, what is used this period, and whether this freeze would pass it. */
export async function freezeCheck(
  memberId: number,
  subscriptionId: number | null,
  plannedDays: number | null
): Promise<FreezeCheckDto> {
  return await invoke<FreezeCheckDto>("api_freeze_check", { memberId, subscriptionId, plannedDays });
}

export async function freezeHistory(memberId: number): Promise<FreezeHistoryDto[]> {
  return await invoke<FreezeHistoryDto[]>("api_freeze_history", { memberId });
}

export async function freezeRuleGet(kind: "membership" | "addon", planId: number): Promise<FreezeRule> {
  return await invoke<FreezeRule>("api_freeze_rule_get", { kind, planId });
}

export async function freezeRuleSet(kind: "membership" | "addon", planId: number, rule: FreezeRule): Promise<void> {
  await invoke("api_freeze_rule_set", { kind, planId, rule });
}

// ---------------------------------------------------------------------------
// Analytics dashboard
// ---------------------------------------------------------------------------

export interface DashboardTotals {
  revenue: number;
  new_members: number;
  checkins: number;
  renewals: number;
  lapsed: number;
  dropins: number;
  addon_sales: number;
}

export interface DashboardPoint {
  date: string;
  value: number;
}

export interface DashboardSlice {
  label: string;
  value: number;
}

export interface DashboardPerson {
  id: number;
  full_name: string;
  phone_number: string;
  plan: string | null;
  end_date: string;
}

/** One package's share of new members or renewals, with the period before's count. */
export interface DashboardPlanCount {
  plan_id: number;
  label: string;
  count: number;
  previous: number;
}

export interface AnalyticsDashboard {
  range: { from: string; to: string; days: number; prev_from: string; prev_to: string };
  current: DashboardTotals;
  /** The same-length period just before, for the deltas. */
  previous: DashboardTotals;
  /** New members per package; add up to current.new_members. plan_id 0 = no package. */
  new_by_plan: DashboardPlanCount[];
  /** Membership renewals per package paid for; add up to current.renewals. */
  renewals_by_plan: Array<DashboardPlanCount & { amount: number }>;
  /** New members by how they heard about the gym; "" = not recorded. Adds up to current.new_members. */
  new_by_source: Array<{ source: string; count: number; previous: number }>;
  now: {
    active_members: number;
    frozen_members: number;
    pending_members: number;
    expiring_7d: number;
    active_addons: number;
  };
  revenue_by_day: DashboardPoint[];
  checkins_by_day: DashboardPoint[];
  new_members_by_day: DashboardPoint[];
  revenue_by_source: DashboardSlice[];
  revenue_by_method: DashboardSlice[];
  /** weekday 0 = Sunday, hour 0-23, local time. */
  heatmap: Array<{ weekday: number; hour: number; count: number }>;
  plans: Array<{ label: string; active: number; total: number }>;
  addons: Array<{ label: string; active: number; expired: number }>;
  expiring: DashboardPerson[];
  lapsed: DashboardPerson[];
  top_attendees: Array<{ id: number; full_name: string; count: number }>;
}

/** Everything the Analytics page shows for a local date range (YYYY-MM-DD, inclusive). */
export async function analyticsDashboard(from: string, to: string): Promise<AnalyticsDashboard> {
  return await invoke<AnalyticsDashboard>("api_analytics_dashboard", { from, to });
}

/** One member on the Analytics page's "new" or "renewed" lists. */
export interface AnalyticsPersonRow {
  id: number;
  full_name: string;
  phone_number: string;
  plan: string | null;
  /** Joined date for "new"; latest renewal in the period for "renewed". */
  date: string;
  status: string;
  /** Renewals in the period (always 1 for "new"). */
  count: number;
  /** Paid for those renewals; null for "new". */
  amount: number | null;
}

export interface AnalyticsPeoplePage {
  /** Members on the list. */
  total: number;
  /** Renewal payments behind them ("renewed"), or the same as total ("new"). */
  events: number;
  page: number;
  page_size: number;
  items: AnalyticsPersonRow[];
}

/** One page of members who joined or renewed in a local date range. Admin only. */
export async function analyticsPeople(params: {
  kind: "new" | "renewed";
  from: string;
  to: string;
  q?: string;
  /** Only this package (0 = no package), as counted in new_by_plan / renewals_by_plan. */
  plan?: number | null;
  /** New members only: this source ("" = not recorded), as counted in new_by_source. */
  source?: string | null;
  page?: number;
  pageSize?: number;
}): Promise<AnalyticsPeoplePage> {
  return await invoke<AnalyticsPeoplePage>("api_analytics_people", {
    kind: params.kind,
    from: params.from,
    to: params.to,
    q: params.q || null,
    plan: params.plan ?? null,
    source: params.source ?? null,
    page: params.page ?? 1,
    pageSize: params.pageSize ?? 20,
  });
}

// ---------------------------------------------------------------------------
// Member groups
// ---------------------------------------------------------------------------

export interface GroupMemberDto {
  member_id: number;
  full_name: string;
  phone_number: string;
  status: string;
  subscription_start_date: string;
  subscription_end_date: string;
  joined_at: string;
  left_at?: string | null;
}

export interface MemberGroupDto {
  id: number;
  name: string;
  notes?: string | null;
  service_id?: number | null;
  service_name?: string | null;
  group_size?: number | null;
  group_pricing?: GroupPricing | null;
  group_open_ended?: boolean;
  created_at: string;
  updated_at: string;
  /** Set while a pending group has already paid for the period it will start. */
  paid_pending_at?: string | null;
  /** Current members. */
  members: GroupMemberDto[];
  /** People who were in the group and left it. */
  past_members: GroupMemberDto[];
}

export interface GroupIndexEntry {
  member_id: number;
  group_id: number;
  group_name: string;
}

export interface GroupPaymentInput {
  payment_method_id?: number | null;
  discount_code?: string | null;
  /** Off the whole group's charge. */
  discount_amount?: number | null;
}

export interface NewGroupPerson {
  full_name: string;
  phone_number: string;
  email?: string | null;
}

export interface CreateGroupInput extends GroupPaymentInput {
  name: string;
  notes?: string | null;
  service_id: number;
  member_ids: number[];
  new_members: NewGroupPerson[];
  subscription_start_date: string;
  /** Charged to each newly registered person. */
  registration_fee_amount?: number | null;
  /** Start everyone now; otherwise all are registered pending. */
  activate_now: boolean;
  /** For a pending group: the money was taken now. */
  record_payment?: boolean | null;
}

export interface ActivateGroupInput extends GroupPaymentInput {
  service_id: number;
  member_ids: number[];
  subscription_start_date: string;
  /** Only when the group already paid while pending: take a further payment. */
  record_payment?: boolean | null;
}

/** Starts some of a group's pending members on their own date; the rest stay in the group. */
export interface StartGroupMembersInput extends GroupPaymentInput {
  member_ids: number[];
  subscription_start_date: string;
  /** Only when the group already paid: take a further payment. */
  record_payment?: boolean | null;
}

export interface RenewGroupInput extends GroupPaymentInput {
  service_id: number;
  member_ids: number[];
  subscription_start_date: string;
}

export interface AssignExistingGroupInput {
  name: string;
  notes?: string | null;
  service_id: number;
  member_ids: number[];
  subscription_start_date: string;
}

export async function memberGroupList(search?: string): Promise<MemberGroupDto[]> {
  return await invoke<MemberGroupDto[]>("api_member_group_list", { search: search || null });
}

export async function memberGroupGet(groupId: number): Promise<MemberGroupDto> {
  return await invoke<MemberGroupDto>("api_member_group_get", { groupId });
}

export async function memberGroupForMember(memberId: number): Promise<MemberGroupDto | null> {
  return await invoke<MemberGroupDto | null>("api_member_group_for_member", { memberId });
}

export async function memberGroupIndex(): Promise<GroupIndexEntry[]> {
  return await invoke<GroupIndexEntry[]>("api_member_group_index");
}

export async function memberGroupCreate(input: CreateGroupInput): Promise<MemberGroupDto> {
  return await invoke<MemberGroupDto>("api_member_group_create", { input });
}

export async function memberGroupRenew(groupId: number, input: RenewGroupInput): Promise<MemberGroupDto> {
  return await invoke<MemberGroupDto>("api_member_group_renew", { groupId, input });
}

export async function memberGroupActivate(groupId: number, input: ActivateGroupInput): Promise<MemberGroupDto> {
  return await invoke<MemberGroupDto>("api_member_group_activate", { groupId, input });
}

/** Starts some of a group's pending members on their own date. A fixed group price is
 * taken once (at registration or with the first to start); per-person shares are taken
 * as each person starts. */
export async function memberGroupStartMembers(groupId: number, input: StartGroupMembersInput): Promise<MemberGroupDto> {
  return await invoke<MemberGroupDto>("api_member_group_start_members", { groupId, input });
}

/** Groups people already registered without booking a payment. Works only while a
 * manager has it switched on in Settings. */
export async function memberGroupAssignExisting(input: AssignExistingGroupInput): Promise<MemberGroupDto> {
  return await invoke<MemberGroupDto>("api_member_group_assign_existing", { input });
}

export async function memberGroupUpdate(
  groupId: number,
  input: { name: string; notes?: string | null }
): Promise<MemberGroupDto> {
  return await invoke<MemberGroupDto>("api_member_group_update", { groupId, input });
}

export async function memberGroupRemoveMember(groupId: number, memberId: number): Promise<MemberGroupDto> {
  return await invoke<MemberGroupDto>("api_member_group_remove_member", { groupId, memberId });
}

/**
 * Correction: adds someone to a group with room, on the group's plan from the given
 * date, without charging. Needs `groups.add_member`.
 */
export async function memberGroupAddMember(
  groupId: number,
  input: { member_id: number; subscription_start_date: string }
): Promise<MemberGroupDto> {
  return await invoke<MemberGroupDto>("api_member_group_add_member", { groupId, input });
}

// Changing plan part way through a period

/** How a downgrade's leftover credit is settled. Set by an admin. */
export type DowngradeMode = "off" | "days" | "refund" | "choice";

export async function planChangePolicyGet(): Promise<DowngradeMode> {
  return await invoke<DowngradeMode>("api_plan_change_policy_get");
}

export async function planChangePolicySet(mode: DowngradeMode): Promise<DowngradeMode> {
  return await invoke<DowngradeMode>("api_plan_change_policy_set", { mode });
}

/** What changing plan now would come to, worked out by the server. */
export interface PlanChangeQuoteDto {
  from_service_id: number;
  from_service_name: string;
  to_service_id: number;
  to_service_name: string;
  paid_basis: number;
  /** "payment", "plan change", or "none" when nothing on record says what was paid. */
  basis_source: string;
  unused_fraction: number;
  days_left: number;
  visits_left: number | null;
  credit: number;
  new_price: number;
  discount_amount: number;
  discount_error: string | null;
  new_charge: number;
  kind: "upgrade" | "even" | "downgrade";
  amount_due: number;
  leftover: number;
  settlements: ("days" | "refund")[];
  extra_days: number | null;
  refundable: number;
  new_start: string;
  new_end: string;
  /** An upgrade that replaces the current period from its original start, when offered. */
  original: { start: string; end: string; credit: number; amount_due: number } | null;
}

export async function memberPlanChangeQuote(
  memberId: number,
  newServiceId: number,
  discountCode?: string | null
): Promise<PlanChangeQuoteDto> {
  return await invoke<PlanChangeQuoteDto>("api_member_plan_change_quote", {
    memberId,
    newServiceId,
    discountCode: discountCode ?? null,
  });
}

export interface PlanChangeDto {
  id: number;
  member_id: number;
  from_service_id: number | null;
  from_service_name: string;
  to_service_id: number | null;
  to_service_name: string;
  paid_basis: number;
  unused_fraction: number;
  credit: number;
  new_charge: number;
  settlement: "upgrade" | "even" | "days" | "refund";
  amount_paid: number;
  amount_refunded: number;
  extra_days: number;
  period_start: string;
  period_value: number;
  transaction_id: number | null;
  refund_transaction_id: number | null;
  changed_by: string | null;
  created_at: string;
  start_mode: "today" | "original";
}

export async function memberChangePlan(
  memberId: number,
  input: {
    new_service_id: number;
    payment_method_id?: number | null;
    discount_code?: string | null;
    settlement?: "days" | "refund" | null;
    start?: "today" | "original";
  }
): Promise<PlanChangeDto> {
  return await invoke<PlanChangeDto>("api_member_change_plan", { memberId, input });
}

export async function memberPlanChanges(memberId: number): Promise<PlanChangeDto[]> {
  return await invoke<PlanChangeDto[]>("api_member_plan_changes", { memberId });
}

// ---------------------------------------------------------------------------
// Inventory API
// ---------------------------------------------------------------------------

/** Quantities are whole base units (bottles, not packs); packs exist only on screen. */
export interface InventoryUnits {
  unit_name: string;
  pack_name?: string | null;
  units_per_pack?: number | null;
}

export interface InventoryItemDto extends InventoryUnits {
  id: number;
  kind: "sellable" | "asset";
  name: string;
  sku?: string | null;
  unit_price: number;
  pack_price?: number | null;
  asset_location?: string | null;
  asset_condition?: string | null;
  asset_serial?: string | null;
  notes?: string | null;
  is_active: boolean;
  created_at: string;
  updated_at: string;
  store_qty: number;
  held_qty: number;
  pending_qty: number;
  sold_qty: number;
}

export interface InventoryItemInput {
  kind: "sellable" | "asset";
  name: string;
  sku?: string | null;
  unit_name?: string | null;
  pack_name?: string | null;
  units_per_pack?: number | null;
  unit_price?: number | null;
  pack_price?: number | null;
  asset_location?: string | null;
  asset_condition?: string | null;
  asset_serial?: string | null;
  notes?: string | null;
  is_active?: boolean;
}

export interface QtyInput {
  packs: number;
  units: number;
}

export interface HoldingDto extends InventoryUnits {
  item_id: number;
  item_name: string;
  unit_price: number;
  pack_price?: number | null;
  holder_user_id: number;
  holder_username?: string | null;
  qty_base: number;
  updated_at: string;
}

export type AssignmentStatus = "pending" | "accepted" | "rejected" | "cancelled";

export interface AssignmentDto extends InventoryUnits {
  id: number;
  item_id: number;
  item_name: string;
  kind: "assign" | "transfer";
  qty_base: number;
  entered_packs: number;
  entered_units: number;
  from_user_id?: number | null;
  from_username?: string | null;
  to_user_id: number;
  to_username?: string | null;
  created_by?: number | null;
  created_by_username?: string | null;
  status: AssignmentStatus;
  note?: string | null;
  created_at: string;
  responded_at?: string | null;
}

export interface StockCountDto extends InventoryUnits {
  id: number;
  item_id: number;
  item_name: string;
  holder_user_id: number;
  holder_username?: string | null;
  expected_qty_base: number;
  remaining_qty_base: number;
  sold_qty_base: number;
  unit_price: number;
  pack_price?: number | null;
  amount: number;
  payment_method_id?: number | null;
  payment_method_name?: string | null;
  transaction_id?: number | null;
  created_at: string;
  voided_at?: string | null;
  voided_by_username?: string | null;
  void_reason?: string | null;
}

export interface StockMovementDto extends InventoryUnits {
  id: number;
  item_id: number;
  item_name: string;
  type: string;
  qty_base: number;
  from_bucket: string;
  from_user_id?: number | null;
  from_username?: string | null;
  to_bucket: string;
  to_user_id?: number | null;
  to_username?: string | null;
  assignment_id?: number | null;
  count_id?: number | null;
  unit_price?: number | null;
  amount?: number | null;
  transaction_id?: number | null;
  actor_username?: string | null;
  reason?: string | null;
  created_at: string;
}

export interface HolderDto {
  id: number;
  username: string;
  role: string;
}

export interface ItemSalesDto extends InventoryUnits {
  item_id: number;
  item_name: string;
  sold_qty: number;
  amount: number;
  reports: number;
}

export interface InventoryListFilter {
  item_id?: number;
  user_id?: number;
  status?: string;
  movement_type?: string;
  start_date?: string;
  end_date?: string;
  include_voided?: boolean;
  limit?: number;
  offset?: number;
}

export async function inventoryItems(kind?: "sellable" | "asset", includeInactive = false): Promise<InventoryItemDto[]> {
  return await invoke<InventoryItemDto[]>("api_inventory_items", { kind, includeInactive });
}

export async function inventoryHolders(): Promise<HolderDto[]> {
  return await invoke<HolderDto[]>("api_inventory_holders");
}

/** Staff always get their own holdings; supervisors may ask for anyone, or everyone. */
export async function inventoryHoldings(holderUserId?: number): Promise<HoldingDto[]> {
  return await invoke<HoldingDto[]>("api_inventory_holdings", { holderUserId });
}

export async function inventoryAssignments(filter?: InventoryListFilter): Promise<AssignmentDto[]> {
  return await invoke<AssignmentDto[]>("api_inventory_assignments", { filter });
}

export async function inventoryPendingCount(): Promise<number> {
  return await invoke<number>("api_inventory_pending_count");
}

export async function inventoryCounts(filter?: InventoryListFilter): Promise<StockCountDto[]> {
  return await invoke<StockCountDto[]>("api_inventory_counts", { filter });
}

export async function inventoryMovements(filter?: InventoryListFilter): Promise<StockMovementDto[]> {
  return await invoke<StockMovementDto[]>("api_inventory_movements", { filter });
}

export async function inventorySales(startDate?: string, endDate?: string): Promise<ItemSalesDto[]> {
  return await invoke<ItemSalesDto[]>("api_inventory_sales", { startDate, endDate });
}

export async function inventoryVerify(): Promise<string[]> {
  return await invoke<string[]>("api_inventory_verify");
}

export async function inventoryItemCreate(input: InventoryItemInput): Promise<InventoryItemDto> {
  return await invoke<InventoryItemDto>("api_inventory_item_create", { input });
}

export async function inventoryItemUpdate(id: number, input: InventoryItemInput): Promise<InventoryItemDto> {
  return await invoke<InventoryItemDto>("api_inventory_item_update", { id, input });
}

export async function inventoryAddStock(itemId: number, qty: QtyInput, note?: string): Promise<StockMovementDto> {
  return await invoke<StockMovementDto>("api_inventory_add_stock", { itemId, qty, note });
}

export async function inventoryAdjust(
  itemId: number,
  direction: "in" | "out",
  qty: QtyInput,
  reason: string
): Promise<StockMovementDto> {
  return await invoke<StockMovementDto>("api_inventory_adjust", { itemId, direction, qty, reason });
}

export interface HandOverInput {
  item_id: number;
  to_user_id: number;
  qty: QtyInput;
  note?: string;
}

export async function inventoryAssign(input: HandOverInput): Promise<AssignmentDto> {
  return await invoke<AssignmentDto>("api_inventory_assign", { input });
}

export async function inventoryTransfer(input: HandOverInput): Promise<AssignmentDto> {
  return await invoke<AssignmentDto>("api_inventory_transfer", { input });
}

export async function inventoryRespond(assignmentId: number, accept: boolean): Promise<AssignmentDto> {
  return await invoke<AssignmentDto>("api_inventory_respond", { assignmentId, accept });
}

export async function inventoryCancel(assignmentId: number): Promise<AssignmentDto> {
  return await invoke<AssignmentDto>("api_inventory_cancel", { assignmentId });
}

/** No quantity returns everything the holder has of the item. */
export async function inventoryReturn(
  itemId: number,
  holderUserId: number,
  qty?: QtyInput,
  note?: string
): Promise<StockMovementDto> {
  return await invoke<StockMovementDto>("api_inventory_return", { itemId, holderUserId, qty, note });
}

/** Reports what is left; the difference from what was held is booked as sold. */
export async function inventoryReport(input: {
  item_id: number;
  expected_qty_base: number;
  remaining: QtyInput;
  payment_method_id?: number | null;
}): Promise<StockCountDto> {
  return await invoke<StockCountDto>("api_inventory_report", { input });
}

export async function inventoryVoid(countId: number, reason: string): Promise<StockCountDto> {
  return await invoke<StockCountDto>("api_inventory_void", { countId, reason });
}

/** Admin only: deletes a store entry added by mistake and undoes its effect. */
export async function inventoryMovementDelete(movementId: number): Promise<void> {
  return await invoke<void>("api_inventory_movement_delete", { movementId });
}

/** Admin only: deletes a product or asset that was never handed out or sold. */
export async function inventoryItemDelete(itemId: number): Promise<void> {
  return await invoke<void>("api_inventory_item_delete", { itemId });
}

// ---- Payroll (admin only) ----
// Pay is set up, calculated and paid on the website. This app collects what was paid
// and books each payment as a "Salaries & commissions" expense.

export interface PayoutLine {
  /** base | deduction | commission */
  kind: string;
  label: string;
  amount: number;
}

export interface PaidPayout {
  /** The website's payout id */
  id: number;
  staff_id: number;
  staff_name: string;
  /** YYYY-MM-DD, first and last day of the pay period */
  period_start: string;
  period_last: string;
  calculated_amount: number;
  lines: PayoutLine[];
  paid_amount: number;
  paid_date: string;
  payment_method: string | null;
  note: string | null;
  paid_by_name: string | null;
  paid_at: string | null;
  /** The "Salaries & commissions" expense it is booked as */
  transaction_id: number | null;
}

/** Payouts paid on the website: everyone's, or one member of staff's. */
export async function payrollPaid(staffId?: number): Promise<PaidPayout[]> {
  return await invoke<PaidPayout[]>("api_payroll_paid", { staffId: staffId ?? null });
}

/** Collects payouts paid on the website now; returns how many changed. */
export async function payrollCollectPaid(): Promise<number> {
  return await invoke<number>("api_payroll_collect_paid");
}

// ---- Online payments (renewals paid on the website through SantimPay) ----------

/** A renewal a member paid for online, waiting in the inbox or already decided. */
export interface OnlinePayment {
  id: number;
  reference: string;
  /** renewal | join (someone new, from the website) */
  kind: string;
  /** Empty for a join until it is applied and the member exists */
  member_id: number | null;
  member_name: string;
  /** A join's own number and email */
  contact_phone: string | null;
  email: string | null;
  potential_customer_cloud_id: number | null;
  service_id: number;
  service_name: string;
  service_period: number;
  amount: number;
  paid_via: string | null;
  phone_number: string | null;
  provider_txn_id: string | null;
  paid_at: string | null;
  /** waiting | applied | rejected | refunded */
  status: string;
  decided_by: string | null;
  decided_at: string | null;
  note: string | null;
  transaction_id: number | null;
  collected_at: string;
  member_status: string | null;
  member_end_date: string | null;
  /** The plan's price today; differs from amount when it changed after paying */
  current_price: number | null;
  has_queued_renewal: boolean;
  /** A join whose number already belongs to this member: likely a duplicate */
  phone_member: string | null;
}

export async function onlinePayments(status?: string): Promise<OnlinePayment[]> {
  return await invoke<OnlinePayment[]>("api_online_payments", { status: status ?? null });
}

/** Waiting to be applied, or rejected and not yet refunded. */
export async function onlinePaymentsWaiting(): Promise<number> {
  return await invoke<number>("api_online_payments_waiting");
}

/** Checks the website for new online payments now; returns how many arrived. */
export async function onlinePaymentsCollect(): Promise<number> {
  return await invoke<number>("api_online_payments_collect");
}

export async function onlinePaymentApply(id: number): Promise<OnlinePayment> {
  return await invoke<OnlinePayment>("api_online_payment_apply", { id });
}

export async function onlinePaymentReject(id: number, reason: string): Promise<OnlinePayment> {
  return await invoke<OnlinePayment>("api_online_payment_reject", { id, reason });
}

export async function onlinePaymentRefunded(id: number, note?: string): Promise<OnlinePayment> {
  return await invoke<OnlinePayment>("api_online_payment_refunded", { id, note: note ?? null });
}

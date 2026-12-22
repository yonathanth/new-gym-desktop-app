import ServicePicker from "./ServicePicker";
import { useEffect, useMemo, useState } from "react";
import { useSponsored } from "../hooks/useSponsored";
import { listen } from "@tauri-apps/api/event";
import type {
  MemberDto,
  CreateMemberInput,
  UpdateMemberInput,
  ServiceDto,
  PaymentMethodDto,
  PotentialCustomerDto,
} from "../api/tauri";
import {
  memberCreate,
  memberUpdate,
  serviceList,
  isGroupPlan,
  paymentMethodList,
  fingerprintEnrollRequest,
  healthMetricCreate,
  smsSendRegistrationWelcome,
  potentialCustomerConvert,
  settingsGet,
  additionalServiceList,
  memberSubscriptionCreate,
  type AdditionalServiceDto,
} from "../api/tauri";
import type { CreateHealthMetricInput } from "../api/tauri";

import { parseInputToISO, formatDateForInput, todayLocalISO } from "../utils/date";
import { useCalendar } from "../CalendarContext";
import LinkRelativesModal from "./LinkRelativesModal";
import TrainerSelect from "./TrainerSelect";
import { memberTrainerGet, memberTrainerLock, memberTrainerSet } from "../api/tauri";
import { membersOnPhone, type MemberOnPhoneDto } from "../api/tauri";
import {
  getHeardFromOptions,
  getMemberFieldsConfig,
  type OptionalMemberFieldsConfig,
} from "../utils/memberFieldsConfig";
import { useAddonSubscriptions } from "../utils/addonSubscriptionsConfig";
import AddonSelectModal from "./AddonSelectModal";
import DiscountSelector from "./DiscountSelector";
import AccessMethodsManager from "./AccessMethodsManager";
import { useActiveAccessDevice } from "../utils/accessDevice";
import type { CalculateDiscountResult } from "../api/tauri";
import { useAuth } from "../AuthContext";
import { useSmsOptions } from "../hooks/useSmsOptions";

function toRfc3339Utc(dateInput: string | null): string | null {
  if (!dateInput) return null;
  // Expect yyyy-MM-dd; send midnight UTC
  return `${dateInput}T00:00:00Z`;
}

export default function MemberModal({
  open,
  onClose,
  initial,
  potentialCustomer,
  onSaved,
}: {
  open: boolean;
  onClose: () => void;
  initial?: MemberDto | null;
  /** When provided, modal acts as "Convert to Member" with name/phone pre-filled and disabled */
  potentialCustomer?: PotentialCustomerDto | null;
  onSaved?: (m: MemberDto) => void;
}) {
  // Sponsored offerings are marked; only those allowed can pick one (the backend checks too).
  const { isSponsored, blocked: sponsoredBlocked } = useSponsored();
  const [fullName, setFullName] = useState("");
  const [phone, setPhone] = useState("");
  const [serviceId, setServiceId] = useState<number | "">("");
  const [appliedDiscount, setAppliedDiscount] = useState<CalculateDiscountResult | null>(null);
  // Add mode: allow activation choice and optional start date
  const [activateNow, setActivateNow] = useState<boolean>(false);
  // Someone can pay on the day they sign up and still start later. Until now that
  // money went unrecorded until activation, landing in the wrong day and often the
  // wrong month. On by default: most people pay when they sign up, and activation
  // will not charge them a second time if they did.
  const [recordPayment, setRecordPayment] = useState<boolean>(true);
  /** Money changes hands now, whether or not the member starts today. */
  const collectingPayment = activateNow || recordPayment;
  const [services, setServices] = useState<ServiceDto[]>([]);
  const [hasGroupPlans, setHasGroupPlans] = useState(false);
  const [paymentMethods, setPaymentMethods] = useState<PaymentMethodDto[]>([]);
  const [paymentMethodId, setPaymentMethodId] = useState<number | "">("");
  const [registrationFeeAmount, setRegistrationFeeAmount] = useState<string>("200");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [subscriptionStart, setSubscriptionStart] = useState<string>("");
  const [usageCount, setUsageCount] = useState<string>("");
  // Why the plan, start date or visit count was changed by hand (admins and supervisors).
  const [changeReason, setChangeReason] = useState<string>("");
  const [activationError, setActivationError] = useState<string | null>(null);
  const [includesTrainer, setIncludesTrainer] = useState(false);
  const [trainerAddOnAmount, setTrainerAddOnAmount] = useState<string>("0");

  // Member demographics
  const [dateOfBirth, setDateOfBirth] = useState<string>("");
  const [gender, setGender] = useState<string>("");
  const [bloodType, setBloodType] = useState<string>("");
  const [age, setAge] = useState<string>("");
  const [height, setHeight] = useState<string>("");
  const [telegramUsername, setTelegramUsername] = useState<string>("");
  const [remark, setRemark] = useState<string>("");
  const [objective, setObjective] = useState<string>("");
  const [heardFrom, setHeardFrom] = useState<string>("");
  const [heardFromOptions, setHeardFromOptions] = useState<string[]>(getHeardFromOptions);

  // Frozen edit fields
  const [freezeDuration, setFreezeDuration] = useState<string>("");
  const [freezeStart, setFreezeStart] = useState<string>("");
  const [freezeReason, setFreezeReason] = useState<string>("");

  // Fingerprint enrollment fields
  const [fingerprintTemplate, setFingerprintTemplate] = useState<string | null>(
    null
  );
  const [clearFingerprintRequested, setClearFingerprintRequested] =
    useState(false);
  const { terminalSelected } = useActiveAccessDevice();
  // The plan, start date and visit count decide how many days a member has paid for;
  // on an existing member each needs its own permission.
  const { can } = useAuth();
  const lockPlan = !!initial && !can("members.plan.change");
  const lockStart = !!initial && !can("members.start_date.change");
  const lockVisits = !!initial && !can("members.override");
  const lockedParts = [lockPlan && "plan", lockStart && "start date", lockVisits && "visit count"].filter(
    Boolean
  ) as string[];
  // Registration happens first, enrolment second. The device user record needs the
  // member id, and credentials are then registered one at a time under the
  // operator's control rather than queued up in advance.
  const [enrollTarget, setEnrollTarget] = useState<{ id: number; name: string } | null>(null);
  // The member's own trainer (optional), and what it was when the form opened, so an
  // edit only writes it when it actually changed.
  const [trainerStaffId, setTrainerStaffId] = useState<number | null>(null);
  const [initialTrainerId, setInitialTrainerId] = useState<number | null>(null);
  // A running personal-training add-on holds the trainer until its last day.
  const [trainerLock, setTrainerLock] = useState<{ name: string; until: string } | null>(null);

  useEffect(() => {
    if (!open) return;
    setTrainerLock(null);
    if (!initial) {
      setTrainerStaffId(null);
      setInitialTrainerId(null);
      return;
    }
    let cancelled = false;
    Promise.all([memberTrainerGet(initial.id), memberTrainerLock(initial.id).catch(() => null)])
      .then(([t, until]) => {
        if (cancelled) return;
        setTrainerStaffId(t?.id ?? null);
        setInitialTrainerId(t?.id ?? null);
        setTrainerLock(t && until ? { name: t.full_name, until } : null);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [open, initial?.id]);
  // After a save, the member whose shared phone number is being asked about, and
  // where to go once that is answered.
  const [relativesTarget, setRelativesTarget] = useState<{
    id: number;
    name: string;
    phone: string;
    then: "enroll" | "close";
  } | null>(null);
  // Others already on the number being typed, shown under the field as a heads-up.
  const [phoneMatches, setPhoneMatches] = useState<MemberOnPhoneDto[]>([]);

  useEffect(() => {
    const value = phone.trim();
    if (!/^0[79]\d{8}$/.test(value)) {
      setPhoneMatches([]);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      try {
        const found = await membersOnPhone(value, initial?.id);
        if (!cancelled) setPhoneMatches(found);
      } catch {
        /* a hint only; saving does not depend on it */
      }
    }, 300);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [phone, initial?.id]);
  const [enrollingFingerprint, setEnrollingFingerprint] = useState(false);
  const [enrollmentStatus, setEnrollmentStatus] = useState<string>("");
  const [enrollmentError, setEnrollmentError] = useState<string | null>(null);

  // Send welcome SMS on registration
  const [sendWelcomeSms, setSendWelcomeSms] = useState(false);

  // Health metrics fields (optional, for registration only)
  const [showHealthMetrics, setShowHealthMetrics] = useState(false);
  const [weight, setWeight] = useState<string>("");
  const [bmi, setBmi] = useState<string>("");
  const [bodyFatPercent, setBodyFatPercent] = useState<string>("");
  const [heartRate, setHeartRate] = useState<string>("");
  const [muscleMass, setMuscleMass] = useState<string>("");
  const [leanBodyMass, setLeanBodyMass] = useState<string>("");
  const [boneMass, setBoneMass] = useState<string>("");
  const [skeletalMuscleMass, setSkeletalMuscleMass] = useState<string>("");
  const [visceralFat, setVisceralFat] = useState<string>("");
  const [subcutaneousFatPercent, setSubcutaneousFatPercent] = useState<string>("");
  const [proteinPercent, setProteinPercent] = useState<string>("");
  const [bmr, setBmr] = useState<string>("");
  const [bodyAge, setBodyAge] = useState<string>("");
  const [bodyType, setBodyType] = useState<string>("");

  // Status change notification
  const [statusChangeNotification, setStatusChangeNotification] = useState<{
    title: string;
    message: string;
    type: string;
  } | null>(null);

  // Optional Add-On Subscriptions during registration
  const addonSubscriptionsEnabled = useAddonSubscriptions();
  const [availableAddons, setAvailableAddons] = useState<AdditionalServiceDto[]>([]);
  const [selectedAddonIds, setSelectedAddonIds] = useState<number[]>([]);
  const [customizingAddonId, setCustomizingAddonId] = useState<number | null>(null);
  const [addonSelectModalOpen, setAddonSelectModalOpen] = useState(false);

  // Per picked add-on. Dates and price come from the chosen variant, so the only
  // thing "Manage" changes is the payment method for that one payment.
  interface AddonCustomConfig {
    variantId?: number;
    paymentMethodId?: number | null;
    trainerId?: number | null;
  }
  const [addonCustomMap, setAddonCustomMap] = useState<Record<number, AddonCustomConfig>>({});

  // Pre-save Confirmation Modal
  const [showPreSaveConfirm, setShowPreSaveConfirm] = useState(false);

  const { mode } = useCalendar();
  const calendar = useMemo(() => ({ calendar: mode as "gc" | "et" }), [mode]);

  const [fieldsConfig, setFieldsConfig] = useState<OptionalMemberFieldsConfig>(getMemberFieldsConfig());

  useEffect(() => {
    if (open) {
      setFieldsConfig(getMemberFieldsConfig());
      setHeardFromOptions(getHeardFromOptions());
    }
  }, [open]);

  // Determine visibility of each optional field
  const showDateOfBirth = fieldsConfig.dateOfBirth || Boolean(initial?.date_of_birth);
  const showGender = fieldsConfig.gender || Boolean(initial?.gender);
  const showBloodType = fieldsConfig.bloodType || Boolean(initial?.blood_type);
  const showAge = fieldsConfig.age || (initial?.age !== null && initial?.age !== undefined);
  const showHeight = fieldsConfig.height || Boolean(initial?.height);
  const showTelegram = fieldsConfig.telegramUsername || Boolean(initial?.telegram_username);
  const showObjective = fieldsConfig.objective || Boolean(initial?.objective);
  const showHeardFrom = fieldsConfig.heardFrom || Boolean(initial?.heard_from);
  const showRemark = fieldsConfig.remark || Boolean(initial?.remark);
  const showFingerprint = fieldsConfig.fingerprint || Boolean(initial?.fingerprint_template);
  const showHealthMetricsSection = !initial && fieldsConfig.healthMetrics;
  const showTrainerOption = fieldsConfig.trainer;
  const showRegistrationFeeOption = fieldsConfig.registrationFee;
  const smsOptions = useSmsOptions(open);
  // Settings → SMS decides whether the box shows; when it does, it starts ticked.
  const showWelcomeSmsOption = !initial && smsOptions.welcome;
  useEffect(() => {
    if (open) setSendWelcomeSms(smsOptions.welcome);
  }, [open, smsOptions.welcome]);

  useEffect(() => {
    if (!open) return;
    (async () => {
      try {
        const [list, pmList] = await Promise.all([
          serviceList(),
          paymentMethodList(),
        ]);
        // Group plans are started from the Groups page, where the whole group pays
        // together; a member already on one keeps it here so an edit does not drop it.
        setHasGroupPlans(list.some((s) => s.status === "active" && isGroupPlan(s)));
        setServices(
          list.filter(
            (s) => s.status === "active" && (!isGroupPlan(s) || s.id === initial?.service_id)
          )
        );
        const activePms = pmList.filter((pm) => pm.is_active);
        setPaymentMethods(activePms);
        if (activePms.length > 0) {
          setPaymentMethodId((prev) => (prev === "" ? activePms[0].id : prev));
        }
      } catch {}
    })();
  }, [open]);

  useEffect(() => {
    if (!open) return;
    if (initial && !potentialCustomer) {
      setIncludesTrainer(false);
      setTrainerAddOnAmount("0");
      return;
    }
    (async () => {
      try {
        const s = await settingsGet();
        setTrainerAddOnAmount(String(s.trainer_add_on_default_amount ?? 0));
        setRegistrationFeeAmount(String(s.registration_fee_default_amount ?? 200));
      } catch {
        setTrainerAddOnAmount("0");
        setRegistrationFeeAmount("200");
      }
      setIncludesTrainer(false);
    })();
  }, [open, initial, potentialCustomer]);

  useEffect(() => {
    if (potentialCustomer) {
      setFullName(potentialCustomer.full_name);
      setPhone(potentialCustomer.phone_number);
      setServiceId(
        potentialCustomer.service_id !== null && potentialCustomer.service_id !== undefined
          ? potentialCustomer.service_id
          : ""
      );
      setActivateNow(false);
      setSubscriptionStart(
        mode === "gc" ? todayLocalISO() : formatDateForInput(new Date(), { calendar: mode as "gc" | "et" })
      );
      setPaymentMethodId("");
      setRegistrationFeeAmount("200");
      setDateOfBirth("");
      setGender("");
      setBloodType("");
      setAge(potentialCustomer.age != null ? String(potentialCustomer.age) : "");
      setHeight(potentialCustomer.height || "");
      setTelegramUsername(potentialCustomer.telegram_username || "");
      setRemark(potentialCustomer.remark || "");
      setObjective(potentialCustomer.objective || "");
      setHeardFrom("");
      setFingerprintTemplate(null);
      setClearFingerprintRequested(false);
      setShowHealthMetrics(false);
      setWeight("");
      setBmi("");
      setBodyFatPercent("");
      setHeartRate("");
      setMuscleMass("");
      setLeanBodyMass("");
      setBoneMass("");
      setSkeletalMuscleMass("");
      setVisceralFat("");
      setSubcutaneousFatPercent("");
      setProteinPercent("");
      setBmr("");
      setBodyAge("");
      setBodyType("");
      setEnrollmentError(null);
      setEnrollmentStatus("");
      setEnrollingFingerprint(false);
    } else if (initial) {
      setFullName(initial.full_name);
      setPhone(initial.phone_number);
      setServiceId(
        initial.service_id !== null && initial.service_id !== undefined
          ? initial.service_id
          : ""
      );
      setUsageCount(String(initial.subscription_used_count ?? 0));
      setChangeReason("");

      // Set date of birth and gender
      const rawDob = initial.date_of_birth?.slice(0, 10) || "";
      setDateOfBirth(
        rawDob
          ? mode === "gc"
            ? rawDob
            : formatDateForInput(rawDob, calendar)
          : ""
      );
      setGender(initial.gender || "");
      setBloodType(initial.blood_type || "");
      setAge(initial.age != null ? String(initial.age) : "");
      setHeight(initial.height || "");
      setTelegramUsername(initial.telegram_username || "");
      setRemark(initial.remark || "");
      setObjective(initial.objective || "");
      setHeardFrom(initial.heard_from || "");

      // Reset fingerprint states - don't set to "enrolled" string!
      setFingerprintTemplate(null);
      setClearFingerprintRequested(false);

      // edit mode: start prefilled; activation toggle hidden
      // Pre-fill respecting calendar mode
      const rawStart = initial.subscription_start_date?.slice(0, 10) || "";
      setSubscriptionStart(
        rawStart
          ? mode === "gc"
            ? rawStart
            : formatDateForInput(rawStart, calendar)
          : ""
      );
      if (initial.status === "frozen") {
        setFreezeDuration(initial.freeze_duration_requested?.toString() || "");
        const rawFreeze = initial.frozen_start_date?.slice(0, 10) || "";
        setFreezeStart(
          rawFreeze
            ? mode === "gc"
              ? rawFreeze
              : formatDateForInput(rawFreeze, calendar)
            : ""
        );
        setFreezeReason(initial.frozen_reason || "");
      } else {
        setFreezeDuration("");
        setFreezeStart("");
        setFreezeReason("");
      }
    } else {
      setFullName("");
      setPhone("");
      setServiceId("");
      setUsageCount("");
      setActivateNow(false);
      setSubscriptionStart("");
      setFreezeDuration("");
      setFreezeStart("");
      setFreezeReason("");
      setFingerprintTemplate(null);
      setClearFingerprintRequested(false);
      setPaymentMethodId("");
      setRegistrationFeeAmount("200");
      setDateOfBirth("");
      setGender("");
      setBloodType("");
      setAge("");
      setHeight("");
      setTelegramUsername("");
      setRemark("");
      setObjective("");
      setHeardFrom("");
      setShowHealthMetrics(false);
      setWeight("");
      setBmi("");
      setBodyFatPercent("");
      setHeartRate("");
      setMuscleMass("");
      setLeanBodyMass("");
      setBoneMass("");
      setSkeletalMuscleMass("");
      setVisceralFat("");
      setSubcutaneousFatPercent("");
      setProteinPercent("");
      setBmr("");
      setBodyAge("");
      setBodyType("");

      // Load active add-ons for registration
      additionalServiceList(undefined, "active").then(setAvailableAddons).catch(console.error);
      setSelectedAddonIds([]);
      setAddonCustomMap({});
      setCustomizingAddonId(null);
      setShowPreSaveConfirm(false);
    }
    // Reset fingerprint enrollment state
    setEnrollmentError(null);
    setEnrollmentStatus("");
    setEnrollingFingerprint(false);
  }, [initial, potentialCustomer, open, mode]);

  // Listen for fingerprint enrollment events
  useEffect(() => {
    if (!open) return;

    let unlistenEnrollResult: (() => void) | null = null;
    let unlistenEnrollError: (() => void) | null = null;
    let unlistenEnrollProgress: (() => void) | null = null;

    (async () => {
      try {
        unlistenEnrollResult = await listen<{
          id: number;
          template: string;
          quality: number;
        }>("fingerprint:enroll_result", (event) => {
          const data = event.payload;
          setFingerprintTemplate(data.template);
          // If user had previously requested to clear, cancel that now that we have a fresh template
          setClearFingerprintRequested(false);
          setEnrollmentStatus(
            `Fingerprint enrolled successfully (quality: ${data.quality}%)`
          );
          setEnrollingFingerprint(false);
          setEnrollmentError(null);
        });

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
            const data = event.payload;
            setEnrollmentStatus(
              `Scanning step ${data.step} of ${data.total}...`
            );
            setEnrollmentError(null);
          }
        );
      } catch (e) {
        console.error("Failed to set up fingerprint event listeners:", e);
      }
    })();

    return () => {
      unlistenEnrollResult?.();
      unlistenEnrollError?.();
      unlistenEnrollProgress?.();
    };
  }, [open]);

  // Listen for status change notifications
  useEffect(() => {
    if (!open) return;

    let unlistenStatusChange: (() => void) | null = null;

    (async () => {
      try {
        unlistenStatusChange = await listen<{
          title: string;
          message: string;
          type: string;
        }>("member:status_changed", (event) => {
          setStatusChangeNotification(event.payload);
          // Auto-hide after 5 seconds
          setTimeout(() => {
            setStatusChangeNotification(null);
          }, 5000);
        });
      } catch (e) {
        console.error("Failed to set up status change listener:", e);
      }
    })();

    return () => {
      unlistenStatusChange?.();
    };
  }, [open]);

  // Validate activation feasibility when toggled or inputs change
  useEffect(() => {
    // "Activate now" already books the income, so the pending-only tick is reset
    // rather than left on. It returns to its default when the box is cleared.
    setRecordPayment(!activateNow);
  }, [activateNow]);

  useEffect(() => {
    if (!activateNow) {
      setActivationError(null);
      return;
    }
    const svc = services.find((s) => s.id === serviceId);
    if (!svc) {
      setActivationError("Select a service to activate.");
      return;
    }
    const isoGc = subscriptionStart
      ? parseInputToISO(subscriptionStart, calendar)
      : null;
    const start = isoGc ? new Date(`${isoGc}T00:00:00Z`) : new Date();
    const now = new Date();
    const end = new Date(start.getTime() + svc.period * 24 * 60 * 60 * 1000);
    const remainingDays = Math.floor(
      (end.getTime() - now.getTime()) / (24 * 60 * 60 * 1000)
    );
    const usageLeft = svc.max_usage_count ?? Number.POSITIVE_INFINITY;
    const minLeft = Math.min(remainingDays, usageLeft);
    if (minLeft <= 0) {
      setActivationError(
        "Cannot activate: subscription would be inactive immediately."
      );
    } else {
      setActivationError(null);
    }
  }, [activateNow, subscriptionStart, serviceId, services, calendar]);

  useEffect(() => {
    if (!activateNow) {
      setIncludesTrainer(false);
    }
  }, [activateNow]);

  const title = useMemo(
    () =>
      potentialCustomer
        ? "Convert to Member"
        : initial
          ? "Edit Member"
          : "Add New Member",
    [initial, potentialCustomer]
  );

  // The start date as the form first showed it, in the form's calendar.
  const initialStartInput = (() => {
    const raw = initial?.subscription_start_date?.slice(0, 10) || "";
    if (!raw) return "";
    return mode === "gc" ? raw : formatDateForInput(raw, calendar);
  })();
  // Whether this edit moves the member's period by hand, which needs a reason.
  const periodEdited =
    !!initial &&
    ((typeof serviceId === "number" && serviceId !== initial.service_id) ||
      (subscriptionStart !== "" && subscriptionStart !== initialStartInput) ||
      (usageCount.trim() !== "" && Number(usageCount) !== (initial.subscription_used_count ?? 0)));

  const selectedService = useMemo(() => {
    if (!serviceId || typeof serviceId !== "number") return null;
    return services.find((s) => s.id === serviceId) || null;
  }, [serviceId, services]);

  const defaultMembershipDates = useMemo(() => {
    // Today at the gym, as midnight UTC like every saved date. The current moment read
    // back as UTC would be yesterday between midnight and 3 a.m.
    let startD = new Date(`${todayLocalISO()}T00:00:00Z`);
    if (subscriptionStart) {
      const iso = parseInputToISO(subscriptionStart, calendar);
      if (iso) startD = new Date(iso);
    }
    const days = selectedService?.period || 30;
    const endD = new Date(startD.getTime() + days * 24 * 60 * 60 * 1000);

    return {
      startDateInput: formatDateForInput(startD, calendar),
      endDateInput: formatDateForInput(endD, calendar),
      startIso: startD.toISOString().slice(0, 10),
      endIso: endD.toISOString().slice(0, 10),
    };
  }, [subscriptionStart, selectedService, calendar]);

  const updateAddonCustomConfig = (addonId: number, partial: Partial<AddonCustomConfig>) => {
    setAddonCustomMap((prev) => ({
      ...prev,
      [addonId]: {
        ...prev[addonId],
        ...partial,
      },
    }));
  };

  /**
   * What a picked add-on will be sold as: its chosen variant (the first on sale if
   * none was picked), starting with the membership and ending after the variant's
   * period, at the variant's price, paid with the form's payment method unless it
   * was changed for this add-on under Manage.
   */
  const addonPlan = (a: AdditionalServiceDto) => {
    const active = (a.variants ?? []).filter((v) => v.status === "active");
    const custom = addonCustomMap[a.id];
    const variant = active.find((v) => v.id === custom?.variantId) ?? active[0] ?? null;
    const startD = new Date(`${defaultMembershipDates.startIso}T00:00:00Z`);
    const endD = new Date(startD.getTime() + (variant?.period_days ?? 30) * 24 * 60 * 60 * 1000);
    const price = variant ? variant.price : a.is_free ? 0 : a.price;
    const formPm = paymentMethodId ? Number(paymentMethodId) : null;
    const pmId = custom?.paymentMethodId !== undefined ? custom.paymentMethodId : formPm;
    return {
      active,
      variant,
      price,
      pmId,
      pmOverridden: custom?.paymentMethodId !== undefined && custom.paymentMethodId !== formPm,
      trainerId: custom?.trainerId ?? null,
      startIso: `${defaultMembershipDates.startIso}T00:00:00Z`,
      startDateInput: formatDateForInput(startD, calendar),
      endDateInput: formatDateForInput(endD, calendar),
    };
  };

  const confirmationBreakdown = useMemo(() => {
    const memPrice = selectedService ? Number(selectedService.price) : 0;
    const discountAmount = appliedDiscount ? appliedDiscount.discount_amount : 0;
    const discountedMemPrice = Math.max(0, memPrice - discountAmount);
    const regFee = showRegistrationFeeOption ? (parseFloat(registrationFeeAmount) || 0) : 0;
    const trainerFee = showTrainerOption && includesTrainer ? (parseFloat(trainerAddOnAmount) || 0) : 0;

    const addonsList = selectedAddonIds
      .map((id) => {
        const addon = availableAddons.find((a) => a.id === id);
        if (!addon) return null;
        const plan = addonPlan(addon);
        const pmName = paymentMethods.find((p) => p.id === plan.pmId)?.name || "Default";
        return {
          id: addon.id,
          name: plan.variant ? `${addon.name} · ${plan.variant.name}` : addon.name,
          category: addon.category,
          price: plan.price,
          is_free: plan.price === 0,
          startDateInput: plan.startDateInput,
          endDateInput: plan.endDateInput,
          paymentMethodName: pmName,
        };
      })
      .filter(Boolean) as {
        id: number;
        name: string;
        category: string;
        price: number;
        is_free: boolean;
        startDateInput: string;
        endDateInput: string;
        paymentMethodName: string;
      }[];

    const addonsTotal = addonsList.reduce((acc, a) => acc + a.price, 0);
    const totalAmount = (collectingPayment ? discountedMemPrice + regFee + trainerFee : 0) + addonsTotal;
    const primaryPmName = paymentMethods.find((p) => p.id === Number(paymentMethodId))?.name || "Not specified";

    return {
      memberName: fullName.trim(),
      phone: phone.trim(),
      serviceName: selectedService?.name || "None",
      servicePrice: memPrice,
      regFee,
      trainerFee,
      addonsList,
      addonsTotal,
      totalAmount,
      primaryPmName,
    };
  }, [
    fullName,
    phone,
    selectedService,
    showRegistrationFeeOption,
    registrationFeeAmount,
    showTrainerOption,
    includesTrainer,
    trainerAddOnAmount,
    selectedAddonIds,
    availableAddons,
    addonCustomMap,
    defaultMembershipDates,
    paymentMethodId,
    paymentMethods,
    activateNow,
  ]);

  if (!open) return null;

  async function handleFingerprintEnroll() {
    setEnrollingFingerprint(true);
    setEnrollmentError(null);
    setEnrollmentStatus("Starting fingerprint enrollment...");

    try {
      const success = await fingerprintEnrollRequest();
      if (!success) {
        setEnrollmentError(
          "Failed to start fingerprint enrollment. Please check if the scanner is connected."
        );
        setEnrollingFingerprint(false);
        setEnrollmentStatus("");
      }
    } catch (e: any) {
      setEnrollmentError(
        e?.message || "Failed to start fingerprint enrollment"
      );
      setEnrollingFingerprint(false);
      setEnrollmentStatus("");
    }
  }

  function clearFingerprint() {
    setFingerprintTemplate(null);
    setClearFingerprintRequested(true);
    setEnrollmentStatus("");
    setEnrollmentError(null);
  }

  async function handleSave() {
    setSaving(true);
    setError(null);
    try {
      // Basic field validation
      if (!/^(09|07)\d{8}$/.test(phone)) {
        setError("Phone must start with 09 or 07 and be 10 digits");
        return;
      }
      if (!fullName.trim()) {
        setError("Full name is required");
        return;
      }
      if (serviceId === "" || typeof serviceId !== "number") {
        setError("Please select a service");
        return;
      }

      // Date validation respecting calendar mode
      const parsedStartIso = subscriptionStart
        ? parseInputToISO(subscriptionStart, calendar)
        : null;
      if (subscriptionStart && !parsedStartIso) {
        setError(
          mode === "gc"
            ? "Invalid date. Use yyyy-MM-dd."
            : "Invalid EC date. Use yyyy-MM-dd in Ethiopian calendar."
        );
        return;
      }

      const parsedFreezeIso = freezeStart
        ? parseInputToISO(freezeStart, calendar)
        : null;
      if (freezeStart && !parsedFreezeIso) {
        setError(
          mode === "gc"
            ? "Invalid freeze start date. Use yyyy-MM-dd."
            : "Invalid EC freeze start date. Use yyyy-MM-dd in Ethiopian calendar."
        );
        return;
      }
      if (potentialCustomer) {
        // Convert potential customer to member
        if (activateNow && activationError) {
          setError(activationError);
          setSaving(false);
          return;
        }
        const feeParsed = parseFloat(registrationFeeAmount);
        const registrationFee =
          showRegistrationFeeOption && Number.isFinite(feeParsed) && feeParsed >= 0 ? feeParsed : 0;
        const trainerParsed = parseFloat(trainerAddOnAmount);
        const trainerAmt =
          showTrainerOption && activateNow && Number.isFinite(trainerParsed) && trainerParsed >= 0
            ? trainerParsed
            : 0;
        const created = await potentialCustomerConvert({
          potential_customer_id: potentialCustomer.id,
          service_id: serviceId as number,
          subscription_start_date: parsedStartIso ? toRfc3339Utc(parsedStartIso) as string : undefined,
          payment_method_id: collectingPayment && typeof paymentMethodId === "number" ? paymentMethodId : undefined,
          status: activateNow ? "active" : "pending",
          record_payment: collectingPayment,
          blood_type: bloodType || null,
          fingerprint_template: fingerprintTemplate
            ? Array.from(atob(fingerprintTemplate), (c) => c.charCodeAt(0))
            : null,
          date_of_birth: dateOfBirth ? toRfc3339Utc(parseInputToISO(dateOfBirth, calendar)) : null,
          gender: gender || null,
          registration_fee_amount: collectingPayment ? registrationFee : 0,
          includes_trainer: collectingPayment && showTrainerOption ? (trainerAmt > 0) : false,
          trainer_add_on_amount: collectingPayment && showTrainerOption ? trainerAmt : 0,
          age: age.trim() ? parseInt(age, 10) : null,
          height: height.trim() || null,
          telegram_username: telegramUsername.trim() || null,
          remark: remark.trim() || null,
          objective: objective || null,
          heard_from: heardFrom || null,
        });
        // Send welcome SMS if checkbox checked
        if (showWelcomeSmsOption && sendWelcomeSms) {
          try {
            await smsSendRegistrationWelcome(created.id);
          } catch (e: unknown) {
            const err = e as { message?: string; data?: unknown };
            const msg = err?.message ?? (typeof err?.data === "string" ? err.data : JSON.stringify(err?.data ?? e));
            console.error("[SMS] Welcome send failed:", msg, "raw:", e);
          }
        }
        // If health metrics provided, create health metric entry
        if (showHealthMetrics && (weight || bmi || bodyFatPercent || muscleMass || leanBodyMass || boneMass || skeletalMuscleMass || visceralFat || subcutaneousFatPercent || proteinPercent || bmr || bodyAge || bodyType || heartRate)) {
          try {
            const healthMetricInput: CreateHealthMetricInput = {
              member_id: created.id,
              measured_at: null,
              weight: weight ? parseFloat(weight) : null,
              bmi: bmi ? parseFloat(bmi) : null,
              body_fat_percent: bodyFatPercent ? parseFloat(bodyFatPercent) : null,
              heart_rate: heartRate ? parseInt(heartRate, 10) : null,
              muscle_mass: muscleMass ? parseFloat(muscleMass) : null,
              lean_body_mass: leanBodyMass ? parseFloat(leanBodyMass) : null,
              bone_mass: boneMass ? parseFloat(boneMass) : null,
              skeletal_muscle_mass: skeletalMuscleMass ? parseFloat(skeletalMuscleMass) : null,
              visceral_fat: visceralFat ? parseInt(visceralFat, 10) : null,
              subcutaneous_fat_percent: subcutaneousFatPercent ? parseFloat(subcutaneousFatPercent) : null,
              protein_percent: proteinPercent ? parseFloat(proteinPercent) : null,
              bmr: bmr ? parseInt(bmr, 10) : null,
              body_age: bodyAge ? parseInt(bodyAge, 10) : null,
              body_type: bodyType || null,
            };
            await healthMetricCreate(healthMetricInput);
          } catch (healthMetricError: any) {
            console.error("Failed to create health metric during conversion", healthMetricError);
          }
        }
        if (trainerStaffId != null) {
          await memberTrainerSet(created.id, trainerStaffId).catch(() => {});
        }
        window.dispatchEvent(new CustomEvent("members:refresh"));
        onSaved?.(created);
        setRelativesTarget({
          id: created.id,
          name: created.full_name,
          phone: created.phone_number,
          then: terminalSelected ? "enroll" : "close",
        });
      } else if (initial) {
        // Usage count validation (edit mode only)
        if (usageCount.trim() === "") {
          setError("Usage count is required");
          return;
        }
        const parsedUsage = Number(usageCount);
        if (!Number.isInteger(parsedUsage) || parsedUsage < 0) {
          setError("Usage count must be a non-negative integer");
          return;
        }
        if (periodEdited && !changeReason.trim()) {
          setError("Give a reason for changing the plan, start date or visit count.");
          return;
        }
        // Determine fingerprint template value
        let finalFingerprintTemplate;
        if (clearFingerprintRequested) {
          finalFingerprintTemplate = []; // Empty array signals "clear to null"
        } else if (fingerprintTemplate) {
          finalFingerprintTemplate = Array.from(
            atob(fingerprintTemplate),
            (c) => c.charCodeAt(0)
          );
        } else {
          finalFingerprintTemplate = initial.fingerprint_template || null;
        }

        const basePayload: UpdateMemberInput = {
          full_name: fullName.trim(),
          phone_number: phone.trim(),
          // Preserve existing email if not changed
          email: initial.email || null,
          // Preserve existing profile image if not changed
          profile_image_url: initial.profile_image_url || null,
          // Handle fingerprint template properly
          fingerprint_template: finalFingerprintTemplate,
          freeze_duration_requested:
            initial.status === "frozen"
              ? freezeDuration
                ? Number(freezeDuration)
                : initial.freeze_duration_requested
              : null,
          frozen_start_date:
            initial.status === "frozen"
              ? freezeStart
                ? toRfc3339Utc(parsedFreezeIso)
                : initial.frozen_start_date
              : null,
          frozen_reason:
            initial.status === "frozen"
              ? freezeReason.trim()
                ? freezeReason.trim()
                : initial.frozen_reason
              : null,
          date_of_birth: dateOfBirth ? toRfc3339Utc(parseInputToISO(dateOfBirth, calendar)) as any : initial.date_of_birth || null,
          gender: gender || initial.gender || null,
          blood_type: bloodType || initial.blood_type || null,
          age: age.trim() ? parseInt(age, 10) : initial.age ?? null,
          height: height.trim() || initial.height || null,
          telegram_username: telegramUsername.trim() || initial.telegram_username || null,
          remark: remark.trim() || initial.remark || null,
          objective: objective || initial.objective || null,
          heard_from: heardFrom,
        };

        // Only include service_id if it actually changed
        const serviceChanged =
          typeof serviceId === "number" && serviceId !== initial.service_id;
        if (serviceChanged) {
          (basePayload as any).service_id = serviceId as number;
        }

        // Only include subscription_start_date if it actually changed
        const startChanged =
          (subscriptionStart || initialStartInput) &&
          subscriptionStart !== initialStartInput;
        if (startChanged) {
          (basePayload as any).subscription_start_date = toRfc3339Utc(
            parsedStartIso
          ) as any;
        }

        // Only include subscription_used_count if it changed
        const currentUsed = initial.subscription_used_count ?? 0;
        const parsedUsed = Number(usageCount);
        if (Number.isInteger(parsedUsed) && parsedUsed !== currentUsed) {
          (basePayload as any).subscription_used_count = parsedUsed;
        }

        if (periodEdited) {
          basePayload.change_reason = changeReason.trim();
        }

        const updated = await memberUpdate(initial.id, basePayload);
        if (trainerStaffId !== initialTrainerId) {
          await memberTrainerSet(initial.id, trainerStaffId);
        }

        // Dispatch refresh event first, then call onSaved and close
        window.dispatchEvent(new CustomEvent("members:refresh"));
        onSaved?.(updated);

        if (updated.phone_number.trim() !== (initial.phone_number ?? "").trim()) {
          setRelativesTarget({
            id: updated.id,
            name: updated.full_name,
            phone: updated.phone_number,
            then: "close",
          });
          return;
        }
      } else {
        // If activating or has add-ons selected, prompt with confirmation modal
        if (!showPreSaveConfirm && (activateNow || selectedAddonIds.length > 0)) {
          if (activateNow && activationError) {
            setError(activationError);
            setSaving(false);
            return;
          }
          if (!paymentMethodId && confirmationBreakdown.totalAmount > 0) {
            setError("Please select a payment method.");
            setSaving(false);
            return;
          }
          setShowPreSaveConfirm(true);
          setSaving(false);
          return;
        }

        await doExecuteSave();
        return;
      }
      onClose();
    } catch (e: any) {
      console.error("Member save failed", {
        mode: initial ? "edit" : "create",
        serviceId,
        subscriptionStart,
        activateNow,
        error: e,
      });
      setError(e?.message || (e?.toString?.() ?? "Failed to save member"));
    } finally {
      setSaving(false);
    }
  }

  async function doExecuteSave() {
    setSaving(true);
    setError(null);
    try {
      const parsedStartIso = subscriptionStart
        ? parseInputToISO(subscriptionStart, calendar)
        : null;

      const feeParsed = parseFloat(registrationFeeAmount);
      const registrationFee =
        showRegistrationFeeOption && Number.isFinite(feeParsed) && feeParsed >= 0 ? feeParsed : 0;
      const trainerParsedCreate = parseFloat(trainerAddOnAmount);
      const trainerAmtCreate =
        showTrainerOption && collectingPayment && Number.isFinite(trainerParsedCreate) && trainerParsedCreate >= 0
          ? trainerParsedCreate
          : 0;

      const payload: CreateMemberInput = {
        full_name: fullName.trim(),
        phone_number: phone.trim(),
        email: null,
        profile_image_url: null,
        fingerprint_template: fingerprintTemplate
          ? Array.from(atob(fingerprintTemplate), (c) => c.charCodeAt(0))
          : null,
        service_id: serviceId as number,
        status: activateNow ? (activationError ? null : "active") : null,
        subscription_start_date: toRfc3339Utc(parsedStartIso) as any,
        payment_method_id: collectingPayment && typeof paymentMethodId === "number" ? paymentMethodId : null,
        record_payment: collectingPayment,
        registration_fee_amount: collectingPayment ? (showRegistrationFeeOption ? registrationFee : 0) : null,
        includes_trainer: collectingPayment && showTrainerOption ? (trainerAmtCreate > 0) : undefined,
        trainer_add_on_amount: collectingPayment && showTrainerOption ? trainerAmtCreate : undefined,
        date_of_birth: dateOfBirth ? toRfc3339Utc(parseInputToISO(dateOfBirth, calendar)) as any : null,
        gender: gender || null,
        blood_type: bloodType || null,
        age: age.trim() ? parseInt(age, 10) : null,
        height: height.trim() || null,
        telegram_username: telegramUsername.trim() || null,
        remark: remark.trim() || null,
        objective: objective || null,
        heard_from: heardFrom || null,
        discount_code: collectingPayment && appliedDiscount ? appliedDiscount.discount_code : null,
        discount_amount: collectingPayment && appliedDiscount ? appliedDiscount.discount_amount : null,
      } as any;

      if (activateNow && activationError) {
        setError(activationError);
        setSaving(false);
        return;
      }

      const created = await memberCreate(payload);

      // Send welcome SMS if checkbox checked
      if (showWelcomeSmsOption && sendWelcomeSms) {
        try {
          await smsSendRegistrationWelcome(created.id);
        } catch (e: unknown) {
          const err = e as { message?: string; data?: unknown };
          const msg = err?.message ?? (typeof err?.data === "string" ? err.data : JSON.stringify(err?.data ?? e));
          console.error("[SMS] Welcome send failed:", msg, "raw:", e);
        }
      }

      // If health metrics provided, create health metric entry
      if (showHealthMetrics && (weight || bmi || bodyFatPercent || muscleMass || leanBodyMass || boneMass || skeletalMuscleMass || visceralFat || subcutaneousFatPercent || proteinPercent || bmr || bodyAge || bodyType || heartRate)) {
        try {
          const healthMetricInput: CreateHealthMetricInput = {
            member_id: created.id,
            measured_at: null,
            weight: weight ? parseFloat(weight) : null,
            bmi: bmi ? parseFloat(bmi) : null,
            body_fat_percent: bodyFatPercent ? parseFloat(bodyFatPercent) : null,
            heart_rate: heartRate ? parseInt(heartRate, 10) : null,
            muscle_mass: muscleMass ? parseFloat(muscleMass) : null,
            lean_body_mass: leanBodyMass ? parseFloat(leanBodyMass) : null,
            bone_mass: boneMass ? parseFloat(boneMass) : null,
            skeletal_muscle_mass: skeletalMuscleMass ? parseFloat(skeletalMuscleMass) : null,
            visceral_fat: visceralFat ? parseInt(visceralFat, 10) : null,
            subcutaneous_fat_percent: subcutaneousFatPercent ? parseFloat(subcutaneousFatPercent) : null,
            protein_percent: proteinPercent ? parseFloat(proteinPercent) : null,
            bmr: bmr ? parseInt(bmr, 10) : null,
            body_age: bodyAge ? parseInt(bodyAge, 10) : null,
            body_type: bodyType || null,
          };
          await healthMetricCreate(healthMetricInput);
        } catch (healthMetricError: any) {
          console.error("Failed to create health metric during registration", healthMetricError);
        }
      }

      // Subscribe member to selected add-on services
      if (selectedAddonIds.length > 0) {
        for (const addonId of selectedAddonIds) {
          const addon = availableAddons.find((a) => a.id === addonId);
          if (addon) {
            const plan = addonPlan(addon);
            const startIso = parsedStartIso
              ? parsedStartIso.includes("T")
                ? parsedStartIso
                : `${parsedStartIso}T00:00:00Z`
              : plan.startIso;

            try {
              // The server derives the end date from the variant's period.
              await memberSubscriptionCreate({
                member_id: created.id,
                additional_service_id: addon.id,
                variant_id: plan.variant?.id ?? null,
                start_date: startIso,
                price_paid: plan.price,
                payment_method_id: plan.price > 0 ? plan.pmId : null,
                trainer_staff_id: plan.trainerId,
                notes: "Added during member registration",
              });
            } catch (subErr) {
              console.error("Failed to add add-on subscription during registration", subErr);
            }
          }
        }
      }

      if (trainerStaffId != null) {
        await memberTrainerSet(created.id, trainerStaffId).catch(() => {});
      }
      // Dispatch refresh event first, then call onSaved and close
      window.dispatchEvent(new CustomEvent("members:refresh"));
      onSaved?.(created);
      setShowPreSaveConfirm(false);
      setRelativesTarget({
        id: created.id,
        name: created.full_name,
        phone: created.phone_number,
        then: terminalSelected ? "enroll" : "close",
      });
    } catch (e: any) {
      console.error("Member save failed", e);
      setError(e?.message || (e?.toString?.() ?? "Failed to save member"));
      setShowPreSaveConfirm(false);
    } finally {
      setSaving(false);
    }
  }

  if (relativesTarget) {
    return (
      <LinkRelativesModal
        memberId={relativesTarget.id}
        memberName={relativesTarget.name}
        phoneNumber={relativesTarget.phone}
        onDone={() => {
          const target = relativesTarget;
          setRelativesTarget(null);
          if (target.then === "enroll") {
            setEnrollTarget({ id: target.id, name: target.name });
          } else {
            onClose();
          }
        }}
      />
    );
  }

  // The member now exists, so enrolment can run. The form is replaced rather than
  // closed: registering a face means the person walks to the terminal, and the
  // operator needs to stay here to see each result and decide whether to add more.
  if (enrollTarget) {
    return (
      <div className="modal-backdrop">
        <div
          className="modal"
          onClick={(e) => e.stopPropagation()}
          style={{
            background: "var(--c-141417)",
            border: "1px solid var(--c-27272e)",
            borderRadius: 12,
            padding: 24,
            maxWidth: 560,
            maxHeight: "90vh",
            overflowY: "auto",
            boxShadow: "0 16px 40px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
          }}
        >
          <h3 style={{ margin: "0 0 6px", fontSize: 17, color: "var(--c-ffffff)" }}>
            {enrollTarget.name} registered
          </h3>
          <p style={{ margin: "0 0 16px", fontSize: 12, color: "var(--c-94a3b8)", lineHeight: 1.6 }}>
            Register access methods one at a time. Press Enroll, send them to the
            terminal, and wait for the tick before starting the next. Finish whenever
            you have enough.
          </p>

          <AccessMethodsManager
            subjectType="member"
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
              Complete registration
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
          border: "1px solid var(--c-27272e)",
          borderRadius: 12,
          padding: 24,
          maxWidth: 740,
          maxHeight: "90vh",
          overflowY: "auto",
          boxShadow: "0 16px 40px rgba(var(--rgb-shade), calc(0.6 * var(--shade-k)))",
        }}
      >
        <h3 style={{ margin: "0 0 16px", fontSize: 17, fontWeight: 700, color: "var(--c-ffffff)" }}>{title}</h3>
        {error ? (
          <div style={{ color: "var(--c-f87171)", fontSize: 13, marginBottom: 12, padding: "8px 12px", background: "rgba(239, 68, 68, 0.1)", borderRadius: 6, border: "1px solid rgba(239, 68, 68, 0.3)" }}>
            {error}
          </div>
        ) : null}

        <label className="label">Full Name</label>
        <input
          className="input"
          value={fullName}
          onChange={(e) => setFullName(e.target.value)}
          disabled={!!potentialCustomer}
          autoComplete="off"
          autoCorrect="off"
          autoCapitalize="off"
          spellCheck={false}
          style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
        />

        <div style={{ marginTop: 10 }}>
          <label className="label">Phone</label>
          <input
            className="input"
            value={phone}
            onChange={(e) => setPhone(e.target.value)}
            disabled={!!potentialCustomer}
            placeholder="09xxxxxxxx"
            autoComplete="off"
            autoCorrect="off"
            autoCapitalize="off"
            spellCheck={false}
            style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
          />
          {/*
            Shared numbers are allowed, so this never blocks saving. It is shown while
            typing because that is when a typo matching someone else is caught, and
            the family question is asked right after the save.
          */}
          {phoneMatches.length > 0 && (
            <div
              style={{
                marginTop: 6,
                display: "flex",
                alignItems: "center",
                gap: 8,
                fontSize: 12,
                color: "var(--c-cbd5e1)",
                background: "rgba(var(--rgb-silver), 0.05)",
                border: "1px solid rgba(var(--rgb-silver), 0.14)",
                borderRadius: 8,
                padding: "7px 10px",
              }}
            >
              <span style={{ color: "var(--c-94a3b8)" }}>Also used by</span>
              <span style={{ fontWeight: 600, color: "var(--c-ffffff)" }}>
                {phoneMatches
                  .slice(0, 2)
                  .map((m) => m.full_name)
                  .join(", ")}
                {phoneMatches.length > 2 ? ` +${phoneMatches.length - 2}` : ""}
              </span>
              <span style={{ marginLeft: "auto", color: "var(--c-64748b)", fontSize: 11 }}>
                you can link them after saving
              </span>
            </div>
          )}
        </div>

        {(showDateOfBirth || showGender) && (
          <div
            className="row"
            style={{
              display: "grid",
              gridTemplateColumns: showDateOfBirth && showGender ? "1fr 1fr" : "1fr",
              gap: 12,
              marginTop: 10,
            }}
          >
            {showDateOfBirth && (
              <div>
                <label className="label">Date of Birth (optional)</label>
                <input
                  className="input"
                  type={mode === "gc" ? "date" : "text"}
                  value={dateOfBirth}
                  onChange={(e) => setDateOfBirth(e.target.value)}
                  placeholder={
                    mode === "gc" ? "yyyy-MM-dd" : "2017-05-15 (Ethiopian)"
                  }
                  style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                />
              </div>
            )}
            {showGender && (
              <div>
                <label className="label">Gender (optional)</label>
                <select
                  className="select"
                  value={gender}
                  onChange={(e) => setGender(e.target.value)}
                  style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                >
                  <option value="">Select gender</option>
                  <option value="Male">Male</option>
                  <option value="Female">Female</option>
                </select>
              </div>
            )}
          </div>
        )}

        {showBloodType && (
          <div style={{ marginTop: 10 }}>
            <label className="label">Blood type (optional)</label>
            <select
              className="select"
              value={bloodType}
              onChange={(e) => setBloodType(e.target.value)}
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
            >
              <option value="">Select blood type</option>
              <option value="A+">A+</option>
              <option value="A-">A-</option>
              <option value="B+">B+</option>
              <option value="B-">B-</option>
              <option value="AB+">AB+</option>
              <option value="AB-">AB-</option>
              <option value="O+">O+</option>
              <option value="O-">O-</option>
            </select>
          </div>
        )}

        {(showAge || showHeight) && (
          <div
            className="row"
            style={{
              display: "grid",
              gridTemplateColumns: showAge && showHeight ? "1fr 1fr" : "1fr",
              gap: 12,
              marginTop: 10,
            }}
          >
            {showAge && (
              <div>
                <label className="label">Age (optional)</label>
                <input
                  className="input"
                  type="number"
                  min={1}
                  max={120}
                  value={age}
                  onChange={(e) => setAge(e.target.value)}
                  placeholder="e.g. 25"
                  style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                />
              </div>
            )}
            {showHeight && (
              <div>
                <label className="label">Height (optional)</label>
                <input
                  className="input"
                  value={height}
                  onChange={(e) => setHeight(e.target.value)}
                  placeholder="e.g. 175 cm"
                  style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                />
              </div>
            )}
          </div>
        )}

        {showTelegram && (
          <div style={{ marginTop: 10 }}>
            <label className="label">Telegram username (optional)</label>
            <input
              className="input"
              value={telegramUsername}
              onChange={(e) => setTelegramUsername(e.target.value)}
              placeholder="@username"
              autoComplete="off"
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
            />
          </div>
        )}

        {showObjective && (
          <div style={{ marginTop: 10 }}>
            <label className="label">Objective (optional)</label>
            <select
              className="select"
              value={objective}
              onChange={(e) => setObjective(e.target.value)}
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
            >
              <option value="">Select objective</option>
              <option value="Weight Loss">Weight Loss</option>
              <option value="Muscle Gain">Muscle Gain</option>
              <option value="Weight Gain">Weight Gain</option>
              <option value="Endurance">Endurance</option>
              <option value="Speed">Speed</option>
              <option value="Strength / Power">Strength / Power</option>
              <option value="Cardiovascular Development (Strengthening heart & breathing capacity)">Cardiovascular Development (Strengthening heart & breathing capacity)</option>
              <option value="Others">Others</option>
            </select>
          </div>
        )}

        {showHeardFrom && (
          <div style={{ marginTop: 10 }}>
            <label className="label" htmlFor="member-heard-from">How did they hear about us? (optional)</label>
            <select
              id="member-heard-from"
              className="select"
              value={heardFrom}
              onChange={(e) => setHeardFrom(e.target.value)}
              style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
            >
              <option value="">Not recorded</option>
              {/* A saved answer that is no longer offered still shows. */}
              {heardFrom && !heardFromOptions.includes(heardFrom) && <option value={heardFrom}>{heardFrom}</option>}
              {heardFromOptions.map((o) => (
                <option key={o} value={o}>
                  {o}
                </option>
              ))}
            </select>
          </div>
        )}

        {showRemark && (
          <div style={{ marginTop: 10 }}>
            <label className="label">Remark (optional)</label>
            <textarea
              className="input"
              value={remark}
              onChange={(e) => setRemark(e.target.value)}
              placeholder="Notes or remarks"
              rows={2}
              style={{ resize: "vertical", background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
            />
          </div>
        )}

        <div style={{ marginTop: 10 }}>
          <label className="label">Service Package</label>
          <ServicePicker
            services={services}
            value={serviceId}
            disabled={lockPlan}
            onChange={(id) => setServiceId(id ?? "")}
            emptyLabel="Select service"
            isDisabled={(s) => sponsoredBlocked("service", s.id) && s.id !== initial?.service_id}
            badge={(s) => (isSponsored("service", s.id) ? "★ Sponsored" : null)}
          />
          {!initial && hasGroupPlans && (
            <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 4 }}>
              Group plans are registered from the Groups page.
            </div>
          )}
        </div>

        {/* The member's own trainer: optional, from staff whose role is a trainer role. */}
        <div style={{ marginTop: 12 }}>
          <label className="label">Trainer (optional)</label>
          {trainerLock ? (
            <div style={{ fontSize: 13, color: "var(--c-e2e8f0)" }}>
              {trainerLock.name}
              <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 3 }}>
                Comes with their personal training until {trainerLock.until}. Cancel that add-on to change the trainer.
              </div>
            </div>
          ) : (
            <TrainerSelect value={trainerStaffId} onChange={setTrainerStaffId} style={{ width: "100%" }} />
          )}
        </div>

        {/* Promotional Discount Selector */}
        {!initial && serviceId !== "" && selectedService && Number(selectedService.price) > 0 && (
          <div style={{ marginTop: 12 }}>
            <DiscountSelector
              targetType="membership"
              targetId={Number(serviceId)}
              originalAmount={Number(selectedService.price)}
              appliedDiscount={appliedDiscount}
              onApplyDiscount={setAppliedDiscount}
            />
          </div>
        )}

        {/* Optional More Subscriptions Section (only for new members when enabled) */}
        {!initial && addonSubscriptionsEnabled && availableAddons.length > 0 && (
          <div style={{ marginTop: 16, borderTop: "1px solid var(--c-27272e)", paddingTop: 14 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: selectedAddonIds.length > 0 ? 10 : 0 }}>
              <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <span style={{ fontWeight: 600, fontSize: 13, color: "var(--c-ffffff)" }}>
                  More Subscriptions (Optional)
                </span>
                {selectedAddonIds.length > 0 && (
                  <span
                    style={{
                      background: "var(--c-ffffff)",
                      color: "var(--c-000000)",
                      fontWeight: 700,
                      fontSize: 11,
                      minWidth: 20,
                      height: 20,
                      borderRadius: 10,
                      display: "inline-flex",
                      alignItems: "center",
                      justifyContent: "center",
                      padding: "0 6px",
                      lineHeight: 1,
                      flexShrink: 0,
                    }}
                  >
                    {selectedAddonIds.length}
                  </span>
                )}
              </div>

              {selectedAddonIds.length > 0 && (
                <button
                  type="button"
                  onClick={() => setAddonSelectModalOpen(true)}
                  className="button ghost"
                  style={{ fontSize: 12, padding: "4px 10px", color: "var(--c-ffffff)", border: "1px solid rgba(var(--rgb-ov), 0.25)" }}
                >
                  + Edit / Add More
                </button>
              )}
            </div>

            {selectedAddonIds.length === 0 ? (
              <div
                onClick={() => setAddonSelectModalOpen(true)}
                style={{
                  padding: "10px 14px",
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "center",
                  gap: 8,
                  background: "rgba(var(--rgb-ov), 0.02)",
                  border: "1px dashed var(--c-33333d)",
                  borderRadius: 8,
                  cursor: "pointer",
                  color: "var(--c-cbd5e1)",
                  fontSize: 13,
                  fontWeight: 600,
                  transition: "all 120ms ease",
                }}
                onMouseEnter={(e) => {
                  e.currentTarget.style.borderColor = "var(--c-ffffff)";
                  e.currentTarget.style.color = "var(--c-ffffff)";
                  e.currentTarget.style.background = "rgba(var(--rgb-ov), 0.05)";
                }}
                onMouseLeave={(e) => {
                  e.currentTarget.style.borderColor = "var(--c-33333d)";
                  e.currentTarget.style.color = "var(--c-cbd5e1)";
                  e.currentTarget.style.background = "rgba(var(--rgb-ov), 0.02)";
                }}
              >
                <span style={{ fontSize: 16, fontWeight: 700 }}>+</span>
                <span>Select More Subscriptions</span>
              </div>
            ) : (
              <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                {selectedAddonIds.map((id) => {
                  const a = availableAddons.find((item) => item.id === id);
                  if (!a) return null;
                  const isCustomizing = customizingAddonId === a.id;
                  const plan = addonPlan(a);
                  const formPmName =
                    paymentMethods.find((pm) => pm.id === (paymentMethodId ? Number(paymentMethodId) : -1))?.name ??
                    "the form's payment method";

                  return (
                    <div
                      key={a.id}
                      style={{
                        borderRadius: 8,
                        border: "1px solid var(--c-27272e)",
                        background: "var(--c-0c0c0e)",
                        overflow: "hidden",
                      }}
                    >
                      {/* Card Header Row */}
                      <div
                        style={{
                          padding: "10px 14px",
                          display: "flex",
                          justifyContent: "space-between",
                          alignItems: "center",
                        }}
                      >
                        <div style={{ minWidth: 0 }}>
                          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                            <span style={{ fontSize: 13.5, fontWeight: 700, color: "var(--c-ffffff)" }}>
                              {a.name}
                            </span>
                            <span
                              style={{
                                fontSize: 10.5,
                                fontWeight: 600,
                                textTransform: "uppercase",
                                padding: "1px 6px",
                                borderRadius: 4,
                                background: "rgba(var(--rgb-ov), 0.06)",
                                color: "var(--c-94a3b8)",
                              }}
                            >
                              {a.category.replace("_", " ")}
                            </span>
                          </div>
                          <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 2 }}>
                            {plan.startDateInput} → {plan.endDateInput}
                            {plan.pmOverridden && (
                              <span style={{ color: "var(--c-ffffff)", marginLeft: 6, fontWeight: 600 }}>
                                · paid by {paymentMethods.find((pm) => pm.id === plan.pmId)?.name ?? "another method"}
                              </span>
                            )}
                          </div>
                        </div>

                        {/* Right: Price, Manage, and Remove Buttons */}
                        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                          <span style={{ fontSize: 13, fontWeight: 700, color: plan.price === 0 ? "var(--c-4ade80)" : "var(--c-ffffff)", fontFamily: "monospace" }}>
                            {plan.price === 0 ? "FREE" : `${plan.price.toLocaleString()} ETB`}
                          </span>

                          <button
                            type="button"
                            onClick={() => setCustomizingAddonId(isCustomizing ? null : a.id)}
                            className="button ghost"
                            style={{
                              padding: "3px 8px",
                              fontSize: 11.5,
                              borderRadius: 6,
                              border: isCustomizing ? "1px solid var(--c-ffffff)" : "1px solid var(--c-27272e)",
                              color: isCustomizing ? "var(--c-ffffff)" : "var(--c-cbd5e1)",
                              background: isCustomizing ? "rgba(var(--rgb-ov), 0.12)" : "transparent",
                              cursor: "pointer",
                            }}
                          >
                            {isCustomizing ? "Done" : "Manage"}
                          </button>

                          <button
                            type="button"
                            onClick={() => {
                              setSelectedAddonIds(selectedAddonIds.filter((item) => item !== a.id));
                              if (customizingAddonId === a.id) setCustomizingAddonId(null);
                            }}
                            className="button ghost"
                            style={{
                              padding: "3px 6px",
                              fontSize: 12,
                              color: "var(--c-f87171)",
                              cursor: "pointer",
                            }}
                            title="Remove this add-on"
                          >
                            ✕
                          </button>
                        </div>
                      </div>

                      {/* Variant and trainer: what is sold, and who runs it. */}
                      <div
                        style={{
                          padding: "0 14px 12px",
                          display: "grid",
                          gridTemplateColumns: "1fr 1fr",
                          gap: 10,
                          alignItems: "end",
                        }}
                      >
                        <div>
                          <label style={{ display: "block", fontSize: 11, color: "var(--c-94a3b8)", marginBottom: 4 }}>Variant</label>
                          {plan.active.length > 1 ? (
                            <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
                              {plan.active.map((v) => {
                                const on = plan.variant?.id === v.id;
                                return (
                                  <button
                                    key={v.id}
                                    type="button"
                                    onClick={() => updateAddonCustomConfig(a.id, { variantId: v.id })}
                                    title={`${v.period_days} days · ${v.price.toLocaleString()} ETB`}
                                    style={{
                                      fontSize: 11.5,
                                      fontWeight: 600,
                                      padding: "4px 10px",
                                      borderRadius: 999,
                                      cursor: "pointer",
                                      border: `1px solid ${on ? "var(--c-e2e8f0)" : "var(--c-2e2e36)"}`,
                                      background: on ? "var(--c-e2e8f0)" : "transparent",
                                      color: on ? "var(--c-09090b)" : "var(--c-cbd5e1)",
                                    }}
                                  >
                                    {v.name}
                                  </button>
                                );
                              })}
                            </div>
                          ) : (
                            <div style={{ fontSize: 12.5, color: "var(--c-e2e8f0)" }}>
                              {plan.variant ? `${plan.variant.name} · ${plan.variant.period_days} days` : "—"}
                            </div>
                          )}
                        </div>
                        <div>
                          <label style={{ display: "block", fontSize: 11, color: "var(--c-94a3b8)", marginBottom: 4 }}>
                            Trainer (optional)
                          </label>
                          <TrainerSelect
                            value={plan.trainerId}
                            onChange={(id) => updateAddonCustomConfig(a.id, { trainerId: id })}
                            style={{ width: "100%", fontSize: 12, padding: "5px 8px" }}
                          />
                        </div>
                      </div>

                      {/* Manage: only this payment's method; everything else follows the variant. */}
                      {isCustomizing && (
                        <div
                          style={{
                            padding: "12px 14px",
                            background: "var(--c-141417)",
                            borderTop: "1px solid var(--c-27272e)",
                            display: "grid",
                            gap: 6,
                          }}
                        >
                          <label style={{ fontSize: 11, color: "var(--c-cbd5e1)" }}>Payment method for this add-on</label>
                          <select
                            className="input"
                            value={plan.pmOverridden ? plan.pmId ?? "" : ""}
                            onChange={(e) =>
                              updateAddonCustomConfig(a.id, {
                                paymentMethodId: e.target.value ? Number(e.target.value) : undefined,
                              })
                            }
                            style={{ width: "100%", fontSize: 12, padding: "5px 8px", background: "var(--c-0c0c0e)" }}
                          >
                            <option value="">Same as the form ({formPmName})</option>
                            {paymentMethods.map((pm) => (
                              <option key={pm.id} value={pm.id}>
                                {pm.name}
                              </option>
                            ))}
                          </select>
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        )}

        {/* Optional Health Metrics Section (only for new members) */}
        {showHealthMetricsSection && (
          <div style={{ marginTop: 16, borderTop: "1px solid var(--c-27272e)", paddingTop: 16 }}>
            <div
              style={{ 
                display: "flex",
                justifyContent: "space-between", 
                alignItems: "center",
                padding: "8px 12px",
                cursor: "pointer",
                background: "var(--c-0c0c0e)",
                border: "1px solid var(--c-27272e)",
                borderRadius: 6,
                marginBottom: showHealthMetrics ? 12 : 0
              }}
              onClick={() => setShowHealthMetrics(!showHealthMetrics)}
            >
              <span style={{ margin: 0, fontWeight: 500, fontSize: 13, color: "var(--c-ffffff)" }}>Health Metrics (Optional)</span>
              <span style={{ fontSize: 16, fontWeight: 600, color: "var(--c-94a3b8)" }}>{showHealthMetrics ? "−" : "+"}</span>
            </div>
            
            {showHealthMetrics && (
              <div style={{ marginTop: 12, display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
                <div>
                  <label className="label">Weight (lbs)</label>
                  <input
                    className="input"
                    type="number"
                    step="0.1"
                    value={weight}
                    onChange={(e) => setWeight(e.target.value)}
                    placeholder="e.g. 150.5"
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  />
                </div>
                <div>
                  <label className="label">BMI</label>
                  <input
                    className="input"
                    type="number"
                    step="0.1"
                    value={bmi}
                    onChange={(e) => setBmi(e.target.value)}
                    placeholder="e.g. 22.5"
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  />
                </div>
                <div>
                  <label className="label">Body Fat %</label>
                  <input
                    className="input"
                    type="number"
                    step="0.1"
                    value={bodyFatPercent}
                    onChange={(e) => setBodyFatPercent(e.target.value)}
                    placeholder="e.g. 16.3"
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  />
                </div>
                <div>
                  <label className="label">Muscle Mass (lbs)</label>
                  <input
                    className="input"
                    type="number"
                    step="0.1"
                    value={muscleMass}
                    onChange={(e) => setMuscleMass(e.target.value)}
                    placeholder="e.g. 109.5"
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  />
                </div>
                <div>
                  <label className="label">Lean Body Mass (lbs)</label>
                  <input
                    className="input"
                    type="number"
                    step="0.1"
                    value={leanBodyMass}
                    onChange={(e) => setLeanBodyMass(e.target.value)}
                    placeholder="e.g. 127.4"
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  />
                </div>
                <div>
                  <label className="label">Bone Mass (lbs)</label>
                  <input
                    className="input"
                    type="number"
                    step="0.1"
                    value={boneMass}
                    onChange={(e) => setBoneMass(e.target.value)}
                    placeholder="e.g. 6.3"
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  />
                </div>
                <div>
                  <label className="label">Skeletal Muscle Mass (lbs)</label>
                  <input
                    className="input"
                    type="number"
                    step="0.1"
                    value={skeletalMuscleMass}
                    onChange={(e) => setSkeletalMuscleMass(e.target.value)}
                    placeholder="e.g. 66.1"
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  />
                </div>
                <div>
                  <label className="label">Visceral Fat</label>
                  <input
                    className="input"
                    type="number"
                    value={visceralFat}
                    onChange={(e) => setVisceralFat(e.target.value)}
                    placeholder="e.g. 11"
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  />
                </div>
                <div>
                  <label className="label">Subcutaneous Fat %</label>
                  <input
                    className="input"
                    type="number"
                    step="0.1"
                    value={subcutaneousFatPercent}
                    onChange={(e) => setSubcutaneousFatPercent(e.target.value)}
                    placeholder="e.g. 21.6"
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  />
                </div>
                <div>
                  <label className="label">Protein %</label>
                  <input
                    className="input"
                    type="number"
                    step="0.1"
                    value={proteinPercent}
                    onChange={(e) => setProteinPercent(e.target.value)}
                    placeholder="e.g. 15.7"
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  />
                </div>
                <div>
                  <label className="label">BMR (kcal)</label>
                  <input
                    className="input"
                    type="number"
                    value={bmr}
                    onChange={(e) => setBmr(e.target.value)}
                    placeholder="e.g. 1442"
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  />
                </div>
                <div>
                  <label className="label">Body Age</label>
                  <input
                    className="input"
                    type="number"
                    value={bodyAge}
                    onChange={(e) => setBodyAge(e.target.value)}
                    placeholder="e.g. 37"
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  />
                </div>
                <div>
                  <label className="label">Body Type</label>
                  <input
                    className="input"
                    type="text"
                    value={bodyType}
                    onChange={(e) => setBodyType(e.target.value)}
                    placeholder="e.g. Average"
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  />
                </div>
                <div>
                  <label className="label">Heart Rate (bpm)</label>
                  <input
                    className="input"
                    type="number"
                    value={heartRate}
                    onChange={(e) => setHeartRate(e.target.value)}
                    placeholder="e.g. 72"
                    style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                  />
                </div>
              </div>
            )}
          </div>
        )}

        {/*
          Access methods for a networked terminal. The USB reader path below is left
          exactly as it was — that hardware captures a template into this database,
          which is a different mechanism entirely.
        */}
        {showFingerprint && terminalSelected && (
          <div style={{ marginTop: 16, borderTop: "1px solid var(--c-27272e)", paddingTop: 16 }}>
            <label className="label">Access Methods</label>
            <div style={{ marginTop: 8 }}>
              {initial ? (
                <AccessMethodsManager
                  subjectType="member"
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
          </div>
        )}

        {/* Fingerprint Enrollment Section (USB reader) */}
        {showFingerprint && !terminalSelected && (
          <div style={{ marginTop: 16, borderTop: "1px solid var(--c-27272e)", paddingTop: 16 }}>
            <label className="label">Biometric Fingerprint</label>
            <div
              style={{
                display: "flex",
                alignItems: "center",
                gap: 12,
                marginTop: 8,
              }}
            >
              {fingerprintTemplate ||
              (initial?.fingerprint_template && !clearFingerprintRequested) ? (
                <>
                  <span
                    style={{
                      color: "var(--c-4ade80)",
                      fontSize: 13,
                      display: "flex",
                      alignItems: "center",
                      gap: 6,
                      fontWeight: 600,
                    }}
                  >
                    <CheckIcon /> Fingerprint {fingerprintTemplate ? "enrolled" : "on file"}
                  </span>
                  {/* Scans a new finger; the one on file stays until the scan succeeds. */}
                  <button
                    type="button"
                    className="button ghost"
                    style={{ fontSize: 12, padding: "4px 10px" }}
                    onClick={handleFingerprintEnroll}
                    disabled={enrollingFingerprint || saving}
                    title="Scan a new fingerprint to replace this one"
                  >
                    {enrollingFingerprint ? "Scanning..." : "Replace"}
                  </button>
                  <button
                    type="button"
                    className="button ghost"
                    style={{ fontSize: 12, padding: "4px 10px" }}
                    onClick={clearFingerprint}
                    disabled={saving || enrollingFingerprint}
                  >
                    Clear
                  </button>
                </>
              ) : (
                <>
                  <button
                    type="button"
                    className="button"
                    style={{
                      fontSize: 12,
                      padding: "7px 14px",
                    }}
                    onClick={handleFingerprintEnroll}
                    disabled={enrollingFingerprint || saving}
                  >
                    {enrollingFingerprint ? "Enrolling..." : "Enroll Fingerprint"}
                  </button>
                </>
              )}
            </div>
            {enrollmentStatus && (
              <div style={{ fontSize: 12, color: "var(--c-fbbf24)", marginTop: 6 }}>
                {enrollmentStatus}
              </div>
            )}
            {enrollmentError && (
              <div style={{ fontSize: 12, color: "var(--c-f87171)", marginTop: 6 }}>
                {enrollmentError}
              </div>
            )}
          </div>
        )}

        {initial ? (
          <>
            <div style={{ marginTop: 12 }}>
              <label className="label">Usage count</label>
              <input
                className="input"
                type="number"
                min={0}
                value={usageCount}
                disabled={lockVisits}
                onChange={(e) => setUsageCount(e.target.value)}
                style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
              />
            </div>
            <div style={{ marginTop: 8 }}>
              <label className="label">
                Subscription start (optional,{" "}
                {mode === "gc" ? "yyyy-MM-dd" : "Ethiopian calendar"})
              </label>
              <input
                className="input"
                type={mode === "gc" ? "date" : "text"}
                value={subscriptionStart}
                disabled={lockStart}
                onChange={(e) => setSubscriptionStart(e.target.value)}
                placeholder={
                  mode === "gc" ? "yyyy-MM-dd" : "2017-05-15 (Ethiopian)"
                }
                style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
              />
            </div>
            {lockedParts.length > 0 && (
              <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 6, lineHeight: 1.6 }}>
                Your account can't change the {lockedParts.join(" or ")}. To
                extend a membership, use Renew early from the members list.
              </div>
            )}
            {periodEdited && (
              <div style={{ marginTop: 10 }}>
                <label className="label">Reason for changing the plan, start or visits *</label>
                <input
                  className="input"
                  value={changeReason}
                  onChange={(e) => setChangeReason(e.target.value)}
                  placeholder="e.g. Wrong start date entered at registration"
                  style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                />
                <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 4, lineHeight: 1.6 }}>
                  No payment is recorded for this change. It is kept on the member's history with
                  your name and this reason.
                </div>
              </div>
            )}
          </>
        ) : (
          <>
            <div
              style={{
                display: "flex",
                alignItems: "center",
                gap: 12,
                marginTop: 16,
                padding: "12px 16px",
                borderRadius: 8,
                background: "rgba(var(--rgb-green), 0.08)",
                border: "1px solid rgba(var(--rgb-green), 0.3)",
              }}
            >
              <input
                id="activate-now"
                type="checkbox"
                checked={activateNow}
                onChange={(e) => setActivateNow(e.target.checked)}
                style={{ cursor: "pointer" }}
              />
              <label
                htmlFor="activate-now"
                className="label"
                style={{
                  margin: 0,
                  fontWeight: 600,
                  color: "var(--c-4ade80)",
                  fontSize: 13.5,
                  cursor: "pointer",
                }}
              >
                Activate now
              </label>
            </div>
            {!activateNow && (
              <div
                style={{
                  marginTop: 8,
                  display: "flex",
                  alignItems: "center",
                  gap: 8,
                  padding: "10px 12px",
                  borderRadius: 8,
                  background: "rgba(var(--rgb-sky), 0.08)",
                  border: "1px solid rgba(var(--rgb-sky), 0.3)",
                }}
              >
                <input
                  id="record-payment-pending"
                  type="checkbox"
                  checked={recordPayment}
                  onChange={(e) => setRecordPayment(e.target.checked)}
                  style={{ cursor: "pointer" }}
                />
                <label
                  htmlFor="record-payment-pending"
                  className="label"
                  style={{ margin: 0, fontWeight: 600, color: "var(--c-38bdf8)", fontSize: 13.5, cursor: "pointer" }}
                >
                  Payment received
                </label>
              </div>
            )}
            {!activateNow && recordPayment && (
              <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 6, lineHeight: 1.6 }}>
                Records the income today even though the member stays pending. Activating
                them later will not charge them again.
              </div>
            )}
            <div style={{ marginTop: 8 }}>
              <label className="label">
                Subscription start (optional,{" "}
                {mode === "gc" ? "yyyy-MM-dd" : "Ethiopian calendar"})
              </label>
              <input
                className="input"
                type={mode === "gc" ? "date" : "text"}
                value={subscriptionStart}
                onChange={(e) => setSubscriptionStart(e.target.value)}
                placeholder={
                  mode === "gc" ? "yyyy-MM-dd" : "2017-05-15 (Ethiopian)"
                }
                style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
              />
            </div>
            {(collectingPayment || (addonSubscriptionsEnabled && selectedAddonIds.length > 0)) && (
              <div style={{ marginTop: 8 }}>
                <label className="label">
                  Payment Method {collectingPayment || selectedAddonIds.length > 0 ? "" : "(optional)"}
                </label>
                <select
                  className="select"
                  value={paymentMethodId}
                  onChange={(e) =>
                    setPaymentMethodId(
                      e.target.value === "" ? "" : Number(e.target.value)
                    )
                  }
                  style={{ width: "100%", background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                >
                  <option value="">Select payment method</option>
                  {paymentMethods.map((pm) => (
                    <option key={pm.id} value={pm.id}>
                      {pm.name}
                    </option>
                  ))}
                </select>
              </div>
            )}
            {collectingPayment && (
              <>
                {showRegistrationFeeOption && (
                  <div style={{ marginTop: 8 }}>
                    <label className="label">Registration fee (ETB)</label>
                    <input
                      className="input"
                      type="number"
                      min={0}
                      step={1}
                      value={registrationFeeAmount}
                      onChange={(e) => setRegistrationFeeAmount(e.target.value)}
                      placeholder="200"
                      style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                    />
                  </div>
                )}
                {showTrainerOption && (
                  <div style={{ marginTop: 8 }}>
                    <label className="label">Trainer add-on (ETB)</label>
                    <input
                      className="input"
                      type="number"
                      min={0}
                      step={0.01}
                      value={trainerAddOnAmount}
                      onChange={(e) => setTrainerAddOnAmount(e.target.value)}
                      placeholder="0"
                      style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                    />
                  </div>
                )}
              </>
            )}
            {activationError ? (
              <div style={{ color: "var(--c-f87171)", fontSize: 13, marginTop: 6 }}>
                {activationError}
              </div>
            ) : null}
            {showWelcomeSmsOption && (
              <div style={{ marginTop: 12, display: "flex", alignItems: "center", gap: 8 }}>
                <input
                  id="send-welcome-sms"
                  type="checkbox"
                  checked={sendWelcomeSms}
                  onChange={(e) => setSendWelcomeSms(e.target.checked)}
                  style={{ cursor: "pointer" }}
                />
                <label htmlFor="send-welcome-sms" className="label" style={{ margin: 0, cursor: "pointer" }}>
                  Send welcome SMS
                </label>
              </div>
            )}
          </>
        )}

        {initial?.status === "frozen" ? (
          <div style={{ marginTop: 12 }}>
            <div className="row">
              <div>
                <label className="label">Freeze duration (days)</label>
                <input
                  className="input"
                  type="number"
                  min={0}
                  value={freezeDuration}
                  onChange={(e) => setFreezeDuration(e.target.value)}
                  style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
                />
              </div>
            </div>
            <div style={{ marginTop: 8 }}>
              <label className="label">Freeze reason</label>
              <input
                className="input"
                value={freezeReason}
                onChange={(e) => setFreezeReason(e.target.value)}
                placeholder="optional"
                style={{ background: "var(--c-0c0c0e)", borderColor: "var(--c-27272e)" }}
              />
            </div>
          </div>
        ) : null}

        <div
          style={{
            display: "flex",
            justifyContent: "flex-end",
            gap: 10,
            marginTop: 20,
          }}
        >
          <button className="button ghost" onClick={onClose} disabled={saving} style={{ fontSize: 13, padding: "8px 16px" }}>
            Cancel
          </button>
          <button className="button" onClick={handleSave} disabled={saving} style={{ fontSize: 13, padding: "8px 18px", fontWeight: 600 }}>
            {saving ? "Saving..." : "Save Member"}
          </button>
        </div>

        {/* Status Change Notification Popup */}
        {statusChangeNotification && (
          <div
            style={{
              position: "fixed",
              top: 20,
              right: 20,
              background: "var(--c-141417)",
              color: "white",
              padding: "12px 16px",
              borderRadius: 8,
              boxShadow: "0 8px 24px rgba(var(--rgb-shade), calc(0.5 * var(--shade-k)))",
              zIndex: 10000,
              maxWidth: 320,
              border: "1px solid var(--c-27272e)",
            }}
          >
            <div style={{ fontWeight: 600, marginBottom: 4, fontSize: 14 }}>
              {statusChangeNotification.title}
            </div>
            <div style={{ fontSize: 12, color: "var(--c-94a3b8)" }}>
              {statusChangeNotification.message}
            </div>
            <button
              onClick={() => setStatusChangeNotification(null)}
              style={{
                position: "absolute",
                top: 4,
                right: 8,
                background: "transparent",
                border: "none",
                color: "var(--c-94a3b8)",
                cursor: "pointer",
                fontSize: 16,
              }}
            >
              ✕
            </button>
          </div>
        )}

        {/* Pre-Save Confirmation Modal */}
        {showPreSaveConfirm && (
          <div
            style={{
              position: "fixed",
              top: 0,
              left: 0,
              right: 0,
              bottom: 0,
              background: "rgba(var(--rgb-shade), calc(0.82 * var(--shade-k)))",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              zIndex: 10005,
              padding: 20,
            }}
            onClick={(e) => e.stopPropagation()}
          >
            <div
              style={{
                background: "var(--c-141417)",
                border: "1px solid var(--c-27272e)",
                borderRadius: 12,
                width: "100%",
                maxWidth: 520,
                maxHeight: "90vh",
                overflowY: "auto",
                boxShadow: "0 24px 60px rgba(var(--rgb-shade), calc(0.85 * var(--shade-k)))",
                display: "flex",
                flexDirection: "column",
              }}
            >
              {/* Header */}
              <div
                style={{
                  padding: "18px 22px",
                  borderBottom: "1px solid var(--c-27272e)",
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                }}
              >
                <div>
                  <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
                    Confirm Registration & Payment
                  </h3>
                  <p style={{ margin: "3px 0 0", fontSize: 12.5, color: "var(--c-94a3b8)" }}>
                    Review selected package and services before saving.
                  </p>
                </div>
                <button
                  type="button"
                  className="button ghost"
                  onClick={() => setShowPreSaveConfirm(false)}
                  style={{ padding: "4px 8px", fontSize: 13 }}
                >
                  ✕
                </button>
              </div>

              {/* Body */}
              <div style={{ padding: "20px 22px", display: "flex", flexDirection: "column", gap: 14 }}>
                {/* Member Summary Header */}
                <div
                  style={{
                    background: "var(--c-0c0c0e)",
                    padding: "12px 14px",
                    borderRadius: 8,
                    border: "1px solid var(--c-27272e)",
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                  }}
                >
                  <div>
                    <div style={{ fontSize: 14, fontWeight: 700, color: "var(--c-ffffff)" }}>
                      {confirmationBreakdown.memberName || "Member"}
                    </div>
                    <div style={{ fontSize: 12, color: "var(--c-94a3b8)", marginTop: 1 }}>
                      {confirmationBreakdown.phone}
                    </div>
                  </div>
                  <span
                    style={{
                      fontSize: 11.5,
                      fontWeight: 700,
                      color: activateNow ? "var(--c-4ade80)" : "var(--c-94a3b8)",
                      background: activateNow ? "rgba(var(--rgb-green), 0.12)" : "rgba(var(--rgb-slate), 0.12)",
                      padding: "3px 8px",
                      borderRadius: 6,
                    }}
                  >
                    {activateNow ? "Activating Immediately" : "Pending Registration"}
                  </span>
                </div>

                {/* Items Breakdown */}
                <div style={{ background: "var(--c-0c0c0e)", borderRadius: 8, border: "1px solid var(--c-27272e)", overflow: "hidden" }}>
                  <div
                    style={{
                      padding: "10px 14px",
                      borderBottom: "1px solid var(--c-222228)",
                      fontSize: 11.5,
                      fontWeight: 700,
                      color: "var(--c-94a3b8)",
                      textTransform: "uppercase",
                      letterSpacing: "0.05em",
                    }}
                  >
                    Services & Fees Breakdown
                  </div>

                  <div style={{ padding: "12px 14px", display: "flex", flexDirection: "column", gap: 10 }}>
                    {/* Primary Membership */}
                    <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", fontSize: 13 }}>
                      <div>
                        <span style={{ fontWeight: 600, color: "var(--c-ffffff)" }}>{confirmationBreakdown.serviceName}</span>
                        <span style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginLeft: 6 }}>
                          ({defaultMembershipDates.startDateInput} to {defaultMembershipDates.endDateInput})
                        </span>
                      </div>
                      <span style={{ fontWeight: 700, color: "var(--c-ffffff)", fontFamily: "monospace" }}>
                        {activateNow
                          ? `${confirmationBreakdown.servicePrice.toLocaleString(undefined, { minimumFractionDigits: 2 })} ETB`
                          : "Pending"}
                      </span>
                    </div>

                    {/* Registration Fee */}
                    {activateNow && confirmationBreakdown.regFee > 0 && (
                      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", fontSize: 13 }}>
                        <span style={{ color: "var(--c-cbd5e1)" }}>Registration Fee</span>
                        <span style={{ fontWeight: 600, color: "var(--c-ffffff)", fontFamily: "monospace" }}>
                          {confirmationBreakdown.regFee.toLocaleString(undefined, { minimumFractionDigits: 2 })} ETB
                        </span>
                      </div>
                    )}

                    {/* Personal Trainer Fee */}
                    {activateNow && confirmationBreakdown.trainerFee > 0 && (
                      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", fontSize: 13 }}>
                        <span style={{ color: "var(--c-cbd5e1)" }}>Personal Trainer Add-On</span>
                        <span style={{ fontWeight: 600, color: "var(--c-ffffff)", fontFamily: "monospace" }}>
                          {confirmationBreakdown.trainerFee.toLocaleString(undefined, { minimumFractionDigits: 2 })} ETB
                        </span>
                      </div>
                    )}

                    {/* Selected Add-On Subscriptions */}
                    {confirmationBreakdown.addonsList.map((addon) => (
                      <div
                        key={addon.id}
                        style={{
                          display: "flex",
                          justifyContent: "space-between",
                          alignItems: "center",
                          fontSize: 13,
                          borderTop: "1px dashed var(--c-222228)",
                          paddingTop: 8,
                        }}
                      >
                        <div>
                          <span style={{ fontWeight: 600, color: "var(--c-ffffff)" }}>{addon.name}</span>
                          <span style={{ fontSize: 11, color: "var(--c-94a3b8)", marginLeft: 6 }}>
                            ({addon.startDateInput} to {addon.endDateInput})
                          </span>
                        </div>
                        <span
                          style={{
                            fontWeight: 700,
                            color: addon.price === 0 ? "var(--c-4ade80)" : "var(--c-ffffff)",
                            fontFamily: "monospace",
                          }}
                        >
                          {addon.price === 0 ? "FREE" : `${addon.price.toLocaleString(undefined, { minimumFractionDigits: 2 })} ETB`}
                        </span>
                      </div>
                    ))}
                  </div>

                  {/* Total & Payment Method */}
                  <div
                    style={{
                      padding: "12px 14px",
                      background: "rgba(var(--rgb-ov), 0.03)",
                      borderTop: "1px solid var(--c-27272e)",
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                    }}
                  >
                    <div>
                      <div style={{ fontSize: 13.5, fontWeight: 700, color: "var(--c-ffffff)" }}>Total Payable Amount</div>
                      {confirmationBreakdown.totalAmount > 0 && (
                        <div style={{ fontSize: 11.5, color: "var(--c-94a3b8)", marginTop: 2 }}>
                          Payment via <strong style={{ color: "var(--c-cbd5e1)" }}>{confirmationBreakdown.primaryPmName}</strong>
                        </div>
                      )}
                    </div>
                    <div style={{ fontSize: 18, fontWeight: 700, color: "var(--c-4ade80)", fontFamily: "monospace" }}>
                      {confirmationBreakdown.totalAmount.toLocaleString(undefined, { minimumFractionDigits: 2 })} ETB
                    </div>
                  </div>
                </div>
              </div>

              {/* Footer */}
              <div
                style={{
                  display: "flex",
                  justifyContent: "flex-end",
                  gap: 10,
                  padding: "16px 22px",
                  borderTop: "1px solid var(--c-27272e)",
                  background: "var(--c-0e0e11)",
                }}
              >
                <button
                  type="button"
                  className="button ghost"
                  onClick={() => setShowPreSaveConfirm(false)}
                  disabled={saving}
                  style={{ padding: "8px 16px" }}
                >
                  Back to Edit
                </button>
                <button
                  type="button"
                  className="button"
                  onClick={doExecuteSave}
                  disabled={saving}
                  style={{ padding: "8px 20px", fontWeight: 600 }}
                >
                  {saving ? "Saving Member..." : "Confirm & Save Member"}
                </button>
              </div>
            </div>
          </div>
        )}

        {/* Dedicated Categorized Add-On Selection Modal */}
        <AddonSelectModal
          open={addonSelectModalOpen}
          onClose={() => setAddonSelectModalOpen(false)}
          selectedIds={selectedAddonIds}
          onConfirm={(newSelectedIds) => {
            setSelectedAddonIds(newSelectedIds);
          }}
          availableAddons={availableAddons}
          memberServiceId={serviceId ? Number(serviceId) : null}
        />
      </div>
    </div>
  );
}

function CheckIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round">
      <polyline points="20 6 9 17 4 12" />
    </svg>
  );
}


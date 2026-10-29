import type { InventoryUnits, QtyInput } from "../api/tauri";

// Turns the inventory screens (menu item, pending count, page, Reports sales table) on or off.
export const INVENTORY_ENABLED = true;

/*
 * Packs and units on screen. These mirror service/inventory_units.rs so a preview
 * matches what is booked; the backend still checks and prices everything itself.
 */

export function hasPacks(u: InventoryUnits): boolean {
  return !!u.pack_name && (u.units_per_pack ?? 0) >= 2;
}

export function toBase(q: QtyInput, u: InventoryUnits): number {
  const packs = Math.max(0, Math.floor(q.packs || 0));
  const units = Math.max(0, Math.floor(q.units || 0));
  return hasPacks(u) ? packs * (u.units_per_pack ?? 0) + units : units;
}

export function describeQty(base: number, u: InventoryUnits): string {
  const plural = (n: number, word: string) => (n === 1 ? word : `${word}s`);
  const upp = u.units_per_pack ?? 0;
  if (hasPacks(u) && base >= upp) {
    const packs = Math.floor(base / upp);
    const units = base % upp;
    const p = `${packs} ${plural(packs, u.pack_name!)}`;
    // The total in single units, so nobody has to multiply.
    return `${units === 0 ? p : `${p} + ${units} ${plural(units, u.unit_name)}`} (${base} ${plural(base, u.unit_name)})`;
  }
  return `${base} ${plural(base, u.unit_name)}`;
}

/** Whole packs at the pack price when there is one, the rest per unit. */
export function priceOf(qty: number, u: InventoryUnits & { unit_price: number; pack_price?: number | null }): number {
  const upp = u.units_per_pack ?? 0;
  const total =
    hasPacks(u) && u.pack_price != null
      ? Math.floor(qty / upp) * u.pack_price + (qty % upp) * u.unit_price
      : qty * u.unit_price;
  return Math.round(total * 100) / 100;
}

export function etb(amount: number): string {
  return `${amount.toLocaleString(undefined, { minimumFractionDigits: 0, maximumFractionDigits: 2 })} ETB`;
}

export const MOVEMENT_LABELS: Record<string, string> = {
  stock_in: "Stock added",
  adjust_in: "Adjusted up",
  adjust_out: "Adjusted down",
  assign_out: "Assigned",
  transfer_out: "Passed on",
  accept: "Accepted",
  reject_back: "Rejected",
  cancel_back: "Cancelled",
  return_to_store: "Returned to store",
  sale: "Sold",
  sale_void: "Sale voided",
  asset_add: "Asset added",
  asset_dispose: "Asset disposed",
};

/** The backend's error, as it arrives from invoke. */
export function errorText(e: unknown, fallback = "Something went wrong"): string {
  const m = (e as { message?: unknown } | null)?.message;
  return typeof m === "string" && m ? m : fallback;
}

/** Tells the menu badge and other screens that stock changed. */
export function announceInventoryChange() {
  window.dispatchEvent(new CustomEvent("inventory:changed"));
}

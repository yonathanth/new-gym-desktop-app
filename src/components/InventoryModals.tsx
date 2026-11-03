import { useEffect, useRef, useState, type CSSProperties, type FormEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import {
  inventoryAddStock,
  inventoryAdjust,
  inventoryAssign,
  inventoryItemCreate,
  inventoryItemUpdate,
  inventoryReport,
  inventoryReturn,
  inventoryTransfer,
  inventoryVoid,
  paymentMethodList,
  type HolderDto,
  type HoldingDto,
  type InventoryItemDto,
  type InventoryItemInput,
  type InventoryUnits,
  type PaymentMethodDto,
  type QtyInput,
  type StockCountDto,
} from "../api/tauri";
import { ErrorBanner, ModalShell, UI } from "./ui/PageKit";
import { describeQty, errorText, etb, hasPacks, priceOf, toBase } from "../utils/inventory";

const LABEL: CSSProperties = { display: "block", fontSize: 12.5, fontWeight: 600, color: UI.text3, marginBottom: 5 };

function Field({ label, hint, children }: { label: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <div>
      <label style={LABEL}>{label}</label>
      {children}
      {hint && <div style={{ fontSize: 11.5, color: UI.faint, marginTop: 4 }}>{hint}</div>}
    </div>
  );
}

function Footer({ busy, label, onClose, danger }: { busy: boolean; label: string; onClose: () => void; danger?: boolean }) {
  return (
    <>
      <button type="button" className="button ghost" onClick={onClose} disabled={busy}>
        Cancel
      </button>
      <button type="submit" form="inventory-form" className={danger ? "button danger" : "button primary"} disabled={busy}>
        {busy ? "Saving..." : label}
      </button>
    </>
  );
}

/** Packs and loose units, or units alone for an item sold singly. */
export function QtyFields({
  units,
  value,
  onChange,
  label = "Quantity",
}: {
  units: InventoryUnits;
  value: QtyInput;
  onChange: (q: QtyInput) => void;
  label?: string;
}) {
  const packs = hasPacks(units);
  const total = toBase(value, units);
  return (
    <Field
      label={label}
      hint={packs ? `1 ${units.pack_name} = ${units.units_per_pack} ${units.unit_name}s` : undefined}
    >
      <div style={{ display: "flex", gap: 10 }}>
        {packs && (
          <div style={{ flex: 1 }}>
            <input
              type="number"
              min={0}
              step={1}
              className="input"
              value={value.packs || ""}
              placeholder="0"
              onChange={(e) => onChange({ ...value, packs: Number(e.target.value) || 0 })}
              style={{ width: "100%" }}
              aria-label={`${units.pack_name}s`}
            />
            <div style={{ fontSize: 11.5, color: UI.muted, marginTop: 3 }}>{units.pack_name}s</div>
          </div>
        )}
        <div style={{ flex: 1 }}>
          <input
            type="number"
            min={0}
            step={1}
            className="input"
            value={value.units || ""}
            placeholder="0"
            onChange={(e) => onChange({ ...value, units: Number(e.target.value) || 0 })}
            style={{ width: "100%" }}
            aria-label={`${units.unit_name}s`}
          />
          <div style={{ fontSize: 11.5, color: UI.muted, marginTop: 3 }}>{units.unit_name}s</div>
        </div>
        {packs && (
          // Worked out as you type, so packs and loose units never need adding by hand.
          <div style={{ flex: 1, alignSelf: "flex-start", textAlign: "center", padding: "6px 0" }}>
            <div style={{ fontSize: 18, fontWeight: 700, color: UI.text, fontFamily: "monospace" }}>= {total}</div>
            <div style={{ fontSize: 11.5, color: UI.muted, marginTop: 3 }}>{units.unit_name}s in total</div>
          </div>
        )}
      </div>
    </Field>
  );
}

// ---------------------------------------------------------------------------
// Item
// ---------------------------------------------------------------------------

export function ItemModal({
  item,
  kind,
  onClose,
  onSaved,
}: {
  item?: InventoryItemDto | null;
  kind: "sellable" | "asset";
  onClose: () => void;
  onSaved: () => void;
}) {
  const asset = (item?.kind ?? kind) === "asset";
  const [name, setName] = useState(item?.name ?? "");
  const [sku, setSku] = useState(item?.sku ?? "");
  const [unitName, setUnitName] = useState(item?.unit_name ?? (asset ? "unit" : "bottle"));
  const [packed, setPacked] = useState(!!item?.pack_name);
  const [packName, setPackName] = useState(item?.pack_name ?? "pack");
  const [unitsPerPack, setUnitsPerPack] = useState(String(item?.units_per_pack ?? ""));
  const [unitPrice, setUnitPrice] = useState(item ? String(item.unit_price) : "");
  const [packPrice, setPackPrice] = useState(item?.pack_price != null ? String(item.pack_price) : "");
  const [location, setLocation] = useState(item?.asset_location ?? "");
  const [condition, setCondition] = useState(item?.asset_condition ?? "Good");
  const [serial, setSerial] = useState(item?.asset_serial ?? "");
  const [notes, setNotes] = useState(item?.notes ?? "");
  const [active, setActive] = useState(item?.is_active ?? true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const moved = !!item && item.store_qty + item.held_qty + item.pending_qty + item.sold_qty > 0;

  async function submit(e: FormEvent) {
    e.preventDefault();
    setError(null);
    const input: InventoryItemInput = {
      kind: asset ? "asset" : "sellable",
      name,
      sku: sku || null,
      unit_name: unitName,
      pack_name: !asset && packed ? packName : null,
      units_per_pack: !asset && packed ? Number(unitsPerPack) || null : null,
      unit_price: asset ? 0 : Number(unitPrice) || 0,
      pack_price: !asset && packed && packPrice !== "" ? Number(packPrice) : null,
      asset_location: location || null,
      asset_condition: condition || null,
      asset_serial: serial || null,
      notes: notes || null,
      is_active: active,
    };
    setBusy(true);
    try {
      if (item) await inventoryItemUpdate(item.id, input);
      else await inventoryItemCreate(input);
      onSaved();
    } catch (err) {
      setError(errorText(err, "Could not save the item"));
    } finally {
      setBusy(false);
    }
  }

  return (
    <ModalShell
      title={item ? `Edit ${item.name}` : asset ? "New asset" : "New product"}
      sub={asset ? "Something the gym owns and keeps track of" : "Something the gym sells, such as water"}
      onClose={onClose}
      footer={<Footer busy={busy} label="Save" onClose={onClose} />}
    >
      <form id="inventory-form" onSubmit={submit} style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        {error && <ErrorBanner>{error}</ErrorBanner>}
        <Field label="Name *">
          <input className="input" value={name} onChange={(e) => setName(e.target.value)} required style={{ width: "100%" }} />
        </Field>
        {!asset && (
          <>
            <div style={{ display: "flex", gap: 10 }}>
              <div style={{ flex: 1 }}>
                <Field label="Counted in" hint="The single unit, e.g. bottle">
                  <input className="input" value={unitName} onChange={(e) => setUnitName(e.target.value)} required style={{ width: "100%" }} />
                </Field>
              </div>
              <div style={{ flex: 1 }}>
                <Field label={`Price per ${unitName || "unit"} (ETB) *`}>
                  <input
                    type="number"
                    min="0"
                    step="any"
                    className="input"
                    value={unitPrice}
                    onChange={(e) => setUnitPrice(e.target.value)}
                    required
                    style={{ width: "100%", fontFamily: "monospace" }}
                  />
                </Field>
              </div>
            </div>
            <label style={{ display: "flex", gap: 8, alignItems: "center", fontSize: 13, color: UI.text3 }}>
              <input type="checkbox" checked={packed} disabled={moved} onChange={(e) => setPacked(e.target.checked)} />
              Also comes in packs
              {moved && <span style={{ color: UI.faint, fontSize: 11.5 }}>(fixed once stock has moved)</span>}
            </label>
            {packed && (
              <div style={{ display: "flex", gap: 10 }}>
                <div style={{ flex: 1 }}>
                  <Field label="Pack name">
                    <input className="input" value={packName} onChange={(e) => setPackName(e.target.value)} required style={{ width: "100%" }} />
                  </Field>
                </div>
                <div style={{ flex: 1 }}>
                  <Field label={`${unitName || "Unit"}s per ${packName || "pack"}`}>
                    <input
                      type="number"
                      min="2"
                      step="1"
                      className="input"
                      value={unitsPerPack}
                      disabled={moved}
                      onChange={(e) => setUnitsPerPack(e.target.value)}
                      required
                      style={{ width: "100%" }}
                    />
                  </Field>
                </div>
                <div style={{ flex: 1 }}>
                  <Field label="Pack price (ETB)" hint="Blank: units × unit price">
                    <input
                      type="number"
                      min="0"
                      step="any"
                      className="input"
                      value={packPrice}
                      onChange={(e) => setPackPrice(e.target.value)}
                      style={{ width: "100%", fontFamily: "monospace" }}
                    />
                  </Field>
                </div>
              </div>
            )}
          </>
        )}
        {asset && (
          <div style={{ display: "flex", gap: 10, flexWrap: "wrap" }}>
            <div style={{ flex: 1, minWidth: 140 }}>
              <Field label="Location">
                <input className="input" value={location} onChange={(e) => setLocation(e.target.value)} style={{ width: "100%" }} />
              </Field>
            </div>
            <div style={{ flex: 1, minWidth: 140 }}>
              <Field label="Condition">
                <select className="input" value={condition} onChange={(e) => setCondition(e.target.value)} style={{ width: "100%" }}>
                  {["New", "Good", "Fair", "Needs repair", "Out of service"].map((c) => (
                    <option key={c}>{c}</option>
                  ))}
                </select>
              </Field>
            </div>
            <div style={{ flex: 1, minWidth: 140 }}>
              <Field label="Serial number">
                <input className="input" value={serial} onChange={(e) => setSerial(e.target.value)} style={{ width: "100%" }} />
              </Field>
            </div>
          </div>
        )}
        <Field label="SKU / code">
          <input className="input" value={sku} onChange={(e) => setSku(e.target.value)} style={{ width: "100%" }} />
        </Field>
        <Field label="Notes">
          <textarea className="input" value={notes} onChange={(e) => setNotes(e.target.value)} rows={2} style={{ width: "100%" }} />
        </Field>
        {item && (
          <label style={{ display: "flex", gap: 8, alignItems: "center", fontSize: 13, color: UI.text3 }}>
            <input type="checkbox" checked={active} onChange={(e) => setActive(e.target.checked)} />
            {asset ? "In use" : "On sale"}
          </label>
        )}
      </form>
    </ModalShell>
  );
}

// ---------------------------------------------------------------------------
// Store stock
// ---------------------------------------------------------------------------

/** Adds stock, or corrects the store count up or down with a reason. */
export function StockModal({
  item,
  mode,
  onClose,
  onSaved,
}: {
  item: InventoryItemDto;
  mode: "add" | "adjust";
  onClose: () => void;
  onSaved: () => void;
}) {
  const [qty, setQty] = useState<QtyInput>({ packs: 0, units: 0 });
  const [direction, setDirection] = useState<"in" | "out">("out");
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const asset = item.kind === "asset";

  async function submit(e: FormEvent) {
    e.preventDefault();
    setError(null);
    if (toBase(qty, item) <= 0) {
      setError("Enter a quantity greater than zero");
      return;
    }
    setBusy(true);
    try {
      if (mode === "add") await inventoryAddStock(item.id, qty, note || undefined);
      else await inventoryAdjust(item.id, direction, qty, note);
      onSaved();
    } catch (err) {
      setError(errorText(err, "Could not save the change"));
    } finally {
      setBusy(false);
    }
  }

  const title =
    mode === "add" ? (asset ? `Add ${item.name}` : `Add stock: ${item.name}`) : asset ? `Adjust ${item.name}` : `Correct store count: ${item.name}`;
  return (
    <ModalShell
      title={title}
      sub={`In store now: ${describeQty(item.store_qty, item)}`}
      onClose={onClose}
      footer={<Footer busy={busy} label={mode === "add" ? "Add" : "Save correction"} onClose={onClose} />}
    >
      <form id="inventory-form" onSubmit={submit} style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        {error && <ErrorBanner>{error}</ErrorBanner>}
        {mode === "adjust" && (
          <Field label="Change">
            <select className="input" value={direction} onChange={(e) => setDirection(e.target.value as "in" | "out")} style={{ width: "100%" }}>
              <option value="out">{asset ? "Remove (disposed, lost, broken)" : "Take out (broken, expired, miscounted)"}</option>
              <option value="in">{asset ? "Add (found, miscounted)" : "Put back (found, miscounted)"}</option>
            </select>
          </Field>
        )}
        <QtyFields units={item} value={qty} onChange={setQty} />
        <Field label={mode === "adjust" ? "Reason *" : "Note"} hint={mode === "add" ? "Supplier, invoice number..." : undefined}>
          <input className="input" value={note} onChange={(e) => setNote(e.target.value)} required={mode === "adjust"} style={{ width: "100%" }} />
        </Field>
      </form>
    </ModalShell>
  );
}

// ---------------------------------------------------------------------------
// Hand-overs
// ---------------------------------------------------------------------------

/**
 * Hands stock to someone: from the store (a supervisor assigning) or from what the
 * signed-in person holds (passing it on). Either way it waits for them to accept.
 */
export function HandOverModal({
  item,
  available,
  fromStore,
  holders,
  selfId,
  onClose,
  onSaved,
}: {
  item: InventoryUnits & { id: number; name: string };
  available: number;
  fromStore: boolean;
  holders: HolderDto[];
  selfId: number;
  onClose: () => void;
  onSaved: () => void;
}) {
  const choices = fromStore ? holders : holders.filter((h) => h.id !== selfId);
  const [to, setTo] = useState<number>(choices[0]?.id ?? 0);
  const [qty, setQty] = useState<QtyInput>({ packs: 0, units: 0 });
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const n = toBase(qty, item);

  async function submit(e: FormEvent) {
    e.preventDefault();
    setError(null);
    if (n <= 0) return setError("Enter a quantity greater than zero");
    if (n > available) return setError(`Only ${describeQty(available, item)} available`);
    if (!to) return setError("Choose who receives it");
    setBusy(true);
    try {
      const input = { item_id: item.id, to_user_id: to, qty, note: note || undefined };
      if (fromStore) await inventoryAssign(input);
      else await inventoryTransfer(input);
      onSaved();
    } catch (err) {
      setError(errorText(err, "Could not hand it over"));
    } finally {
      setBusy(false);
    }
  }

  return (
    <ModalShell
      title={fromStore ? `Assign ${item.name}` : `Pass on ${item.name}`}
      sub={`${fromStore ? "In store" : "You hold"}: ${describeQty(available, item)}`}
      onClose={onClose}
      footer={<Footer busy={busy} label="Hand over" onClose={onClose} />}
    >
      <form id="inventory-form" onSubmit={submit} style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        {error && <ErrorBanner>{error}</ErrorBanner>}
        <Field
          label="To"
          hint={to === selfId ? "Stock you give yourself is yours at once." : "It stays pending until they sign in and accept it."}
        >
          <select className="input" value={to} onChange={(e) => setTo(Number(e.target.value))} style={{ width: "100%" }}>
            {choices.map((h) => (
              <option key={h.id} value={h.id}>
                {h.username}
                {h.id === selfId ? " (you)" : ""} · {h.role}
              </option>
            ))}
          </select>
        </Field>
        <QtyFields units={item} value={qty} onChange={setQty} />
        <Field label="Note">
          <input className="input" value={note} onChange={(e) => setNote(e.target.value)} style={{ width: "100%" }} />
        </Field>
      </form>
    </ModalShell>
  );
}

export function ReturnModal({
  holding,
  onClose,
  onSaved,
}: {
  holding: HoldingDto;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [all, setAll] = useState(true);
  const [qty, setQty] = useState<QtyInput>({ packs: 0, units: 0 });
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function submit(e: FormEvent) {
    e.preventDefault();
    setError(null);
    if (!all && toBase(qty, holding) <= 0) return setError("Enter a quantity greater than zero");
    setBusy(true);
    try {
      await inventoryReturn(holding.item_id, holding.holder_user_id, all ? undefined : qty, note || undefined);
      onSaved();
    } catch (err) {
      setError(errorText(err, "Could not return the stock"));
    } finally {
      setBusy(false);
    }
  }

  return (
    <ModalShell
      title={`Return ${holding.item_name} to the store`}
      sub={`Held by ${holding.holder_username ?? "this account"}: ${describeQty(holding.qty_base, holding)}`}
      onClose={onClose}
      footer={<Footer busy={busy} label="Return" onClose={onClose} />}
    >
      <form id="inventory-form" onSubmit={submit} style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        {error && <ErrorBanner>{error}</ErrorBanner>}
        <label style={{ display: "flex", gap: 8, alignItems: "center", fontSize: 13, color: UI.text3 }}>
          <input type="checkbox" checked={all} onChange={(e) => setAll(e.target.checked)} />
          Return all of it
        </label>
        {!all && <QtyFields units={holding} value={qty} onChange={setQty} />}
        <Field label="Note">
          <input className="input" value={note} onChange={(e) => setNote(e.target.value)} style={{ width: "100%" }} />
        </Field>
      </form>
    </ModalShell>
  );
}

// ---------------------------------------------------------------------------
// Sales
// ---------------------------------------------------------------------------

/**
 * The holder says what is left; everything else they held counts as sold and is
 * booked as income. The holding shown here goes back with the report, so a second
 * submit, or a screen left open while stock moved, is refused instead of counted twice.
 */
export function ReportRemainingModal({
  holding,
  onClose,
  onSaved,
}: {
  holding: HoldingDto;
  onClose: () => void;
  onSaved: (count: StockCountDto) => void;
}) {
  const [left, setLeft] = useState<QtyInput>({ packs: 0, units: 0 });
  const [methods, setMethods] = useState<PaymentMethodDto[]>([]);
  const [method, setMethod] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    paymentMethodList(false)
      .then((list) => {
        setMethods(list);
        setMethod(list[0]?.id ?? null);
      })
      .catch(() => undefined);
  }, []);

  const remaining = toBase(left, holding);
  const sold = holding.qty_base - remaining;
  const amount = sold > 0 ? priceOf(sold, holding) : 0;

  async function submit(e: FormEvent) {
    e.preventDefault();
    setError(null);
    if (remaining > holding.qty_base) return setError(`You hold only ${describeQty(holding.qty_base, holding)}`);
    if (amount > 0 && method == null) return setError("Choose how the customer paid.");
    setBusy(true);
    try {
      const count = await inventoryReport({
        item_id: holding.item_id,
        expected_qty_base: holding.qty_base,
        remaining: left,
        payment_method_id: method,
      });
      onSaved(count);
    } catch (err) {
      setError(errorText(err, "Could not record the report"));
    } finally {
      setBusy(false);
    }
  }

  return (
    <ModalShell
      title={`What is left of your ${holding.item_name}?`}
      sub={`You hold ${describeQty(holding.qty_base, holding)}. Count what is physically left.`}
      onClose={onClose}
      footer={<Footer busy={busy} label={sold > 0 ? `Record sale of ${etb(amount)}` : "Record count"} onClose={onClose} />}
    >
      <form id="inventory-form" onSubmit={submit} style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        {error && <ErrorBanner>{error}</ErrorBanner>}
        <QtyFields units={holding} value={left} onChange={setLeft} label="Left with you" />
        <div
          style={{
            border: `1px solid ${UI.border}`,
            borderRadius: 8,
            padding: "12px 14px",
            display: "grid",
            gridTemplateColumns: "1fr auto",
            gap: 6,
            fontSize: 13,
            color: UI.text3,
          }}
        >
          <span>Sold</span>
          <strong style={{ color: sold < 0 ? UI.red : UI.text }}>{sold < 0 ? "More than you hold" : describeQty(sold, holding)}</strong>
          <span>Amount</span>
          <strong style={{ color: UI.green, fontFamily: "monospace" }}>{etb(Math.max(amount, 0))}</strong>
        </div>
        {sold > 0 && amount > 0 && (
          <Field label="Paid by">
            <select className="input" value={method ?? ""} onChange={(e) => setMethod(Number(e.target.value))} style={{ width: "100%" }}>
              {methods.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.name}
                </option>
              ))}
            </select>
          </Field>
        )}
        <div style={{ fontSize: 11.5, color: UI.faint }}>
          The sale is booked as income under "Inventory sales". What is left stays with you; return it to the store if
          your shift is over.
        </div>
      </form>
    </ModalShell>
  );
}

export function VoidCountModal({
  count,
  onClose,
  onSaved,
}: {
  count: StockCountDto;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function submit(e: FormEvent) {
    e.preventDefault();
    setError(null);
    setBusy(true);
    try {
      await inventoryVoid(count.id, reason);
      onSaved();
    } catch (err) {
      setError(errorText(err, "Could not void the report"));
    } finally {
      setBusy(false);
    }
  }

  return (
    <ModalShell
      title="Void stock report"
      sub={`${count.holder_username ?? "Someone"} sold ${describeQty(count.sold_qty_base, count)} of ${count.item_name} for ${etb(count.amount)}`}
      onClose={onClose}
      footer={<Footer busy={busy} label="Void report" onClose={onClose} danger />}
    >
      <form id="inventory-form" onSubmit={submit} style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        {error && <ErrorBanner>{error}</ErrorBanner>}
        <div style={{ fontSize: 13, color: UI.text3 }}>
          The sold quantity goes back to {count.holder_username ?? "the holder"} and the income is reversed with a
          refund record. The report itself stays in the history, marked void.
        </div>
        <Field label="Reason *">
          <input className="input" value={reason} onChange={(e) => setReason(e.target.value)} required style={{ width: "100%" }} />
        </Field>
      </form>
    </ModalShell>
  );
}

/** A "⋮" button opening a small menu, for actions kept out of the way.
 *
 *  The menu is rendered through a portal into `document.body`, positioned from the trigger
 *  button's own screen coordinates (`position: fixed`) rather than as a normal
 *  `position: absolute` child of the row. Table rows live inside TableCard's `overflow: hidden`
 *  card and `overflowX: auto` scroll strip (see PageKit.tsx) — an absolutely-positioned menu
 *  there gets clipped by those ancestors whenever it would extend past the table's own box (e.g.
 *  the last couple of rows), which is exactly what made "Delete" look like it was missing. A
 *  portal escapes that clipping and any ancestor stacking context entirely. */
export function RowMenu({ items }: { items: Array<{ label: string; danger?: boolean; onClick: () => void }> }) {
  const [open, setOpen] = useState(false);
  const [coords, setCoords] = useState<{ top: number; right: number } | null>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) return;
    const close = () => setOpen(false);
    // capture phase: also closes on scroll of any ancestor (table's own overflowX strip
    // included), not just window-level scroll, so the menu never drifts away from the button.
    window.addEventListener("click", close);
    window.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("click", close);
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
    };
  }, [open]);

  if (items.length === 0) return null;

  return (
    <div style={{ position: "relative", display: "inline-block" }}>
      <button
        ref={buttonRef}
        type="button"
        className="button ghost"
        aria-label="More actions"
        onClick={(e) => {
          e.stopPropagation();
          if (!open) {
            const rect = buttonRef.current?.getBoundingClientRect();
            if (rect) setCoords({ top: rect.bottom + 4, right: window.innerWidth - rect.right });
          }
          setOpen((o) => !o);
        }}
        style={{ fontSize: 14, padding: "3px 9px", lineHeight: 1 }}
      >
        ⋮
      </button>
      {open && coords &&
        createPortal(
          <div
            role="menu"
            onClick={(e) => e.stopPropagation()}
            style={{
              position: "fixed",
              top: coords.top,
              right: coords.right,
              zIndex: 9999,
              minWidth: 170,
              background: UI.surfaceRaised,
              border: `1px solid ${UI.border}`,
              borderRadius: 8,
              padding: 4,
              boxShadow: "0 10px 30px rgba(var(--rgb-shade), calc(0.5 * var(--shade-k)))",
            }}
          >
            {items.map((it) => (
              <button
                key={it.label}
                type="button"
                role="menuitem"
                onClick={() => {
                  setOpen(false);
                  it.onClick();
                }}
                style={{
                  display: "block",
                  width: "100%",
                  textAlign: "left",
                  background: "transparent",
                  border: "none",
                  borderRadius: 6,
                  padding: "7px 10px",
                  fontSize: 12.5,
                  cursor: "pointer",
                  color: it.danger ? UI.red : UI.text3,
                }}
              >
                {it.label}
              </button>
            ))}
          </div>,
          document.body,
        )}
    </div>
  );
}

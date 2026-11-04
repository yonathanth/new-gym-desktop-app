import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import {
  inventoryAssignments,
  inventoryCancel,
  inventoryCounts,
  inventoryHolders,
  inventoryHoldings,
  inventoryItemDelete,
  inventoryItems,
  inventoryMovementDelete,
  inventoryMovements,
  inventoryRespond,
  inventoryVerify,
  type AssignmentDto,
  type AssignmentStatus,
  type HolderDto,
  type HoldingDto,
  type InventoryItemDto,
  type StockCountDto,
  type StockMovementDto,
} from "../api/tauri";
import { useAuth } from "../AuthContext";
import ConfirmModal from "../components/ConfirmModal";
import {
  Badge,
  CardGrid,
  Chip,
  EmptyState,
  ErrorBanner,
  Page,
  PageHeader,
  SectionTitle,
  SegTabs,
  SummaryCard,
  TableCard,
  TD,
  TH,
  Toolbar,
  UI,
  type Tone,
} from "../components/ui/PageKit";
import {
  HandOverModal,
  ItemModal,
  ReportRemainingModal,
  ReturnModal,
  RowMenu,
  StockModal,
  VoidCountModal,
} from "../components/InventoryModals";
import { MOVEMENT_LABELS, announceInventoryChange, describeQty, errorText, etb } from "../utils/inventory";

type Tab = "mine" | "store" | "staff" | "handovers" | "sales" | "assets" | "history";

type Dialog =
  | { kind: "item"; item?: InventoryItemDto | null; itemKind: "sellable" | "asset" }
  | { kind: "stock"; item: InventoryItemDto; mode: "add" | "adjust" }
  | { kind: "assign"; item: InventoryItemDto }
  | { kind: "transfer"; holding: HoldingDto }
  | { kind: "return"; holding: HoldingDto }
  | { kind: "report"; holding: HoldingDto }
  | { kind: "void"; count: StockCountDto };

const STATUS_TONE: Record<AssignmentStatus, Tone> = {
  pending: "warn",
  accepted: "good",
  rejected: "bad",
  cancelled: "neutral",
};

function when(iso?: string | null): string {
  if (!iso) return "-";
  // SQLite timestamps are UTC without saying so.
  const d = new Date(/[zZ]|[+-]\d\d:?\d\d$/.test(iso) ? iso : `${iso.replace(" ", "T")}Z`);
  return isNaN(d.getTime()) ? iso : d.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

function Table({ head, children, minWidth }: { head: string[]; children: ReactNode; minWidth?: number }) {
  return (
    <TableCard minWidth={minWidth}>
      <thead>
        <tr>
          {head.map((h) => (
            <th key={h} style={TH}>
              {h}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>{children}</tbody>
    </TableCard>
  );
}

function Actions({ children }: { children: ReactNode }) {
  return <div style={{ display: "flex", gap: 6, justifyContent: "flex-end", flexWrap: "wrap" }}>{children}</div>;
}

const small = { fontSize: 12, padding: "5px 10px" };

export default function InventoryPage() {
  const { currentUser, canManageStaff, isManager: isAdmin, can } = useAuth();
  // Sales carry money: their own permission, not just the stock-room role.
  const canSales = can("inventory.sales.view");
  const me = currentUser?.id ?? 0;
  const manager = canManageStaff;
  const [tab, setTab] = useState<Tab>("mine");
  const [items, setItems] = useState<InventoryItemDto[]>([]);
  const [holdings, setHoldings] = useState<HoldingDto[]>([]);
  const [assignments, setAssignments] = useState<AssignmentDto[]>([]);
  const [counts, setCounts] = useState<StockCountDto[]>([]);
  const [holders, setHolders] = useState<HolderDto[]>([]);
  const [movements, setMovements] = useState<StockMovementDto[]>([]);
  const [statusFilter, setStatusFilter] = useState<AssignmentStatus | "all">("pending");
  const [historyItem, setHistoryItem] = useState<number | "">("");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [busyId, setBusyId] = useState<number | null>(null);
  const [issues, setIssues] = useState<string[] | null>(null);
  // Deleting is for mistakes only, and for admins only.
  const [toDelete, setToDelete] = useState<
    { kind: "item"; item: InventoryItemDto } | { kind: "entry"; movement: StockMovementDto } | null
  >(null);

  const load = useCallback(async () => {
    setError(null);
    try {
      const [it, hold, asg, cnt, who] = await Promise.all([
        inventoryItems(undefined, manager),
        inventoryHoldings(),
        inventoryAssignments({ limit: 300 }),
        inventoryCounts({ limit: 300 }),
        inventoryHolders(),
      ]);
      setItems(it);
      setHoldings(hold);
      setAssignments(asg);
      setCounts(cnt);
      setHolders(who);
    } catch (e) {
      setError(errorText(e, "Could not load inventory"));
    } finally {
      setLoading(false);
    }
  }, [manager]);

  useEffect(() => {
    load();
  }, [load]);

  useEffect(() => {
    if (tab !== "history") return;
    inventoryMovements({ limit: 300, item_id: historyItem === "" ? undefined : historyItem })
      .then(setMovements)
      .catch((e) => setError(errorText(e, "Could not load the history")));
  }, [tab, historyItem, items]);

  const changed = (message?: string) => {
    setDialog(null);
    if (message) setNotice(message);
    announceInventoryChange();
    load();
  };

  const sellable = items.filter((i) => i.kind === "sellable");
  const assets = items.filter((i) => i.kind === "asset");
  const myHoldings = holdings.filter((h) => h.holder_user_id === me);
  const waitingForMe = assignments.filter((a) => a.status === "pending" && a.to_user_id === me);
  const sentByMe = assignments.filter((a) => a.status === "pending" && a.to_user_id !== me && (a.created_by === me || a.from_user_id === me));
  const pendingAll = assignments.filter((a) => a.status === "pending");
  const shownAssignments = statusFilter === "all" ? assignments : assignments.filter((a) => a.status === statusFilter);

  const respond = async (a: AssignmentDto, accept: boolean) => {
    setBusyId(a.id);
    try {
      await inventoryRespond(a.id, accept);
      changed(accept ? `Accepted ${describeQty(a.qty_base, a)} of ${a.item_name}` : `Rejected ${a.item_name}; it went back`);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusyId(null);
    }
  };

  const cancel = async (a: AssignmentDto) => {
    setBusyId(a.id);
    try {
      await inventoryCancel(a.id);
      changed(`Cancelled the hand-over of ${a.item_name}`);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusyId(null);
    }
  };

  const confirmDelete = async () => {
    const d = toDelete;
    setToDelete(null);
    if (!d) return;
    try {
      if (d.kind === "item") {
        await inventoryItemDelete(d.item.id);
        changed(`Deleted ${d.item.name}`);
      } else {
        await inventoryMovementDelete(d.movement.id);
        setMovements((ms) => ms.filter((m) => m.id !== d.movement.id));
        changed(`Deleted the entry for ${describeQty(d.movement.qty_base, d.movement)} of ${d.movement.item_name}`);
      }
    } catch (e) {
      setError(errorText(e, "Could not delete it"));
    }
  };

  /** Entries that only ever touched the store: the only ones an admin may delete. */
  const storeOnly = (t: string) => ["stock_in", "adjust_in", "adjust_out", "asset_add", "asset_dispose"].includes(t);

  const verify = async () => {
    try {
      setIssues(await inventoryVerify());
    } catch (e) {
      setError(errorText(e));
    }
  };

  const tabs = useMemo(() => {
    const list: Array<{ id: Tab; label: string; count?: number }> = [
      { id: "mine", label: "My stock", count: waitingForMe.length || undefined },
      { id: "store", label: "Store" },
    ];
    // Beyond their own stock, the desk sees only what the permission matrix gives them.
    if (can("inventory.staff.view")) list.push({ id: "staff", label: "With staff" });
    list.push({ id: "handovers", label: "Hand-overs", count: pendingAll.length || undefined });
    if (canSales) list.push({ id: "sales", label: "Sales" });
    if (can("inventory.assets.view")) list.push({ id: "assets", label: "Assets" });
    if (can("inventory.history.view")) list.push({ id: "history", label: "History" });
    return list;
  }, [can, canSales, waitingForMe.length, pendingAll.length]);

  const headerActions = manager && (
    <>
      {(tab === "store" || tab === "assets") && (
        <button
          type="button"
          className="button primary"
          onClick={() => setDialog({ kind: "item", itemKind: tab === "assets" ? "asset" : "sellable" })}
        >
          {tab === "assets" ? "+ New asset" : "+ New product"}
        </button>
      )}
      <button type="button" className="button ghost" onClick={verify} title="Replays the history against the stock figures">
        Check figures
      </button>
    </>
  );

  return (
    <Page>
      <PageHeader left={<SegTabs tabs={tabs} value={tab} onChange={setTab} />} right={headerActions || undefined} />

      {error && <ErrorBanner>{error}</ErrorBanner>}
      {notice && (
        <div
          onClick={() => setNotice(null)}
          style={{ background: "rgba(74, 222, 128, 0.1)", border: "1px solid rgba(74, 222, 128, 0.3)", color: UI.green, padding: "10px 14px", borderRadius: 8, fontSize: 13, cursor: "pointer" }}
        >
          {notice}
        </div>
      )}
      {issues && (
        <div
          onClick={() => setIssues(null)}
          style={{
            border: `1px solid ${issues.length ? "rgba(251, 191, 36, 0.4)" : "rgba(74, 222, 128, 0.3)"}`,
            background: issues.length ? "rgba(251, 191, 36, 0.08)" : "rgba(74, 222, 128, 0.08)",
            color: issues.length ? UI.amber : UI.green,
            padding: "10px 14px",
            borderRadius: 8,
            fontSize: 13,
            cursor: "pointer",
          }}
        >
          {issues.length ? (
            <>
              <strong>The figures do not add up:</strong>
              <ul style={{ margin: "6px 0 0", paddingLeft: 18 }}>
                {issues.map((i) => (
                  <li key={i}>{i}</li>
                ))}
              </ul>
            </>
          ) : (
            "Every stock figure matches its history."
          )}
        </div>
      )}

      {loading ? (
        <EmptyState title="Loading inventory..." />
      ) : tab === "mine" ? (
        <>
          <CardGrid>
            <SummaryCard label="Waiting for you" value={waitingForMe.length} sub="Accept to take them on" />
            <SummaryCard label="Products you hold" value={myHoldings.length} />
            <SummaryCard label="Sent, not yet accepted" value={sentByMe.length} />
          </CardGrid>

          {waitingForMe.length > 0 && (
            <>
              <SectionTitle title="Waiting for you" sub="Nothing is yours until you accept it" />
              <Table head={["When", "Product", "Quantity", "From", ""]}>
                {waitingForMe.map((a) => (
                  <tr key={a.id}>
                    <td style={TD}>{when(a.created_at)}</td>
                    <td style={{ ...TD, color: UI.text, fontWeight: 600 }}>{a.item_name}</td>
                    <td style={TD}>{describeQty(a.qty_base, a)}</td>
                    <td style={TD}>{a.kind === "assign" ? `Store (by ${a.created_by_username ?? "-"})` : a.from_username}</td>
                    <td style={TD}>
                      <Actions>
                        <button type="button" className="button primary" style={small} disabled={busyId === a.id} onClick={() => respond(a, true)}>
                          Accept
                        </button>
                        <button type="button" className="button ghost" style={small} disabled={busyId === a.id} onClick={() => respond(a, false)}>
                          Reject
                        </button>
                      </Actions>
                    </td>
                  </tr>
                ))}
              </Table>
            </>
          )}

          <SectionTitle title="What you hold" sub="Report what is left at the end of your shift; the difference is booked as sold" />
          {myHoldings.length === 0 ? (
            <EmptyState title="You hold no stock" sub="Stock a supervisor assigns to you appears here once you accept it." />
          ) : (
            <Table head={["Product", "You hold", "Price", ""]}>
              {myHoldings.map((h) => (
                <tr key={h.item_id}>
                  <td style={{ ...TD, color: UI.text, fontWeight: 600 }}>{h.item_name}</td>
                  <td style={TD}>{describeQty(h.qty_base, h)}</td>
                  <td style={TD}>
                    {etb(h.unit_price)} / {h.unit_name}
                    {h.pack_price != null && h.pack_name ? ` · ${etb(h.pack_price)} / ${h.pack_name}` : ""}
                  </td>
                  <td style={TD}>
                    <Actions>
                      <button type="button" className="button primary" style={small} onClick={() => setDialog({ kind: "report", holding: h })}>
                        Report what is left
                      </button>
                      <button type="button" className="button ghost" style={small} onClick={() => setDialog({ kind: "transfer", holding: h })}>
                        Pass on
                      </button>
                      <button type="button" className="button ghost" style={small} onClick={() => setDialog({ kind: "return", holding: h })}>
                        Return to store
                      </button>
                    </Actions>
                  </td>
                </tr>
              ))}
            </Table>
          )}

          {sentByMe.length > 0 && (
            <>
              <SectionTitle title="Sent, waiting for acceptance" />
              <Table head={["When", "Product", "Quantity", "To", ""]}>
                {sentByMe.map((a) => (
                  <tr key={a.id}>
                    <td style={TD}>{when(a.created_at)}</td>
                    <td style={{ ...TD, color: UI.text }}>{a.item_name}</td>
                    <td style={TD}>{describeQty(a.qty_base, a)}</td>
                    <td style={TD}>{a.to_username}</td>
                    <td style={TD}>
                      <Actions>
                        <button type="button" className="button ghost" style={small} disabled={busyId === a.id} onClick={() => cancel(a)}>
                          Cancel
                        </button>
                      </Actions>
                    </td>
                  </tr>
                ))}
              </Table>
            </>
          )}
        </>
      ) : tab === "store" ? (
        sellable.length === 0 ? (
          <EmptyState title="No products yet" sub={manager ? "Add a product, then add its stock." : "A supervisor adds products here."} />
        ) : (
          <Table head={["Product", "Price", "In store", "With staff", "Pending", "Sold", ""]} minWidth={860}>
            {sellable.map((i) => (
              <tr key={i.id} style={{ opacity: i.is_active ? 1 : 0.55 }}>
                <td style={TD}>
                  <div style={{ color: UI.text, fontWeight: 600 }}>{i.name}</div>
                  <div style={{ fontSize: 11.5, color: UI.faint }}>
                    {i.pack_name && i.units_per_pack ? `1 ${i.pack_name} = ${i.units_per_pack} ${i.unit_name}s` : `Per ${i.unit_name}`}
                    {!i.is_active && " · inactive"}
                  </div>
                </td>
                <td style={TD}>
                  {etb(i.unit_price)}
                  {i.pack_price != null && <div style={{ fontSize: 11.5, color: UI.faint }}>{etb(i.pack_price)} / {i.pack_name}</div>}
                </td>
                <td style={{ ...TD, color: i.store_qty === 0 ? UI.red : UI.text }}>{describeQty(i.store_qty, i)}</td>
                <td style={TD}>{describeQty(i.held_qty, i)}</td>
                <td style={{ ...TD, color: i.pending_qty ? UI.amber : UI.faint }}>{i.pending_qty ? describeQty(i.pending_qty, i) : "-"}</td>
                <td style={TD}>{describeQty(i.sold_qty, i)}</td>
                <td style={TD}>
                  {manager && (
                    <Actions>
                      <button type="button" className="button primary" style={small} disabled={!i.is_active} onClick={() => setDialog({ kind: "assign", item: i })}>
                        Assign
                      </button>
                      <button type="button" className="button ghost" style={small} disabled={!i.is_active} onClick={() => setDialog({ kind: "stock", item: i, mode: "add" })}>
                        Add stock
                      </button>
                      <button type="button" className="button ghost" style={small} onClick={() => setDialog({ kind: "stock", item: i, mode: "adjust" })}>
                        Correct
                      </button>
                      <button type="button" className="button ghost" style={small} onClick={() => setDialog({ kind: "item", item: i, itemKind: "sellable" })}>
                        Edit
                      </button>
                      {isAdmin && <RowMenu items={[{ label: "Delete product", danger: true, onClick: () => setToDelete({ kind: "item", item: i }) }]} />}
                    </Actions>
                  )}
                </td>
              </tr>
            ))}
          </Table>
        )
      ) : tab === "staff" ? (
        holdings.length === 0 ? (
          <EmptyState title="Nobody holds any stock" />
        ) : (
          <Table head={["Held by", "Product", "Quantity", "Since", ""]}>
            {holdings.map((h) => (
              <tr key={`${h.holder_user_id}-${h.item_id}`}>
                <td style={{ ...TD, color: UI.text, fontWeight: 600 }}>
                  {h.holder_username}
                  {h.holder_user_id === me && <span style={{ color: UI.faint, fontWeight: 400 }}> (you)</span>}
                </td>
                <td style={TD}>{h.item_name}</td>
                <td style={TD}>{describeQty(h.qty_base, h)}</td>
                <td style={TD}>{when(h.updated_at)}</td>
                <td style={TD}>
                  <Actions>
                    {h.holder_user_id === me && (
                      <button type="button" className="button ghost" style={small} onClick={() => setDialog({ kind: "transfer", holding: h })}>
                        Reassign
                      </button>
                    )}
                    <button type="button" className="button ghost" style={small} onClick={() => setDialog({ kind: "return", holding: h })}>
                      Return to store
                    </button>
                  </Actions>
                </td>
              </tr>
            ))}
          </Table>
        )
      ) : tab === "handovers" ? (
        <>
          <Toolbar>
            {(["pending", "accepted", "rejected", "cancelled", "all"] as const).map((s) => (
              <Chip
                key={s}
                on={statusFilter === s}
                label={s === "all" ? "All" : s[0].toUpperCase() + s.slice(1)}
                count={s === "all" ? assignments.length : assignments.filter((a) => a.status === s).length}
                onClick={() => setStatusFilter(s)}
              />
            ))}
          </Toolbar>
          {shownAssignments.length === 0 ? (
            <EmptyState title="No hand-overs here" />
          ) : (
            <Table head={["When", "Product", "Quantity", "From", "To", "Status", ""]} minWidth={820}>
              {shownAssignments.map((a) => (
                <tr key={a.id}>
                  <td style={TD}>{when(a.created_at)}</td>
                  <td style={{ ...TD, color: UI.text }}>{a.item_name}</td>
                  <td style={TD}>{describeQty(a.qty_base, a)}</td>
                  <td style={TD}>{a.kind === "assign" ? "Store" : a.from_username}</td>
                  <td style={TD}>{a.to_username}</td>
                  <td style={TD}>
                    <Badge tone={STATUS_TONE[a.status]}>{a.status}</Badge>
                    {a.responded_at && <div style={{ fontSize: 11, color: UI.faint, marginTop: 3 }}>{when(a.responded_at)}</div>}
                  </td>
                  <td style={TD}>
                    <Actions>
                      {a.status === "pending" && a.to_user_id === me && (
                        <>
                          <button type="button" className="button primary" style={small} disabled={busyId === a.id} onClick={() => respond(a, true)}>
                            Accept
                          </button>
                          <button type="button" className="button ghost" style={small} disabled={busyId === a.id} onClick={() => respond(a, false)}>
                            Reject
                          </button>
                        </>
                      )}
                      {a.status === "pending" && (manager || a.created_by === me) && a.to_user_id !== me && (
                        <button type="button" className="button ghost" style={small} disabled={busyId === a.id} onClick={() => cancel(a)}>
                          Cancel
                        </button>
                      )}
                    </Actions>
                  </td>
                </tr>
              ))}
            </Table>
          )}
        </>
      ) : tab === "sales" ? (
        counts.length === 0 ? (
          <EmptyState title="No stock reports yet" sub="A sale is recorded when a holder reports what is left." />
        ) : (
          <Table head={["When", "Product", "By", "Had", "Left", "Sold", "Amount", ""]} minWidth={900}>
            {counts.map((c) => (
              <tr key={c.id} style={{ opacity: c.voided_at ? 0.55 : 1 }}>
                <td style={TD}>{when(c.created_at)}</td>
                <td style={{ ...TD, color: UI.text }}>{c.item_name}</td>
                <td style={TD}>{c.holder_username}</td>
                <td style={TD}>{describeQty(c.expected_qty_base, c)}</td>
                <td style={TD}>{describeQty(c.remaining_qty_base, c)}</td>
                <td style={TD}>{describeQty(c.sold_qty_base, c)}</td>
                <td style={{ ...TD, fontFamily: "monospace", textDecoration: c.voided_at ? "line-through" : undefined }}>
                  {etb(c.amount)}
                  {c.payment_method_name && <div style={{ fontSize: 11, color: UI.faint, fontFamily: "inherit" }}>{c.payment_method_name}</div>}
                </td>
                <td style={TD}>
                  <Actions>
                    {c.voided_at ? (
                      <Badge tone="bad">void{c.void_reason ? `: ${c.void_reason}` : ""}</Badge>
                    ) : (
                      manager &&
                      c.sold_qty_base > 0 && (
                        <button type="button" className="button ghost" style={small} onClick={() => setDialog({ kind: "void", count: c })}>
                          Void
                        </button>
                      )
                    )}
                  </Actions>
                </td>
              </tr>
            ))}
          </Table>
        )
      ) : tab === "assets" ? (
        assets.length === 0 ? (
          <EmptyState title="No assets recorded" sub="Gym machines and equipment you want to keep track of." />
        ) : (
          <Table head={["Asset", "Quantity", "Location", "Condition", "Serial", ""]}>
            {assets.map((i) => (
              <tr key={i.id} style={{ opacity: i.is_active ? 1 : 0.55 }}>
                <td style={TD}>
                  <div style={{ color: UI.text, fontWeight: 600 }}>{i.name}</div>
                  {i.notes && <div style={{ fontSize: 11.5, color: UI.faint }}>{i.notes}</div>}
                </td>
                <td style={TD}>{describeQty(i.store_qty, i)}</td>
                <td style={TD}>{i.asset_location ?? "-"}</td>
                <td style={TD}>{i.asset_condition ?? "-"}</td>
                <td style={TD}>{i.asset_serial ?? "-"}</td>
                <td style={TD}>
                  {manager && (
                    <Actions>
                      <button type="button" className="button ghost" style={small} onClick={() => setDialog({ kind: "stock", item: i, mode: "add" })}>
                        Add
                      </button>
                      <button type="button" className="button ghost" style={small} onClick={() => setDialog({ kind: "stock", item: i, mode: "adjust" })}>
                        Adjust
                      </button>
                      <button type="button" className="button ghost" style={small} onClick={() => setDialog({ kind: "item", item: i, itemKind: "asset" })}>
                        Edit
                      </button>
                      {isAdmin && <RowMenu items={[{ label: "Delete asset", danger: true, onClick: () => setToDelete({ kind: "item", item: i }) }]} />}
                    </Actions>
                  )}
                </td>
              </tr>
            ))}
          </Table>
        )
      ) : (
        <>
          <Toolbar>
            <select
              className="input"
              value={historyItem}
              onChange={(e) => setHistoryItem(e.target.value === "" ? "" : Number(e.target.value))}
              style={{ minWidth: 200 }}
            >
              <option value="">All items</option>
              {items.map((i) => (
                <option key={i.id} value={i.id}>
                  {i.name}
                </option>
              ))}
            </select>
            <span style={{ fontSize: 12, color: UI.faint }}>Every change to stock, newest first. Nothing here can be edited.</span>
          </Toolbar>
          {movements.length === 0 ? (
            <EmptyState title="No stock movements yet" />
          ) : (
            <Table head={["When", "Item", "What", "Quantity", "From", "To", "By", "Note", ""]} minWidth={960}>
              {movements.map((m) => (
                <tr key={m.id}>
                  <td style={TD}>{when(m.created_at)}</td>
                  <td style={{ ...TD, color: UI.text }}>{m.item_name}</td>
                  <td style={TD}>{MOVEMENT_LABELS[m.type] ?? m.type}</td>
                  <td style={TD}>
                    {describeQty(m.qty_base, m)}
                    {m.amount != null && m.type === "sale" && <div style={{ fontSize: 11, color: UI.green }}>{etb(m.amount)}</div>}
                  </td>
                  <td style={TD}>{m.from_bucket === "holder" ? m.from_username : m.from_bucket}</td>
                  <td style={TD}>{m.to_bucket === "holder" || m.to_bucket === "pending" ? `${m.to_bucket === "pending" ? "pending: " : ""}${m.to_username ?? ""}` : m.to_bucket}</td>
                  <td style={TD}>{m.actor_username}</td>
                  <td style={{ ...TD, color: UI.faint }}>{m.reason}</td>
                  <td style={TD}>
                    {isAdmin && storeOnly(m.type) && (
                      <RowMenu items={[{ label: "Delete this entry", danger: true, onClick: () => setToDelete({ kind: "entry", movement: m }) }]} />
                    )}
                  </td>
                </tr>
              ))}
            </Table>
          )}
        </>
      )}

      <ConfirmModal
        open={!!toDelete}
        danger
        title={toDelete?.kind === "item" ? `Delete ${toDelete.item.name}?` : "Delete this stock entry?"}
        message={
          toDelete?.kind === "item"
            ? "Only for something added by mistake. It and its store stock are removed. Anything already handed out or sold cannot be deleted; retire it instead."
            : toDelete
              ? `${MOVEMENT_LABELS[toDelete.movement.type] ?? toDelete.movement.type}: ${describeQty(toDelete.movement.qty_base, toDelete.movement)} of ${toDelete.movement.item_name}. The store count is put back as if it never happened. The deletion is kept in the activity log.`
              : undefined
        }
        confirmLabel="Delete"
        onConfirm={confirmDelete}
        onClose={() => setToDelete(null)}
      />

      {dialog?.kind === "item" && (
        <ItemModal item={dialog.item} kind={dialog.itemKind} onClose={() => setDialog(null)} onSaved={() => changed("Saved")} />
      )}
      {dialog?.kind === "stock" && (
        <StockModal item={dialog.item} mode={dialog.mode} onClose={() => setDialog(null)} onSaved={() => changed("Stock updated")} />
      )}
      {dialog?.kind === "assign" && (
        <HandOverModal
          item={dialog.item}
          available={dialog.item.store_qty}
          fromStore
          holders={holders}
          selfId={me}
          onClose={() => setDialog(null)}
          onSaved={() => changed("Handed over; it is pending until accepted")}
        />
      )}
      {dialog?.kind === "transfer" && (
        <HandOverModal
          item={{ ...dialog.holding, id: dialog.holding.item_id, name: dialog.holding.item_name }}
          available={dialog.holding.qty_base}
          fromStore={false}
          holders={holders}
          selfId={me}
          onClose={() => setDialog(null)}
          onSaved={() => changed("Passed on; it is pending until accepted")}
        />
      )}
      {dialog?.kind === "return" && (
        <ReturnModal holding={dialog.holding} onClose={() => setDialog(null)} onSaved={() => changed("Returned to the store")} />
      )}
      {dialog?.kind === "report" && (
        <ReportRemainingModal
          holding={dialog.holding}
          onClose={() => setDialog(null)}
          onSaved={(c) =>
            changed(
              c.sold_qty_base > 0
                ? `Recorded: ${describeQty(c.sold_qty_base, c)} sold for ${etb(c.amount)}`
                : "Count recorded; nothing sold",
            )
          }
        />
      )}
      {dialog?.kind === "void" && (
        <VoidCountModal count={dialog.count} onClose={() => setDialog(null)} onSaved={() => changed("Report voided")} />
      )}
    </Page>
  );
}

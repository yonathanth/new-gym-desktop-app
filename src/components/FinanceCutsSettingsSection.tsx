import { useState, useEffect } from "react";
import type { FinanceCutDto } from "../api/tauri";
import {
  financeCutList,
  financeCutDelete,
  financeCutToggleActive,
} from "../api/tauri";
import FinanceCutModal from "./FinanceCutModal";
import ConfirmModal from "./ConfirmModal";

export default function FinanceCutsSettingsSection() {
  const [cuts, setCuts] = useState<FinanceCutDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [modalOpen, setModalOpen] = useState(false);
  const [editingCut, setEditingCut] = useState<FinanceCutDto | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<number | null>(null);

  const loadCuts = async () => {
    setLoading(true);
    setError(null);
    try {
      const data = await financeCutList();
      setCuts(Array.isArray(data) ? data : []);
    } catch (err: any) {
      setError(err?.message || "Failed to load finance cuts");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadCuts();
  }, []);

  const handleToggleActive = async (cut: FinanceCutDto) => {
    try {
      const newStatus = await financeCutToggleActive(cut.id);
      setCuts((prev) =>
        prev.map((c) => (c.id === cut.id ? { ...c, is_active: newStatus } : c))
      );
    } catch (err: any) {
      setError(err?.message || "Failed to update cut status");
    }
  };

  const handleDelete = async () => {
    if (!confirmDeleteId) return;
    try {
      await financeCutDelete(confirmDeleteId);
      setConfirmDeleteId(null);
      await loadCuts();
    } catch (err: any) {
      setError(err?.message || "Failed to delete finance cut");
    }
  };

  const activeCount = cuts.filter((c) => c.is_active).length;
  const universalCount = cuts.filter((c) => c.applies_to_all).length;
  const targetedCount = cuts.filter((c) => !c.applies_to_all).length;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 20 }}>
      {/* Header & Add Button */}
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "flex-start",
          flexWrap: "wrap",
          gap: 12,
        }}
      >
        <div>
          <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: "var(--c-ffffff)" }}>
            Finance Cuts & Deductions
          </h3>
          <p style={{ margin: "4px 0 0 0", fontSize: 12.5, color: "var(--c-a1a1aa)", maxWidth: 620 }}>
            Configure automatic deductions and revenue shares (e.g. VAT, partnership splits, trainer commissions).
            Payment records and ledger summaries dynamically compute Gross and Net amounts based on active cuts.
          </p>
        </div>

        <button
          type="button"
          className="button primary"
          onClick={() => {
            setEditingCut(null);
            setModalOpen(true);
          }}
          style={{ fontSize: 13, padding: "7px 16px" }}
        >
          + Add Finance Cut
        </button>
      </div>

      {/* Overview Stat Cards */}
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(auto-fit, minmax(180px, 1fr))",
          gap: 12,
        }}
      >
        <div
          style={{
            background: "rgba(var(--rgb-ov), 0.03)",
            border: "1px solid var(--c-27272a)",
            borderRadius: 8,
            padding: "12px 16px",
          }}
        >
          <div style={{ fontSize: 11.5, color: "var(--c-a1a1aa)", textTransform: "uppercase" }}>Total Configured</div>
          <div style={{ fontSize: 20, fontWeight: 700, color: "var(--c-ffffff)", marginTop: 4 }}>{cuts.length}</div>
        </div>

        <div
          style={{
            background: "rgba(var(--rgb-green), 0.06)",
            border: "1px solid rgba(var(--rgb-green), 0.2)",
            borderRadius: 8,
            padding: "12px 16px",
          }}
        >
          <div style={{ fontSize: 11.5, color: "var(--c-4ade80)", textTransform: "uppercase" }}>Active (Applied)</div>
          <div style={{ fontSize: 20, fontWeight: 700, color: "var(--c-4ade80)", marginTop: 4 }}>{activeCount}</div>
        </div>

        <div
          style={{
            background: "rgba(var(--rgb-ov), 0.03)",
            border: "1px solid var(--c-27272a)",
            borderRadius: 8,
            padding: "12px 16px",
          }}
        >
          <div style={{ fontSize: 11.5, color: "var(--c-a1a1aa)", textTransform: "uppercase" }}>Universal (All Offerings)</div>
          <div style={{ fontSize: 20, fontWeight: 700, color: "var(--c-ffffff)", marginTop: 4 }}>{universalCount}</div>
        </div>

        <div
          style={{
            background: "rgba(var(--rgb-ov), 0.03)",
            border: "1px solid var(--c-27272a)",
            borderRadius: 8,
            padding: "12px 16px",
          }}
        >
          <div style={{ fontSize: 11.5, color: "var(--c-a1a1aa)", textTransform: "uppercase" }}>Targeted Offerings</div>
          <div style={{ fontSize: 20, fontWeight: 700, color: "var(--c-ffffff)", marginTop: 4 }}>{targetedCount}</div>
        </div>
      </div>

      {error && (
        <div
          style={{
            padding: "10px 14px",
            background: "rgba(239, 68, 68, 0.12)",
            border: "1px solid rgba(239, 68, 68, 0.3)",
            borderRadius: 8,
            color: "var(--c-fca5a5)",
            fontSize: 13,
          }}
        >
          {error}
        </div>
      )}

      {/* Table of Cuts */}
      {loading ? (
        <div style={{ textAlign: "center", padding: 32, color: "var(--c-a1a1aa)", fontSize: 13 }}>
          Loading finance cuts...
        </div>
      ) : cuts.length === 0 ? (
        <div
          style={{
            padding: 40,
            textAlign: "center",
            background: "rgba(var(--rgb-ov), 0.02)",
            borderRadius: 10,
            border: "1px dashed var(--c-27272a)",
          }}
        >
          <div style={{ fontSize: 14, fontWeight: 600, color: "var(--c-ffffff)" }}>No finance cuts configured</div>
          <div style={{ fontSize: 12, color: "var(--c-a1a1aa)", marginTop: 4 }}>
            Create cuts like VAT (15%), partnership splits, or trainer fees to calculate dynamic net revenues.
          </div>
        </div>
      ) : (
        <div
          style={{
            background: "rgba(var(--rgb-ov), 0.02)",
            border: "1px solid var(--c-27272a)",
            borderRadius: 10,
            overflow: "hidden",
          }}
        >
          <table style={{ width: "100%", borderCollapse: "collapse", fontSize: 13, textAlign: "left" }}>
            <thead>
              <tr style={{ borderBottom: "1px solid var(--c-27272a)", background: "rgba(var(--rgb-ov), 0.03)" }}>
                <th style={{ padding: "12px 16px", color: "var(--c-a1a1aa)", fontWeight: 600, fontSize: 11.5, textTransform: "uppercase" }}>Cut / Tax Name</th>
                <th style={{ padding: "12px 16px", color: "var(--c-a1a1aa)", fontWeight: 600, fontSize: 11.5, textTransform: "uppercase" }}>Deduction Rate</th>
                <th style={{ padding: "12px 16px", color: "var(--c-a1a1aa)", fontWeight: 600, fontSize: 11.5, textTransform: "uppercase" }}>Scope</th>
                <th style={{ padding: "12px 16px", color: "var(--c-a1a1aa)", fontWeight: 600, fontSize: 11.5, textTransform: "uppercase" }}>Application Status</th>
                <th style={{ padding: "12px 16px", color: "var(--c-a1a1aa)", fontWeight: 600, fontSize: 11.5, textTransform: "uppercase", textAlign: "right" }}>Actions</th>
              </tr>
            </thead>
            <tbody>
              {cuts.map((cut) => {
                return (
                  <tr
                    key={cut.id}
                    style={{
                      borderBottom: "1px solid var(--c-1f1f23)",
                      transition: "background 0.1s ease",
                    }}
                  >
                    {/* Name & Description */}
                    <td style={{ padding: "12px 16px" }}>
                      <div style={{ fontWeight: 600, color: "var(--c-ffffff)" }}>{cut.name}</div>
                      {cut.description && (
                        <div style={{ fontSize: 11.5, color: "var(--c-a1a1aa)", marginTop: 2 }}>{cut.description}</div>
                      )}
                    </td>

                    {/* Value */}
                    <td style={{ padding: "12px 16px" }}>
                      <span
                        style={{
                          background: "rgba(var(--rgb-ov), 0.08)",
                          border: "1px solid rgba(var(--rgb-ov), 0.2)",
                          color: "var(--c-ffffff)",
                          fontWeight: 700,
                          padding: "3px 8px",
                          borderRadius: 6,
                          fontSize: 12.5,
                          fontFamily: "monospace",
                        }}
                      >
                        {cut.cut_type === "percentage" ? `${cut.value}%` : `${cut.value} ETB`}
                      </span>
                    </td>

                    {/* Scope */}
                    <td style={{ padding: "12px 16px" }}>
                      {cut.applies_to_all ? (
                        <span style={{ fontSize: 12, color: "var(--c-4ade80)", fontWeight: 500 }}>
                          All Services
                        </span>
                      ) : (
                        <span
                          style={{
                            fontSize: 11.5,
                            color: "var(--c-93c5fd)",
                            background: "rgba(59, 130, 246, 0.12)",
                            padding: "2px 8px",
                            borderRadius: 4,
                            border: "1px solid rgba(59, 130, 246, 0.25)",
                          }}
                        >
                          {cut.targets ? `${cut.targets.length} Specific Offering(s)` : "Targeted"}
                        </span>
                      )}
                    </td>

                    {/* Active Toggle Switch */}
                    <td style={{ padding: "12px 16px" }}>
                      <label
                        style={{
                          display: "inline-flex",
                          alignItems: "center",
                          gap: 8,
                          cursor: "pointer",
                        }}
                      >
                        <input
                          type="checkbox"
                          checked={cut.is_active}
                          onChange={() => handleToggleActive(cut)}
                          style={{ accentColor: "var(--c-4ade80)", width: 16, height: 16, cursor: "pointer" }}
                        />
                        <span
                          style={{
                            fontSize: 12,
                            fontWeight: 600,
                            color: cut.is_active ? "var(--c-4ade80)" : "var(--c-a1a1aa)",
                          }}
                        >
                          {cut.is_active ? "Applied" : "Disabled"}
                        </span>
                      </label>
                    </td>

                    {/* Actions */}
                    <td style={{ padding: "12px 16px", textAlign: "right" }}>
                      <div style={{ display: "inline-flex", gap: 6 }}>
                        <button
                          type="button"
                          className="button ghost"
                          onClick={() => {
                            setEditingCut(cut);
                            setModalOpen(true);
                          }}
                          style={{ padding: "4px 8px", fontSize: 11.5 }}
                        >
                          Edit
                        </button>
                        <button
                          type="button"
                          className="button danger"
                          onClick={() => setConfirmDeleteId(cut.id)}
                          style={{ padding: "4px 8px", fontSize: 11.5 }}
                        >
                          Delete
                        </button>
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}

      {/* Modal for Add / Edit */}
      {modalOpen && (
        <FinanceCutModal
          open={modalOpen}
          editingCut={editingCut}
          onClose={() => {
            setModalOpen(false);
            setEditingCut(null);
          }}
          onSaved={loadCuts}
        />
      )}

      {/* Delete Confirmation Modal */}
      {confirmDeleteId && (
        <ConfirmModal
          open={Boolean(confirmDeleteId)}
          title="Delete Finance Cut"
          message="Are you sure you want to delete this finance cut? It will no longer be applied to calculations."
          danger
          confirmLabel="Delete Cut"
          onClose={() => setConfirmDeleteId(null)}
          onConfirm={handleDelete}
        />
      )}
    </div>
  );
}

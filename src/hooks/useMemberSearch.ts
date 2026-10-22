import { useEffect, useState } from "react";
import { memberList, type MemberSummaryDto } from "../api/tauri";

/**
 * Members matching what was typed (name, phone or ID), looked up in the database.
 *
 * Pickers used to load the first few hundred members and filter those, so anyone past
 * that cut-off could not be chosen at all. This asks the database each time instead,
 * so it works however many members the gym has. With nothing typed it returns the
 * most recent members, for browsing.
 */
export function useMemberSearch(term: string, opts: { enabled?: boolean; limit?: number } = {}) {
  const { enabled = true, limit = 20 } = opts;
  const [results, setResults] = useState<MemberSummaryDto[]>([]);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    if (!enabled) return;
    let alive = true;
    setLoading(true);
    // Short pause so typing a name is one lookup, not one per letter.
    const t = window.setTimeout(() => {
      memberList({
        search: term.trim() || undefined,
        limit,
        offset: 0,
        sort_by: "id",
        sort_order: "desc",
      })
        .then((res) => alive && setResults(res.data))
        .catch(() => alive && setResults([]))
        .finally(() => alive && setLoading(false));
    }, 200);
    return () => {
      alive = false;
      window.clearTimeout(t);
    };
  }, [term, enabled, limit]);

  return { results, loading };
}

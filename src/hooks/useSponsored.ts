import { useCallback, useEffect, useState, type CSSProperties } from "react";
import { useAuth } from "../AuthContext";
import { sponsoredList, type CatalogItemType, type SponsoredIds } from "../api/tauri";

const CHANGED = "app:sponsored-changed";

/** Row highlight for a sponsored item in a list. */
export const sponsoredRowStyle: CSSProperties = {
  background: "rgba(251, 191, 36, 0.05)",
  boxShadow: "inset 3px 0 0 var(--c-fbbf24)",
};
const EMPTY: SponsoredIds = { plans: [], addons: [], dropins: [] };

/** Tells every open list and picker to re-read which offerings are sponsored. */
export function announceSponsoredChange() {
  window.dispatchEvent(new Event(CHANGED));
}

/**
 * Which plans, add-ons and drop-in types are sponsored, and whether this account may
 * put someone on one. Pickers use `blocked` to grey out what the account can't assign;
 * the backend refuses it too.
 */
export function useSponsored() {
  const canAssign = useAuth().can("services.sponsored.assign");
  const [ids, setIds] = useState<SponsoredIds>(EMPTY);

  useEffect(() => {
    let alive = true;
    const load = () =>
      sponsoredList()
        .then((d) => alive && setIds(d))
        .catch(() => {});
    load();
    window.addEventListener(CHANGED, load);
    return () => {
      alive = false;
      window.removeEventListener(CHANGED, load);
    };
  }, []);

  const isSponsored = useCallback(
    (type: CatalogItemType, id: number | null | undefined) => {
      if (id == null) return false;
      const list = type === "service" ? ids.plans : type === "additional_service" ? ids.addons : ids.dropins;
      return list.includes(id);
    },
    [ids],
  );

  const blocked = useCallback(
    (type: CatalogItemType, id: number | null | undefined) => !canAssign && isSponsored(type, id),
    [canAssign, isSponsored],
  );

  return { isSponsored, blocked, canAssign };
}

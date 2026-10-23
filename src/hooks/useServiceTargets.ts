import { useEffect, useState } from "react";
import { additionalServiceList, serviceList, usageServiceList, type CommissionTarget } from "../api/tauri";

export type Targets = Record<CommissionTarget, { id: number; name: string }[]>;

/** Plans, add-ons and drop-ins to pick from when a share is for one of them. */
export function useServiceTargets(): Targets {
  const [targets, setTargets] = useState<Targets>({ plan: [], addon: [], drop_in: [] });
  useEffect(() => {
    Promise.all([serviceList({ limit: 500 }), additionalServiceList(), usageServiceList()])
      .then(([plans, addons, dropIns]) =>
        setTargets({
          plan: plans.map((s) => ({ id: s.id, name: s.name })),
          addon: addons.map((s) => ({ id: s.id, name: s.name })),
          drop_in: dropIns.map((s) => ({ id: s.id, name: s.name })),
        })
      )
      .catch(() => undefined);
  }, []);
  return targets;
}


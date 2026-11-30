import { useEffect, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { dsf881SubjectPhoto, type DeviceSubjectType } from "../api/tauri";
import { CREDENTIALS_CHANGED_EVENT, useActiveAccessDevice } from "../utils/accessDevice";

/**
 * Photos already fetched this session, so moving between pages does not ask the
 * terminals again. A face captured for someone clears their entry.
 */
const cache = new Map<string, Promise<string | null>>();

function keyOf(subjectType: DeviceSubjectType, subjectId: number) {
  return `${subjectType}:${subjectId}`;
}

function loadPhoto(subjectType: DeviceSubjectType, subjectId: number): Promise<string | null> {
  const key = keyOf(subjectType, subjectId);
  let p = cache.get(key);
  if (!p) {
    p = dsf881SubjectPhoto(subjectType, subjectId)
      .then((photo) => (photo ? `data:${photo.mime};base64,${photo.data}` : null))
      .catch((e) => {
        console.warn("terminal photo", e);
        // Not cached, so a terminal that was off is tried again next time.
        cache.delete(key);
        return null;
      });
    cache.set(key, p);
  }
  return p;
}

/**
 * The photo a DS-F881 terminal took of a person, shown in place of their monogram.
 * Other device setups, people without a photo, and unreachable terminals keep the
 * monogram. Click the photo to see it larger.
 */
export default function PersonPhoto({
  subjectType,
  subjectId,
  fallback,
  size = 48,
}: {
  subjectType: DeviceSubjectType;
  subjectId: number | null | undefined;
  fallback: ReactNode;
  size?: number;
}) {
  const { isDsf881 } = useActiveAccessDevice();
  const [src, setSrc] = useState<string | null>(null);
  const [enlarged, setEnlarged] = useState(false);
  const [version, setVersion] = useState(0);

  useEffect(() => {
    setSrc(null);
    if (!isDsf881 || !subjectId) return;
    let cancelled = false;
    loadPhoto(subjectType, subjectId).then((s) => {
      if (!cancelled) setSrc(s);
    });
    return () => {
      cancelled = true;
    };
  }, [isDsf881, subjectType, subjectId, version]);

  // A face removed (or any access change made here) can mean there is no photo to
  // show any more: forget what was fetched and ask again.
  useEffect(() => {
    if (!isDsf881 || !subjectId) return;
    const onChanged = () => {
      cache.delete(keyOf(subjectType, subjectId));
      setVersion((v) => v + 1);
    };
    window.addEventListener(CREDENTIALS_CHANGED_EVENT, onChanged);
    return () => window.removeEventListener(CREDENTIALS_CHANGED_EVENT, onChanged);
  }, [isDsf881, subjectType, subjectId]);

  // A new face means the terminal may now hold a new photo.
  useEffect(() => {
    if (!isDsf881 || !subjectId) return;
    let unlisten: (() => void) | undefined;
    listen<{ subject_type: string | null; subject_id: number | null; method: string }>(
      "device:enroll_result",
      (ev) => {
        if (ev.payload.subject_type !== subjectType || ev.payload.subject_id !== subjectId) return;
        if (ev.payload.method !== "face") return;
        cache.delete(keyOf(subjectType, subjectId));
        setVersion((v) => v + 1);
      }
    )
      .then((u) => (unlisten = u))
      .catch((e) => console.error("enroll_result listener", e));
    return () => {
      if (unlisten) unlisten();
    };
  }, [isDsf881, subjectType, subjectId]);

  const box = {
    width: size,
    height: size,
    borderRadius: 8,
    background: "var(--c-18181b)",
    border: "1px solid var(--c-27272e)",
    display: "grid",
    placeItems: "center",
    fontSize: Math.round(size * 0.36),
    fontWeight: 700,
    color: "var(--c-ffffff)",
    overflow: "hidden",
    flexShrink: 0,
  } as const;

  if (!src) return <div style={box}>{fallback}</div>;

  return (
    <>
      <button
        type="button"
        onClick={() => setEnlarged(true)}
        title="Photo from the access terminal. Click to enlarge."
        style={{ ...box, padding: 0, cursor: "zoom-in" }}
      >
        <img src={src} alt="" style={{ width: "100%", height: "100%", objectFit: "cover" }} />
      </button>
      {enlarged && (
        <div
          onClick={() => setEnlarged(false)}
          style={{
            position: "fixed",
            inset: 0,
            zIndex: 2000,
            background: "rgba(0,0,0,0.75)",
            display: "grid",
            placeItems: "center",
            cursor: "zoom-out",
          }}
        >
          <img
            src={src}
            alt=""
            style={{ maxWidth: "80vw", maxHeight: "80vh", borderRadius: 10, border: "1px solid var(--c-27272e)" }}
          />
        </div>
      )}
    </>
  );
}

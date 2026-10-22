/**
 * Face and fingerprint markers for people lists (members, staff).
 *
 * Shown only for what is registered; with neither, nothing renders, so a list of
 * people without biometrics stays quiet instead of full of warnings.
 */
export default function BiometricIcons({ face, fingers }: { face: boolean; fingers: number }) {
  if (!face && fingers <= 0) return null;
  return (
    <>
      {face && (
        <span title="Face registered" style={{ display: "inline-flex", alignItems: "center", color: "var(--c-94a3b8)" }}>
          <FaceIcon />
        </span>
      )}
      {fingers > 0 && (
        <span
          title={fingers === 1 ? "Fingerprint registered" : `${fingers} fingerprints registered`}
          style={{ display: "inline-flex", alignItems: "center", color: "var(--c-94a3b8)" }}
        >
          <FingerprintIcon />
        </span>
      )}
    </>
  );
}

/** Face registered: a scan frame around a face. */
export function FaceIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <path d="M3 7V5a2 2 0 0 1 2-2h2" />
      <path d="M17 3h2a2 2 0 0 1 2 2v2" />
      <path d="M21 17v2a2 2 0 0 1-2 2h-2" />
      <path d="M7 21H5a2 2 0 0 1-2-2v-2" />
      <path d="M8 14s1.5 2 4 2 4-2 4-2" />
      <path d="M9 9h.01" />
      <path d="M15 9h.01" />
    </svg>
  );
}

/** Fingerprint registered. */
export function FingerprintIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <path d="M12 10a2 2 0 0 0-2 2c0 1.02-.1 2.51-.26 4" />
      <path d="M14 13.12c0 2.38 0 6.38-1 8.88" />
      <path d="M17.29 21.02c.12-.6.43-2.3.5-3.02" />
      <path d="M2 12a10 10 0 0 1 18-6" />
      <path d="M2 16h.01" />
      <path d="M21.8 16c.2-2 .131-5.354 0-6" />
      <path d="M5 19.5C5.5 18 6 15 6 12a6 6 0 0 1 .34-2" />
      <path d="M8.65 22c.21-.66.45-1.32.57-2" />
      <path d="M9 6.8a6 6 0 0 1 9 5.2v2" />
    </svg>
  );
}

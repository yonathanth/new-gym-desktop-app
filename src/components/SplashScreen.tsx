export default function SplashScreen() {
  return (
    <div
      style={{
        position: "fixed",
        inset: 0,
        background: "var(--c-09090b)",
        display: "grid",
        placeItems: "center",
        color: "var(--c-ffffff)",
        userSelect: "none",
        zIndex: 9999,
      }}
    >
      <style>{`
        @keyframes smoothArcSpin {
          0% {
            transform: rotate(0deg);
          }
          100% {
            transform: rotate(360deg);
          }
        }
        .loading-arc-spinner {
          animation: smoothArcSpin 0.9s cubic-bezier(0.4, 0.15, 0.2, 0.9) infinite;
          transform-origin: center;
        }
      `}</style>

      {/* Pure centered loading spinner only */}
      <div style={{ width: 72, height: 72, position: "relative", display: "grid", placeItems: "center" }}>
        <svg
          className="loading-arc-spinner"
          width="72"
          height="72"
          viewBox="0 0 72 72"
          fill="none"
          xmlns="http://www.w3.org/2000/svg"
        >
          <defs>
            <linearGradient id="arcTrail" x1="0%" y1="100%" x2="100%" y2="0%">
              <stop offset="0%" stopColor="var(--c-ffffff)" stopOpacity="0" />
              <stop offset="35%" stopColor="var(--c-ffffff)" stopOpacity="0.15" />
              <stop offset="70%" stopColor="var(--c-ffffff)" stopOpacity="0.6" />
              <stop offset="100%" stopColor="var(--c-ffffff)" stopOpacity="1" />
            </linearGradient>
          </defs>
          <path
            d="M 36 6 A 30 30 0 1 1 10 48"
            stroke="url(#arcTrail)"
            strokeWidth="6.5"
            strokeLinecap="round"
          />
        </svg>
      </div>
    </div>
  );
}

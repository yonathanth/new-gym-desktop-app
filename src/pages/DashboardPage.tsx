export default function DashboardPage() {
  return (
    <div className="panel">
      <h3 className="titlebar">Overview</h3>
      <div className="grid">
        <div className="card">
          <h4>Quick Actions</h4>
          <span className="label">This dashboard will be built later.</span>
        </div>
        <div className="card">
          <h4>Status</h4>
          <span className="label">KPIs to come.</span>
        </div>
        <div className="card">
          <h4>Analytics</h4>
          <button
            className="button"
            onClick={() =>
              window.dispatchEvent(
                new CustomEvent("app:navigate", { detail: { route: "analytics" } }) as any
              )
            }
          >
            Open Analytics
          </button>
        </div>
      </div>
    </div>
  );
}

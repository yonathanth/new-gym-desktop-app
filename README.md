# Shalops Gym Management (desktop)

Offline-first desktop app for running a gym front desk: members, plans, attendance,
payments, staff, inventory, SMS and access-control terminals. Data lives in a local
SQLite database and is synced one way to the gym's website.

Read [CLAUDE.md](CLAUDE.md) before changing anything: installed copies hold real
member and payment data, and schema changes run on every gym machine.

## Stack

- **Shell:** Tauri 2 (`src-tauri/`, Rust)
- **UI:** React 19 + TypeScript + Vite (`src/`)
- **Storage:** SQLite via sqlx. The database lives in the per-user local app-data
  folder (`database.sqlite3`). Migrations are in `src-tauri/migrations/` and run at startup.
- **Devices:** ZKTeco terminals over the PUSH/ADMS protocol (the app runs a small
  HTTP server the terminal dials into), DS-F881 terminals over their HTTP API, and a
  ZK9500 USB fingerprint reader through the `fingerprint_sidecar` binary.

## Layout

```
src/                  React app
  api/tauri.ts        typed wrappers for every Tauri command the UI calls
  pages/, components/ screens and shared UI
src-tauri/src/
  api/                #[tauri::command] handlers; auth/permission guards live here
                      (api/error.rs: require_session / require_perm / require_admin)
  service/            business logic, sync, device protocols, permissions
  repository/         SQL
  db/                 pool setup, migrations, sync triggers
src-tauri/migrations/ SQLite migrations (checksummed; never edit a shipped one)
```

## Development

```sh
npm install
npm run tauri dev       # app with hot reload (Vite on :3000)
npm run lint            # ESLint
npx tsc -p tsconfig.app.json --noEmit
cd src-tauri && cargo test
```

Use a throwaway local database for development. Never point a dev build at the
production website or sync real data from it.

## Sync

Sync is one way: desktop to website. The only data pulled back is website
prospects, online-payment decisions and paid payroll. The website URL and API key
are set in Settings → Cloud Sync, and the key is never shown again after it is saved.

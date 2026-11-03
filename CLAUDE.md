# CLAUDE.md — Thrive Gym Desktop App

## Project Overview
This is the offline desktop application for Thrive Gym, built with Tauri (Rust backend in `src-tauri`) and React + TypeScript + Vite (`src`). It stores data in a local SQLite database and synchronizes with the web backend. Verify the actual implementation before assuming specific configurations.

## ⚠️ LIVE PRODUCTION SYSTEM — READ FIRST
This is maintenance and feature work on a **deployed system**. Installed copies of this app hold **real member, staff, and payment data** and sync to a **live production database**. Treat every action accordingly.
- **Do not touch the deployed database or production API.** Never point a dev build at production, and never sync, push, or pull test data against it.
- **All schema changes and migrations go through the user.** This includes local SQLite schema changes that run on app startup, because they run on every installed gym machine. Write them for review only. The user approves and ships every one.
- **Migrations must be additive and non-destructive.** Do not drop, rename, or retype tables or columns, or rewrite existing rows, unless the user explicitly approves that specific change. New columns must be nullable or have safe defaults so existing local data and older app versions stay valid.
- **Never affect existing data.** No backfills, bulk updates, deletes, resets (including finance resets), or seeds without explicit approval of the exact operation. Do not change sync contracts in a way that could overwrite or duplicate server data.
- **No testing with real data, real payments, or real messaging.** Do not use real member records, accounts, credentials, or payment flows. Never trigger real charges or refunds. Never run SMS scripts (e.g. `npm run sms:oneoff-blast`) or send messages to real phone numbers. Use local test databases and sandbox/mock setups only.
- **Do not read, print, or copy production secrets** (e.g. `.env` files with live credentials) unless the user asks.
- When in doubt, stop and ask before proceeding.

## Rules
- Inspect the existing Tauri commands, Rust API modules, local schema, React components, and sync logic before making changes.
- Preserve offline operation. **Sync is intentionally one-way: desktop → website.** Do not add or extend any website-to-desktop syncing. Leave the few existing pulls (website prospects, online-payment decisions, paid payroll) exactly as they are, and keep the existing sync contracts.
- Keep stable identifiers and relationships so synced records are not duplicated or orphaned. Handle retries safely.
- Preserve compatibility with already-installed app versions and their existing local databases.
- Keep RBAC and the existing default-account behavior intact.
- Never hardcode credentials, tokens, or production API URLs.
- Avoid unnecessary dependencies, broad refactoring, and unrelated changes.

## Working Process
1. Trace the existing implementation before changing it.
2. Explain significant schema, sync, or data-integrity risks before proceeding.
3. Make focused, backward-compatible changes.
4. Run relevant type checks, lints, or builds when available. Do not run them against real data.
5. Report changed files, schema/migration impact, test results, and unresolved issues honestly.

**Priority:** Protect real gym data, offline reliability, and the one-way desktop → website sync while adding features.

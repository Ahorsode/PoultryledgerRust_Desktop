# RUST DESKTOP APP PROMPT — Poultry Ledger Desktop (offline-first, cloud sync)

> **Who this is for:** an autonomous coding agent working in the `poultry-pms` repository.
> **Mission:** build a desktop replica of the Poultry Ledger web app in Rust. It must work fully offline,
> and it must push local changes to the cloud and pull cloud changes down whenever a connection is available.
> The web app and the desktop app live in the **same repository folder**. You keep both of them
> compiling, tested and green the whole time — check and build after every change, not just at the end.

Read this whole prompt before writing any code. Then read the files it points to. Where this prompt and
the code disagree about a business rule, **the web app's code wins** — it is the source of truth.

---

## 1. What you are replicating

The web app is a Next.js 16 / React 19 app (App Router, server actions) with NextAuth v5, Prisma 6 and a
Supabase Postgres database. Product name: **Poultry Ledger** (`src/lib/brand.ts`).

Where to look:

| Concern | Location |
|---|---|
| Data model (≈60 models, Decimal money, TEXT ids) | `prisma/schema.prisma`, `prisma/migrations/` |
| Business logic (the rules you must reproduce) | `src/lib/actions/*.ts` (batch, feed, egg, health, house, inventory, sale, order, customer, supplier, expense, financial-transaction, statement, trash, staff, team-message…) |
| Pure calculation helpers | `src/lib/analytics/`, `src/lib/finance/`, `src/lib/inventory/`, `src/lib/sales/`, `src/lib/suppliers/`, `src/lib/invoices/`, `src/lib/reports/`, `src/lib/farm/` |
| Screens to replicate | `src/app/dashboard/**/page.tsx` and their client components |
| Auth & login rules | `src/auth.ts`, `src/lib/auth/login-credentials.ts`, `src/lib/auth/password-policy.ts` |
| Roles & permissions | `enum Role` in the schema (OWNER, MANAGER, WORKER, ACCOUNTANT, FINANCE_OFFICER, CASHIER), `src/lib/auth/staff-permission-defaults.ts`, `UserPermission` model |
| Soft delete / trash | `docs/plans/2026-05-18-soft-delete-architecture.md`, `src/lib/actions/trash-actions.ts` |
| Desktop licensing (already partly built) | `DeviceRegistration`, `IssuedLicense`, `ManualLicensePayment` models; `src/lib/billing/license-token.ts`; `src/lib/actions/licenses.ts`; `src/app/dashboard/settings/desktop-licenses/`; `docs/flutter/manual_activation_integration.md` |
| Existing mobile sync RPCs (do **not** build on these) | `supabase/migrations/*mobile*`, `*scope_mobile_upserts*` |
| Existing tests and style | `src/lib/__tests__/`, `*.test.ts`, `vitest.config.ts` |

Facts you must respect:

- **IDs are TEXT** (mostly `cuid()`; `DeviceRegistration.id` is a UUID). The desktop app generates
  **UUIDv7 strings** for new rows. They fit TEXT columns and sort by creation time.
- **Money is `Decimal`** (41 fields). Use `rust_decimal::Decimal` in Rust and store it as TEXT in SQLite.
  Never use `f32`/`f64` for money.
- **Timestamps are `timestamptz`.** Store UTC in SQLite (RFC 3339 text or integer milliseconds — pick one
  and use it everywhere). Business dates (e.g. the date a feed log is for) follow `src/lib/finance/financial-dates.ts`.
- **Table and column names** come from `@@map` / `@map` in the schema (e.g. `users`, `farms`,
  `farm_id`). Read the mapping; don't guess.
- **Soft-deleted tables** (`deletedAt`): Livestock, Inventory, FeedingLog, EggProduction, HealthMortality,
  Sale, Order, Expense, FinancialTransaction, DeleteLog. All reads exclude `deletedAt IS NOT NULL` except the trash screen.
- Many tables have **no `updatedAt`** (FeedingLog, EggProduction, HealthMortality, Sale, SaleItem,
  HealthRecord, WeightRecord, VaccinationSchedule, MedicationSchedule, ExpenseAllocation, OrderItem…), and
  some child tables have **no `farmId`** (OrderItem, FeedFormulationIngredient). The sync design in §5 handles both.
- The web app uses Prisma with a privileged connection (RLS is effectively bypassed). **The desktop app must
  never hold database credentials, a Supabase service-role key, or any server secret.** It only talks to
  HTTPS endpoints of the web app.

---

## 2. Repository layout — two projects, one folder

Put the desktop app in a new top-level `desktop/` folder inside this repository. The web app stays where it is.

```
poultry-pms/
├─ src/, prisma/, supabase/ ...        ← web app (unchanged layout)
├─ src/app/api/desktop/...             ← NEW: sync + device-auth endpoints (part of the web app)
├─ src/lib/services/...                ← NEW: business logic extracted from server actions (shared by actions and sync)
└─ desktop/
   ├─ Cargo.toml                       ← Cargo workspace
   ├─ rust-toolchain.toml              ← pin stable toolchain
   ├─ crates/
   │  ├─ pl-domain/   types, enums, validation, business rules, calculations (no I/O)
   │  ├─ pl-store/    SQLite schema + migrations, repositories, outbox, sync cursors
   │  ├─ pl-sync/     HTTP client, push/pull engine, scheduler, connectivity, backoff
   │  ├─ pl-auth/     online login, offline login, token storage, license check
   │  └─ pl-reports/  PDF/CSV generation
   ├─ app/            Tauri 2 shell (src-tauri) — thin: exposes commands, owns the runtime
   ├─ ui/             front end (see §3) — renders only, calls Tauri commands
   ├─ tests/          end-to-end sync tests against a local web server
   ├─ scripts/check.ps1   the one command that checks and builds everything (§8)
   ├─ PARITY.md       web feature → desktop status table (§9)
   └─ PROGRESS.md     what is done, what is next, known issues
```

Keep the two projects from tripping over each other:

- Add `desktop/target/`, `desktop/ui/node_modules/`, `desktop/ui/dist/` and Tauri bundle output to `.gitignore`.
- Exclude `desktop/` from the web app's `tsconfig.json`, ESLint config, Vitest config and from Vercel
  deploys (`.vercelignore`), so `npm run build` / `npm run lint` at the root never look inside it.
- The desktop UI has its **own** `package.json` and lockfile in `desktop/ui/`. Never add desktop
  dependencies to the root `package.json`, and never import from the root `src/` into `desktop/ui`.
- In a git worktree, `node_modules` may be shared with the main checkout and contain packages that are not
  declared. Before committing, check every import against the relevant `package.json`.

---

## 3. Technology choices

These are decided — don't substitute other frameworks:

| Area | Choice |
|---|---|
| Language | Rust stable (pinned), edition 2021 or newer |
| Desktop shell | **Tauri 2** (Windows first — MSI/NSIS installer; keep macOS/Linux building where cheap) |
| UI | `desktop/ui`: React + TypeScript + Tailwind 4, styled to match the web app (copy the design tokens from `src/app/globals.css`). **The UI holds no business logic and makes no network calls** — every read and write is a Tauri command into Rust. |
| Local DB | SQLite via `rusqlite` (`bundled` feature), WAL mode, foreign keys on, migrations with `rusqlite_migration` (or `refinery`) |
| Async / HTTP | `tokio`, `reqwest` with `rustls` |
| Serialization | `serde`, `serde_json` |
| Money / time / ids | `rust_decimal`, `time` or `chrono` (UTC), `uuid` (v7) |
| Secrets | `keyring` crate (Windows Credential Manager) for refresh tokens |
| Offline password | `argon2` (argon2id) |
| License signature | `ed25519-dalek` (verify only; public key embedded) |
| Errors / logs | `thiserror` in libraries, `anyhow` at the edges, `tracing` + rolling file logs in the app data dir |
| PDF | `printpdf` or `genpdf` (replicate `src/app/api/reports/pdf` output) |
| Tests | `cargo test`, `insta` for snapshot tests of calculations, `wiremock` for HTTP, Vitest for the web side |

The owner chose **Tauri 2 + React** for the UI. Keep the crates below the UI free of any Tauri or React
knowledge anyway: `app/` (src-tauri) is the only place that knows about Tauri, and it only translates
commands into calls on `pl-domain` / `pl-store` / `pl-sync` / `pl-auth`. Give every Tauri command typed
request/response structs, and generate the TypeScript types for `desktop/ui` from them (e.g. `ts-rs` or
`specta`) so the UI and Rust can't drift apart.

---

## 4. Offline-first architecture (non-negotiable rules)

1. **SQLite is the app's only database at runtime.** Every screen reads from SQLite. Nothing waits on the network.
2. **Every write is a named mutation.** A Tauri command like `feeding_create(args)` runs, in **one SQLite transaction**:
   validate → apply the business rule to local tables (including side effects such as inventory depletion)
   → append a row to the `outbox` table: `{ mutation_id (uuidv7), name: "feeding.create", args_json, farm_id, created_at, status: "pending", attempts, last_error }`.
3. Local mutation handlers live in `pl-domain` and are **deterministic**: given the same args and the same
   starting rows they produce the same result, and they use the ids carried in the args (generated once,
   when the user acts). This is what lets the sync engine replay them (§5.4).
4. The app is fully usable offline: create, edit, delete, restore from trash, view analytics, generate reports.
5. Features that genuinely need the server are clearly marked in the UI when offline and queued where
   possible: inviting team members, team messaging (queue outgoing messages), license purchase/renewal,
   creating a brand-new farm, Google sign-in.
6. The app must survive being killed at any moment (power cut mid-sync) without losing or duplicating data.

---

## 5. Sync protocol

### 5.1 Server changes (in the web app, same repo) — do these first

Add, as normal Prisma migrations that follow the conventions already in `prisma/migrations/` (additive only, nothing destructive):

- A global sequence `sync_version_seq` and a `syncVersion BIGINT` column on **every table the desktop syncs**,
  set by a `BEFORE INSERT OR UPDATE` trigger to `nextval('sync_version_seq')`, with an index on
  `(farmId, syncVersion)` (or on the parent key for tables without `farmId`). This gives a reliable change
  cursor even for tables with no `updatedAt`, and doesn't depend on any client clock.
- A `sync_tombstones` table `(id, table_name, row_id, farm_id, sync_version, deleted_at)` filled by an
  `AFTER DELETE` trigger on synced tables, so hard deletes reach the desktop too. Soft deletes are ordinary
  updates and sync like any other change.
- A `sync_mutations` table `(mutation_id PK, device_id, user_id, farm_id, name, status, result_json, received_at, applied_at)` for idempotency.
- A `device_refresh_tokens` table (hashed token, device registration id, user id, expires_at, revoked_at, rotated_from).

### 5.2 Share the business logic — don't fork it

Server actions in `src/lib/actions/*.ts` currently mix auth (`auth()` session), validation, Prisma writes and
`revalidatePath`. Extract the core of each write into `src/lib/services/<domain>.ts` functions that take an
explicit context `{ userId, farmId, role, permissions, tx }` and plain args. The existing server action
becomes a thin wrapper (session → ctx → service → revalidate). The sync push endpoint calls the **same**
service functions. Add Vitest tests proving each refactored action behaves exactly as before. Do this
module by module, in the same order as the desktop phases (§7) — not all at once.

### 5.3 Endpoints (Next.js route handlers under `src/app/api/desktop/`)

All JSON, all over HTTPS, all rate-limited with the existing Upstash limiter, all validated with Zod.

| Endpoint | Purpose |
|---|---|
| `GET  /api/desktop/health` | Cheap reachability check; returns server time and API version |
| `POST /api/desktop/auth/login` | Email/phone + password using `checkLoginSecret` and the same rules as `src/auth.ts` (invite-code first login, `mustChangePassword`, lockouts). Binds to a `DeviceRegistration` by hardware id. Returns a short-lived access token (JWT, ~15 min, signed with a **new** `DESKTOP_JWT_SECRET`), a rotating refresh token (~30 days), the user, their farms, roles, permissions and a signed license blob |
| `POST /api/desktop/auth/refresh` | Rotate refresh token; reject if revoked, device deactivated (`adminSetDeviceActive`), or password changed since issue |
| `POST /api/desktop/auth/logout` | Revoke the refresh token |
| `POST /api/licenses/device/activate` | Described in `docs/flutter/manual_activation_integration.md` but **not present** in `src/app/api` — check, and build it if still missing |
| `POST /api/desktop/sync/push` | Body: `{ deviceId, farmId, mutations: [{ mutationId, name, args, clientCreatedAt }] }` (max ~200, in outbox order). For each: if `mutationId` already in `sync_mutations` return the stored result; else check permission, run the service function in a transaction, record the result. Response per mutation: `applied` \| `rejected { code, message }`. One failing mutation does not abort the others — but stop processing a farm's batch at the first **retryable** server error and return what was done |
| `GET  /api/desktop/sync/pull?farmId&cursor&limit` | Rows with `syncVersion > cursor` from every table the user's role may read, scoped to that farm (child tables via their parent), ordered by `syncVersion`, plus tombstones. Returns `{ changes: [{ table, op: "upsert"\|"delete", row }], nextCursor, hasMore }` |
| `GET  /api/desktop/sync/bootstrap?farmId` | Same as pull from cursor 0, paged — used on first login on a device |

Never send password hashes, other users' private fields, billing secrets or admin-only tables to the desktop.
Write an explicit **allow-list of tables and columns** per role; anything not on it is never synced.

### 5.4 Client sync engine (`pl-sync`)

- One background tokio task owns syncing; a mutex guarantees only one sync runs at a time.
- **Triggers:** app start; after login; ~2 s after any local write (debounced); every 60 s while online;
  when connectivity comes back (poll `/health` with backoff while offline); the user's "Sync now" button.
- **Cycle:** refresh token if needed → **push** pending outbox rows in order (batches) → mark each
  `applied` or `rejected` → **pull** until `hasMore` is false → commit.
- **Applying a pull (rebase):** in one SQLite transaction, write the server rows over the local mirror
  rows (upsert/delete), advance the stored cursor, then **re-run every still-pending outbox mutation**
  on top, in order. Result: local state = server state + my unsent changes. Applied mutations leave the
  outbox; their effects now arrive as server rows.
- **Rejected mutations** move to a "Sync issues" list in the UI with the server's reason (e.g. "record was
  deleted on another device", "you no longer have permission"); their local effects disappear on the
  next rebase. Offer "discard" and, where it makes sense, "edit and retry".
- **Retry:** network/5xx errors → exponential backoff with jitter (1 s → 5 min cap); 401 → refresh then
  retry once, then require login; 4xx validation → reject that mutation, don't retry forever.
- **Conflicts:** the server is authoritative and mutations are intent-based (e.g. "record 10 kg of feed"),
  so concurrent additions from two devices both apply. Edits to the same record are last-write-wins in
  server apply order. Editing or deleting a record that was deleted elsewhere is rejected with a clear message.
- **Never** order anything by the client clock. `clientCreatedAt` is for display and audit only.
- Store per-farm cursors, last successful sync time and last error in a `sync_state` table.
- Expose to the UI: online/offline, syncing, pending count, failed count, last synced time.

---

## 6. Auth, offline login and licensing

- **First sign-in on a device must be online.** On success, store: the refresh token in the OS keyring;
  an **argon2id hash** of the password (never the password); the user, farm memberships, role and
  permissions; and the signed license blob.
- **Offline sign-in** checks the local argon2id hash. Show "offline — last synced <time>".
- When back online, refresh the token. If the server says the password changed, the device was
  deactivated or the membership was removed, sign the user out and wipe that account's cached tokens
  (keep unsynced outbox rows and tell the user they could not be sent).
- Lock the app after inactivity (configurable). Support multiple local accounts on one PC, one SQLite file per account.
- **Licensing:** reuse the existing device model (`DeviceRegistration`, `hardwareId`, `normalizeHardwareFingerprint`,
  `license_status`, `license_expires_at`). The current license token is an HMAC with a server secret,
  which the desktop cannot verify offline — so add an **Ed25519-signed license blob**
  `{ farmId, hardwareId, status, expiresAt, issuedAt }` signed by the server (private key in env), verified
  by the desktop with an embedded public key. Offline: full use until `expiresAt` plus a grace period
  (match whatever grace rules exist in `licenses.ts` / `graceRescueUsedAt`), then **read-only** with a
  clear renew message — never lock users out of reading their own data.
- Payments (Paystack) open in the system browser; the desktop never handles card data.
- Google sign-in comes later: system browser + loopback redirect (OAuth for installed apps, PKCE).

---

## 7. Scope and phases

Replicate everything under `src/app/dashboard/` for the farm side. **Out of scope:** the `/admin` console,
the marketing/landing/legal pages, and onboarding beyond "sign in and pick a farm" (new farms are created on the web).

Work in phases. **Each phase ends with: everything green (§8), an installer that builds, PARITY.md and
PROGRESS.md updated, and a commit.** Don't start a phase while the previous one is red.

| Phase | Deliverable |
|---|---|
| **P0 – Scaffold & loop** | `desktop/` workspace, Tauri app that opens a window, `check.ps1`, root config exclusions, CI job in `.github/workflows` that runs the desktop checks on Windows |
| **P1 – Server sync foundation** | Migrations of §5.1, `/api/desktop/*` auth + health + push + pull + bootstrap, Ed25519 license blob, table/column allow-list, Vitest tests for all of it (idempotent push, farm scoping, role scoping, tombstones, cursor paging) |
| **P2 – Desktop core** | SQLite schema mirroring the synced tables + outbox + sync_state; online + offline login; farm picker; sync engine; status indicator. **Prove it end-to-end on Houses and Flocks (Livestock)**: create offline → restart → sync → visible on web; edit on web → appears on desktop |
| **P3 – Daily operations** | Feed logs (+ feed formulations, feed source rules), egg production (+ egg categories), mortality (active flock vs quarantine — see the latest commit), quarantine/isolation rooms, health records, vaccination & medication schedules (ONE_TIME item depletion), weight records, climate, flock detail page |
| **P4 – Commerce & money** | Inventory (+ active/used-up, usage history), sales (+ sale items, sales settings), orders (+ batch allocation), customers & statements, suppliers & statements, expenses + allocation rules, financial transactions, finance page |
| **P5 – Insight** | Dashboard (executive metrics), flocks/feed/eggs/sales analytics, analytics compare, reports + PDF export. Port the calculations from `src/lib/analytics/` with **snapshot tests that use the same fixtures and expect the same numbers as the TS tests** |
| **P6 – Team & admin bits** | Team/members/permissions (read offline, edit online), inbox/team messages (queued sends), notifications & local reminders (mirror `src/lib/reminders/` + `api/cron/daily-reminders` locally), settings, trash & restore, audit log view, profile, desktop licenses page |
| **P7 – Ship quality** | Signed Windows installer, auto-update (Tauri updater, optional), crash/error logging, local DB backup & restore, performance pass (bootstrap of 50k rows < 60 s, every screen < 200 ms from SQLite), accessibility, final parity sweep |

For every screen, open the web page and its components side by side and match: fields, defaults,
validation messages, calculations, filters, sort order, empty states, permission gating, and the look.

---

## 8. Keep checking and building — the loop

Create `desktop/scripts/check.ps1` (PowerShell, since the owner is on Windows) that runs, in order, stopping at the first failure:

```powershell
# desktop
cargo fmt --all --check                                   # in desktop/
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm --prefix ui run typecheck
npm --prefix ui run build
# web app (repo root) — because you are changing it too
npm run type-check
npm run lint
npm run test:ci
```

and `desktop/scripts/build.ps1` that produces the Tauri installer (`cargo tauri build`).

Rules:

1. **After every meaningful change, run `check.ps1`.** Fix what breaks before writing anything new.
   A red build is the top priority, always.
2. While developing, keep a watcher running in the background (`bacon clippy` or `cargo watch -x check -x test`)
   and look at it after each edit.
3. **Run `build.ps1` at the end of every phase** and after any change to Tauri config, dependencies or bundling.
4. **Run the end-to-end sync suite** (`desktop/tests/`) at the end of every phase from P2 on, against a
   local web server and a **local throwaway Postgres** — never the production database. Build the local
   DB with `prisma db push` and then apply the new migration SQL, because the repo's migrations don't
   replay cleanly on an empty database.
5. Never commit with a failing check. Never skip or delete a failing test to get green — fix the cause.
6. Commit in small steps on a feature branch with clear messages. Don't push, open PRs, deploy, or run
   migrations against any hosted database without the owner's go-ahead.

The end-to-end suite must cover at least:

- Create offline → close app → reopen → data still there → go online → it reaches the server exactly once.
- Two desktop devices edit the same farm offline, both sync → both converge to the same state as the web app.
- Push the same batch twice (simulated timeout after server commit) → no duplicates.
- Kill the app mid-push and mid-pull → no loss, no duplicates, cursor consistent.
- Record deleted on the web while edited offline on desktop → mutation rejected, shown in Sync issues, local state corrected.
- Access token expires while offline for days → silent refresh on reconnect; revoked device → signed out.
- Role without finance permission never receives finance tables in a pull and can't push finance mutations.
- Inventory depletion from feed/health logs entered on two devices offline → server totals correct.
- First-time bootstrap of a large farm (e.g. 50k rows) completes and is resumable if interrupted.
- License expired offline → app goes read-only, data still viewable.

---

## 9. Keep the replica in step with the web app

The web app keeps changing. At the start of every work session and at the end of every phase:

1. `git log --oneline <last-parity-commit>..HEAD -- src prisma` to see what changed in the web app.
2. For each change, update `desktop/PARITY.md` (columns: web feature / route, web commit, desktop status
   `todo | in progress | done | n/a`, notes) and port it.
3. If a schema change touches a synced table, update the allow-list, the SQLite migration and the sync tests in the same commit.
4. Record the last ported web commit hash at the top of `PARITY.md`.

---

## 10. Guardrails

- Web-app changes are **additive**: new routes, new tables/columns, and refactors into `src/lib/services`
  that are proven behaviour-identical by tests. Don't change existing web behaviour or UI.
- Leave the existing mobile Supabase RPCs working; don't extend them for desktop sync.
- No secrets in the repo or in the desktop binary. New env vars (`DESKTOP_JWT_SECRET`,
  `DESKTOP_LICENSE_SIGNING_KEY`) go in `.env.example` with placeholder values and in `src/lib/env-check.ts`.
- The desktop app's data dir (SQLite, logs, backups) lives in the OS app-data folder, never next to the exe.
- Windows tooling: PowerShell, MSVC build tools, WebView2. Note any prerequisites in `desktop/README.md`.
- Don't use bare `git stash`; don't force-delete folders that have run `next dev`.
- If a rule in the web code is unclear or looks like a bug, don't silently "fix" it in the desktop copy —
  match it and write it down in `PROGRESS.md` under "Questions for the owner".

---

## 11. Definition of done

- `desktop/scripts/check.ps1` and `build.ps1` pass on a clean Windows machine; the web app's type-check, lint and tests still pass.
- A signed Windows installer installs and runs; first login online, then the app works with the network unplugged for days.
- Every farm-side feature in `PARITY.md` is `done` or explicitly `n/a` with a reason.
- Changes made on desktop (offline or online) appear on the web after sync; changes on the web appear on desktop; all §8 sync tests pass.
- `desktop/README.md` explains how to build, run, test, and point the app at a local or production server.

Start with P0. After P0, report back briefly: the workspace layout, what `check.ps1` runs, and anything in
this prompt that conflicts with what you found in the code.

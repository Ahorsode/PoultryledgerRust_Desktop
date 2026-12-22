# Poultry Ledger Desktop

Offline-first desktop replica of the Poultry Ledger web app (`../poultry-pms`), in Rust with a
Tauri 2 shell and a React UI. SQLite is the only runtime database; changes sync with the web app
through `/api/desktop/*` when a connection is available. The full brief is
[RUST_DESKTOP_OFFLINE_SYNC_PROMPT.md](RUST_DESKTOP_OFFLINE_SYNC_PROMPT.md).

## Layout

```
desktop/
├─ Cargo.toml            Cargo workspace (crates/* + app/src-tauri)
├─ rust-toolchain.toml   pinned stable toolchain
├─ crates/
│  ├─ pl-domain/   types, enums, business rules, calculations (no I/O)
│  ├─ pl-store/    SQLite schema + migrations, repositories, outbox, sync cursors
│  ├─ pl-sync/     HTTP client, push/pull engine, scheduler, backoff
│  ├─ pl-auth/     online/offline login, keyring tokens, license check
│  └─ pl-reports/  PDF/CSV generation
├─ app/src-tauri/  Tauri shell: commands only, no business logic
├─ ui/             React + TypeScript + Tailwind 4; renders only, calls Tauri commands
│  └─ src/bindings/  TypeScript types generated from Rust (ts-rs) — do not edit
├─ tests/          end-to-end sync tests (from P2)
├─ scripts/        check.ps1, build.ps1, make-icon.mjs
├─ PARITY.md       web feature → desktop status
└─ PROGRESS.md     done / next / known issues / questions for the owner
```

The web app is a separate repository next to this one (`../poultry-pms`). Desktop code never
imports from it and this project does not modify it: the web app is the blueprint.

## Prerequisites (Windows)

- Rust via [rustup](https://rustup.rs) — the version in `rust-toolchain.toml` installs itself
- Visual Studio 2022 Build Tools with the **Desktop development with C++** workload (MSVC + Windows SDK)
- WebView2 runtime (preinstalled on Windows 11)
- Node.js 22+ and npm (Vite 8)

```powershell
winget install Rustlang.Rustup
winget install Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
npm --prefix ui ci
```

## Everyday commands (from `desktop/`)

| What | Command |
|---|---|
| Run the app with hot reload | `npm --prefix ui run tauri dev` from `app/` (or `cd app; ..\ui\node_modules\.bin\tauri dev`) |
| Check everything (desktop + web) | `.\scripts\check.ps1` |
| Desktop checks only | `.\scripts\check.ps1 -SkipWeb` |
| Build the installers | `.\scripts\build.ps1` → `target\release\bundle\{nsis,msi}\` |
| Rust tests only | `cargo test --workspace` (also regenerates `ui/src/bindings`) |
| Watch while editing | `cargo install cargo-watch` then `cargo watch -x check -x test` |

`check.ps1` runs, stopping at the first failure: `cargo fmt --check`, `cargo clippy -D warnings`,
`cargo test`, a check that the generated TypeScript bindings are committed or staged, `ui typecheck`,
`ui test`, `ui build`, then in the web app `npm run type-check`, `npm run lint`, `npm run test:ci`.

## Where data lives

Everything goes in the OS app-data folder, never next to the exe:
`%APPDATA%\com.poultryledger.desktop\` — `poultry-ledger.sqlite` (WAL mode), `backups\` (daily copies)
and `logs\` (daily rolling, and one file per crash). Debug builds use the folder in `POULTRY_LEDGER_DATA_DIR` when it is set.

## Accounts

Each account that signs in has its own database in `accounts\<user id>\`; working without an account uses the one in
the app data folder itself. `accounts.json` lists who has signed in here (with an argon2id hash of the password for
offline sign-in, never the password). Refresh tokens are in the Windows Credential Manager.

## Pointing at a server

Set when the app is built (`cargo`/`tauri build` reads them):

| Variable | What |
|---|---|
| `PL_API_BASE_URL` | The website; `https://www.poultryledger.com` when not set |
| `PL_LICENSE_PUBLIC_KEY` | Checks the licences the server signs (`docs/desktop-sync.md` in the web app says how to get it). Without it an ended plan does not make the app read-only |

Debug builds also read both while running, and `POULTRY_LEDGER_DATA_DIR` (another data folder), `PL_HARDWARE_ID` (pretend
to be another computer) and `PL_BROWSER_FILE` (write the browser sign-in's address to a file).

## End to end

`crates/pl-sync/tests/e2e.rs` syncs two computers through the real web app. It is skipped unless a local copy of the web
app runs on a **throwaway** database with a sample farm; the variables it needs are at the top of the file.


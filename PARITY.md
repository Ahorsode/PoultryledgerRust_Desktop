# Web → desktop parity

**Last ported web commit:** `cb8bc4b` (poultry-pms `main`, 2026-12-22). From `4ef981a` to `cb8bc4b` nearly everything is a new phone layout; rows marked `4ef981a` or `f120852` were checked against `cb8bc4b` and still hold

Status values: `todo` · `in progress` · `done` · `n/a` (with a reason).
To refresh: `git -C ../poultry-pms log --oneline cb8bc4b..HEAD -- src prisma`, then update the rows and the hash above.

## Screens (`src/app/dashboard/**`)

| Web route | Phase | Web commit | Desktop | Notes |
|---|---|---|---|---|
| `/dashboard` (executive dashboard) | P5 | cb8bc4b | done | overview (figures, egg week, alerts, money, egg stock, growth, active units), farm summary (owner; a switch stands in for the PREMIUM check), finance roles, workers with shortcuts that open the form; no pull to refresh |
| `/dashboard/houses` | P2 | 4ef981a | in progress | offline add/edit/delete done (owner/manager rule, FK refusal, copy); sync waits on the server decision |
| `/dashboard/flocks` | P2 | 4ef981a | done | register, lifecycle + species filters, head-count bar, add (incl. first-house step), edit (count sync, status, growth target), delete with reason + delete log, log mortality (died / sick), Manage button and double-click to manage; quick sell opens Sales on the flock; "What did this flock cost?" after adding, Batch reports |
| `/dashboard/flocks/[id]` | P3, P4 | cb8bc4b | done | header (breadcrumbs, head count), quick log (weight, feed, eggs, deaths / sick, sale, expense), age / FCR / mortality / stock cards, revenue / expenses / profit strip, finance, egg, mortality and sales charts, revenue and expense breakdowns, initial investment, health schedule panel, batch details, recent activity, logs history with every filter, report maker; no plan gate `BATCH_DETAILS` offline |
| `/dashboard/flocks/analytics` | P5 | 4ef981a | done | flock picker, FCR / mortality / profit / birds, weekly FCR trend, mortality gauge, revenue and expenses of 10 flocks; no plan gate `BATCH_DETAILS` offline |
| `/dashboard/feed` | P3 | f120852 | done | log / edit / delete feedings from stock or a mix, feed mixes, FCR, active mixes, inventory check, ingredient usage, history; "Add feed stock" goes to the stock screen |
| `/dashboard/feed/analytics` | P5 | 4ef981a | done | stock against reorder level, latest feedings with the feed name (blank on the web); opened from the Feeding page |
| `/dashboard/eggs` | P3 | f120852 | done | log / edit / delete collections, "Unsorted" category and egg stock item, layer flocks, today tray, stock filter, Sales tab, double-click opens the batch, CSV / PDF downloads, Egg analytics |
| `/dashboard/eggs/analytics` | P5 | 4ef981a | done | totals and the 15 latest collections (the web shows 0, see PROGRESS.md) |
| `/dashboard/mortality` | P3 | cb8bc4b | done | totals, quick logger ("Where did they die?" before saving), history (50 newest, like the web), "Explore" opens the unit's page |
| `/dashboard/quarantine` | P3 | f120852 | done | rooms, isolate (with new-room path), recover / died; no plan-feature lock in local mode |
| `/dashboard/health` | P3 | f120852 | done | vaccination & medication schedules: several at once, new items to stock, status (with ONE_TIME / measured stock use and restore), delete, overdue; no plan gate offline |
| `/dashboard/climate` | P3 | f120852 | n/a | the web route only redirects to `/dashboard/houses` and is not in the navigation; the houses page shows no climate readings, so there is nothing more to port |
| `/dashboard/inventory` | P4 | 4ef981a | done | in stock / used up, egg stock by active layer flock, counts, tables by type; add (supplier, paid in full / part / not, purchase expense, supplier balance), edit, delete with reason, add a supplier from the form; no narrow-screen card list |
| `/dashboard/inventory/[id]` | P4 | 4ef981a | done | stock left, recorded usage, each feeding or scheduled dose with its flock |
| `/dashboard/sales` | P4 | 4ef981a | done | figures, 50 newest orders, top customers; two-step sale form (eggs oldest first or from one flock, birds, other items; line and sale discounts, free crates; cash / MoMo / bank / credit; hand over now or later; add a customer from the form), record payment, complete, cancel, invoice PDF (saved to Downloads) and WhatsApp Web; reads sales settings (the screen to change them is P6); no narrow-screen card list |
| `/dashboard/sales/[id]` | P5 | 4ef981a | done | an order from sales analytics; the web reads its unused `sales` table |
| `/dashboard/sales/analytics` | P5 | 4ef981a | done | totals and every live order; the web reads its unused `sales` table; opened from the Sales page |
| `/dashboard/sales/customers` | P4 | 4ef981a | done | totals, cards (call / profile dialogs), add with the folded address and old balance; no "Call now" link and no CRM plan gate offline |
| `/dashboard/sales/customers/[id]/statement` | P4 | 4ef981a | done | orders newest first with items and discounts; PDF button disabled as on the web |
| `/dashboard/suppliers` | P4 | 4ef981a | done | same cards with supplier wording; totals from stock items (level × cost); no SUPPLIERS plan gate offline |
| `/dashboard/suppliers/[id]/statement` | P4 | 4ef981a | done | stock items and expenses merged, newest first |
| `/dashboard/finance` | P4 | 4ef981a | done | totals, filters, outstanding balances, ledger (entries and expenses, 50 at a time), new entry with split across flocks (evenly, by birds, by hand), settle, delete with reason; flock buying-cost and health-price prompts and the health expense backfill; no narrow-screen card list, no FINANCE plan gate offline |
| `/dashboard/analytics/compare` | P5 | 4ef981a | done | copied nearly as is; no narrow-screen chart layout |
| `/dashboard/reports` | P5 | 4ef981a | done | batch reports (dates, contents, PDF / Word, preview, WhatsApp), farm figures for a period, trend, categories, audit trail, farm PDF (`/api/reports/pdf`, drawn with jsPDF) |
| `/dashboard/team` | P6 | 4ef981a | in progress | members with role, contact and paused state, read-only; inviting, roles, permissions, pausing and removing need the server |
| `/dashboard/inbox`, `/inbox/team`, `/inbox/team/[memberId]` | P6 | 4ef981a | in progress | notifications tab done (reminders, health tasks, low feed) with links; messages, announcements, plan notices and team chat need the server |
| `/dashboard/messages` | P6 | 4ef981a | n/a | redirects to the inbox |
| `/dashboard/notifications` | P6 | 4ef981a | n/a | redirects to the inbox; daily reminders also show as Windows notifications |
| `/dashboard/settings` | P6 | 4ef981a | done | farm details, country, reminders, egg logging, sales, stock levels, link to houses and the trash; not offline: plan type card, security tab, connected devices; growth target left out (cannot be saved on the web) |
| `/dashboard/settings/trash` | P6 | 4ef981a | done | seven kinds with search and restore, deaths "Audit only"; no tab for the unused `sales` table |
| `/dashboard/settings/desktop-licenses` | P6 | 4ef981a | todo | needs the server |
| `/dashboard/profile` | P6 | 4ef981a | done | name, role, farm, edit name, data export; password, account deletion and legal links come with sign-in |
| `/dashboard/admin/logs` | P6 | 4ef981a | done | edits, deletions with details, recovery; restore works from the Deletions tab too (it never does on the web) |
| `/dashboard/license-upgrade` | P6 | 4ef981a | todo | payment opens in system browser; needs the server |
| `/dashboard/unauthorized` | P2 | 4ef981a | done | shown in place of a page the user may not view |

## Platform

| Feature | Phase | Desktop | Notes |
|---|---|---|---|
| Tauri window, local SQLite (WAL, FK), migrations, logs | P0 | done | `pl-store`, `app/src-tauri` |
| Design tokens from `globals.css` | P0 | done | copied verbatim to `ui/src/index.css` |
| Server sync endpoints `/api/desktop/*` | P1 | in progress | on the web branch `feat/desktop-sync`, not deployed; push covers houses and flocks |
| Online / offline login, keyring, argon2id, Google through the browser | P2 | done | one database per account; idle lock not built |
| Sync engine (push / pull / rebase) | P2 | done | works for every record coming in; going out, houses and flocks until the server takes the rest |
| Ed25519 license blob, read-only after grace | P1–P2 | done | needs `PL_LICENSE_PUBLIC_KEY` at build time |
| Backups, restore, recovery of a damaged database | P7 | done | `pl-store::backup`, Settings → Backup |
| Crash and error logs | P7 | done | `app/src-tauri/src/logging.rs` |
| Installers (NSIS, MSI) | P7 | in progress | build unsigned; signing needs a certificate |
| Auto-update | P7 | todo | needs a place to publish versions |
| Out of scope | — | n/a | `/admin` console, marketing/legal pages, onboarding beyond sign-in + farm picker |

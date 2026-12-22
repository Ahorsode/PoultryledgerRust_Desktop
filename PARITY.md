# Web → desktop parity

**Last ported web commit:** `f120852` (poultry-pms `main`; `f120852` only moved `src/lib` files, so rows ported at `4ef981a` still hold)

Status values: `todo` · `in progress` · `done` · `n/a` (with a reason).
To refresh: `git -C ../poultry-pms log --oneline 4ef981a..HEAD -- src prisma`, then update the rows and the hash above.

## Screens (`src/app/dashboard/**`)

| Web route | Phase | Web commit | Desktop | Notes |
|---|---|---|---|---|
| `/dashboard` (executive dashboard) | P5 | 4ef981a | todo | |
| `/dashboard/houses` | P2 | 4ef981a | in progress | offline add/edit/delete done (owner/manager rule, FK refusal, copy); sync waits on the server decision |
| `/dashboard/flocks` | P2 | 4ef981a | in progress | register, lifecycle + species filters, head-count bar, add (incl. first-house step), edit (count sync, status, growth target), delete with reason + delete log, log mortality (died / sick), Manage button and double-click to manage; quick sell opens Sales on the flock; not yet: batch reports button, financial setup after add |
| `/dashboard/flocks/[id]` | P3 | f120852 | in progress | header (breadcrumbs, head count), quick log (weight, feed, eggs, deaths / sick), age / FCR / mortality / stock cards, egg and mortality charts, health schedule panel, batch details, recent activity, logs history (feed, mortality, eggs, weight, health); not yet: finance strip, finance and sales charts, revenue / expense breakdowns, initial investment, Sale and Expense quick logs, Sales / Expenses history filters (P4), report generator (reports phase), plan gate `BATCH_DETAILS` (no plan offline); feed picker is a plain list, not a search box |
| `/dashboard/flocks/analytics` | P5 | 4ef981a | todo | |
| `/dashboard/feed` | P3 | f120852 | done | log / edit / delete feedings from stock or a mix, feed mixes, FCR, active mixes, inventory check, ingredient usage, history; "Add feed stock" goes to the stock screen |
| `/dashboard/feed/analytics` | P5 | 4ef981a | todo | |
| `/dashboard/eggs` | P3 | f120852 | done | log / edit / delete collections, "Unsorted" category and egg stock item, layer flocks, today tray, stock filter; not yet: Sales tab (P4), CSV/PDF downloads, Egg analytics link, Open batch link |
| `/dashboard/eggs/analytics` | P5 | 4ef981a | todo | |
| `/dashboard/mortality` | P3 | f120852 | done | totals, quick logger, history (50 newest, like the web), "Explore" opens the unit's page |
| `/dashboard/quarantine` | P3 | f120852 | done | rooms, isolate (with new-room path), recover / died; no plan-feature lock in local mode |
| `/dashboard/health` | P3 | f120852 | done | vaccination & medication schedules: several at once, new items to stock, status (with ONE_TIME / measured stock use and restore), delete, overdue; no plan gate offline |
| `/dashboard/climate` | P3 | f120852 | n/a | the web route only redirects to `/dashboard/houses` and is not in the navigation; the houses page shows no climate readings, so there is nothing more to port |
| `/dashboard/inventory` | P4 | 4ef981a | done | in stock / used up, egg stock by active layer flock, counts, tables by type; add (supplier, paid in full / part / not, purchase expense, supplier balance), edit, delete with reason, add a supplier from the form; no narrow-screen card list, `?quick=add` waits for the dashboard (P5) |
| `/dashboard/inventory/[id]` | P4 | 4ef981a | done | stock left, recorded usage, each feeding or scheduled dose with its flock |
| `/dashboard/sales` | P4 | 4ef981a | done | figures, 50 newest orders, top customers; two-step sale form (eggs oldest first or from one flock, birds, other items; line and sale discounts, free crates; cash / MoMo / bank / credit; hand over now or later; add a customer from the form), record payment, complete, cancel, invoice PDF (saved to Downloads) and WhatsApp Web; reads sales settings (the screen to change them is P6); no narrow-screen card list, `?quick=sell` waits for the dashboard (P5) |
| `/dashboard/sales/[id]` | P5 | 4ef981a | todo | shows the old `sales` table, which nothing on the web writes any more; only sales analytics links to it, so it moves with analytics |
| `/dashboard/sales/analytics` | P5 | 4ef981a | todo | |
| `/dashboard/sales/customers` | P4 | 4ef981a | done | totals, cards (call / profile dialogs), add with the folded address and old balance; no back arrow (dashboard is P5), no "Call now" link and no CRM plan gate offline |
| `/dashboard/sales/customers/[id]/statement` | P4 | 4ef981a | done | orders newest first with items and discounts; PDF button disabled as on the web |
| `/dashboard/suppliers` | P4 | 4ef981a | done | same cards with supplier wording; totals from stock items (level × cost); no SUPPLIERS plan gate offline |
| `/dashboard/suppliers/[id]/statement` | P4 | 4ef981a | done | stock items and expenses merged, newest first |
| `/dashboard/finance` | P4 | 4ef981a | done | totals, filters, outstanding balances, ledger (entries and expenses, 50 at a time), new entry with split across flocks (evenly, by birds, by hand), settle, delete with reason; flock buying-cost and health-price prompts and the health expense backfill; no narrow-screen card list, no FINANCE plan gate offline |
| `/dashboard/analytics/compare` | P5 | 4ef981a | todo | |
| `/dashboard/reports` | P5 | 4ef981a | todo | + PDF export (`/api/reports/pdf`) |
| `/dashboard/team` | P6 | 4ef981a | todo | read offline, edit online |
| `/dashboard/inbox`, `/inbox/team`, `/inbox/team/[memberId]` | P6 | 4ef981a | todo | queued sends |
| `/dashboard/messages` | P6 | 4ef981a | todo | |
| `/dashboard/notifications` | P6 | 4ef981a | todo | + local reminders |
| `/dashboard/settings` | P6 | 4ef981a | todo | |
| `/dashboard/settings/trash` | P6 | 4ef981a | todo | |
| `/dashboard/settings/desktop-licenses` | P6 | 4ef981a | todo | |
| `/dashboard/profile` | P6 | 4ef981a | todo | |
| `/dashboard/admin/logs` | P6 | 4ef981a | todo | farm audit log (edit/delete logs + trash), OWNER/MANAGER only |
| `/dashboard/license-upgrade` | P6 | 4ef981a | todo | payment opens in system browser |
| `/dashboard/unauthorized` | P2 | 4ef981a | done | shown in place of a page the user may not view |

## Platform

| Feature | Phase | Desktop | Notes |
|---|---|---|---|
| Tauri window, local SQLite (WAL, FK), migrations, logs | P0 | done | `pl-store`, `app/src-tauri` |
| Design tokens from `globals.css` | P0 | done | copied verbatim to `ui/src/index.css` |
| Server sync endpoints `/api/desktop/*` | P1 | todo | blocked: where the sync API lives (PROGRESS.md) |
| Online / offline login, keyring, argon2id | P2 | todo | blocked on the server decision; a local profile (owner of "My farm") stands in |
| Sync engine (push / pull / rebase) | P2 | todo | outbox + `sync_state` tables exist (P0) |
| Ed25519 license blob, read-only after grace | P1–P2 | todo | |
| Out of scope | — | n/a | `/admin` console, marketing/legal pages, onboarding beyond sign-in + farm picker |

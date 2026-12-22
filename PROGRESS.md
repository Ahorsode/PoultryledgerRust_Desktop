# Progress

## P2 – Sign-in and sync on the desktop (done, against a local server)

- **Accounts**: one database per account. Sign in with email or phone and password, an invite code (then choose a
  password), or **Continue with Google** through the person's own browser. Without internet the password last used here
  works, and the sign-in is finished by itself when the server is back. Google accounts need internet to sign in.
- **Without an account** the app works as before; those records stay separate and are never sent.
- **Sync** (`pl-store::sync`, `pl-sync`, `app/src-tauri/src/syncing.rs`): 2 s after a change, every minute, at start and
  on "Sync now", with growing pauses after a failure. Unsent changes are undone, the server's rows written, and the
  changes run again on top, so the screen is always "the website plus what I have not sent".
- **Refused changes** are taken back and listed with the reason. A kind of change the server cannot take yet waits, and
  so do the ones after it; new records still arrive.
- **Rights withdrawn** (password changed, computer switched off, no farm left): signed out, unsent changes kept. An ended
  plan: read-only.
- Schema v11: `outbox.status` gains `sent`, `sync_state.cursor` is text, new `sync_inbox` and `base_rows`.
- **Tested**: 60 random runs of two computers and a server, 120 steps each, end with identical records (15 runs in the
  normal test run); 5 end-to-end tests through the real web app on a throwaway database; and by hand in the built app:
  wrong and right passwords, both directions, the server going away and coming back, offline sign-in, an invite code, a
  changed password, an ended plan, and the browser sign-in with a password account in place of Google.
- **Not tested**: Google itself (it needs the website's keys, so only once deployed), and the production website.
- **Not built**: locking after inactivity, and bringing records made without an account into one.
- The web asks new owners to accept its terms before the dashboard opens; the desktop does not.

## P1 – Server sync foundation (in the web app; built, not deployed)

**Decided by the owner on 2026-12-22: sync is added to the web app.** It is on the local branch `feat/desktop-sync`
of `poultry-pms` (worktree `../poultry-pms-desktop-sync`), not pushed. How it works: `docs/desktop-sync.md` there.

- Done: sign-in, refresh with rotating tokens, first password from an invite code, computer binding, a signed licence per
  farm, pull / bootstrap with a table and column allow-list, and idempotent push for all 49 kinds of change.
- The web's own server actions run for pushed changes, in one transaction and with the desktop's ids, so both follow the
  same rules. 37 server tests; the web's other tests, lint and build pass.
- **Every kind of change is compared**: the end-to-end test makes 58 changes of all 49 kinds without internet, sends them,
  and finds every record as the desktop had worked it out. Only the audit log's own notes and some ids differ.
- One rule was added on the web: eggs collected on the same day are sold in the order they were entered. Before, the
  database picked, so which flock was credited with a sale could be chance. The desktop now uses the same rule.
- A first load of 50,000 rows took 1.3 s against a local database.
- Different from the prompt: the change log is its own table, not a `syncVersion` column on each table (that would break
  web pages that pass rows to the browser), and the cursor is text, not a number.
- `docs/flutter`'s `/api/licenses/device/activate` is not built: this app registers its computer when signing in.
- **To go live, the owner:** sets the two secrets, then merges. Merging to `main` changes the live database.

## Current phase: P7 – Hardening (done, except what needs a certificate, a place for updates, or the server)

### Done in P7
- **Backups** (`pl-store::backup`): a copy every day (7 kept) and before each update or restore (3 kept) in
  `<data>/backups`. Settings has a Backup tab for the owner: save a copy anywhere, restore one of these or a file.
  A backup is checked and brought up to date in a scratch copy before it replaces anything.
- **A damaged, missing or emptied database** is replaced at start by the newest good copy; the damaged file is kept
  and a banner says which day the records are from. With no good copy, the app says so and changes nothing.
- **Crash logging**: 14 daily logs, one file per crash (10 kept), and screen errors are logged too. A screen that
  fails shows a message in its place while the menu keeps working. "Open the logs folder" is on the Backup tab.
- **Speed** (`cargo run --release -p pl-store --example big_farm -- <new folder>` makes a farm of about 60,000 rows
  and times every read): written in 0.5 s, every screen's read under 200 ms (slowest: flock comparison, 123 ms).
  Long lists skip drawing what is off screen, sales analytics lists 50 orders at a time, and formatters are reused.
  Timed by clicking through the debug build: most pages draw in under 200 ms. Analytics (1 s) and the flock page
  (0.7 s) are slower there because debug Rust is slow; the release app itself has not been timed.
- **Accessibility**: axe-core (WCAG 2.1 A and AA) run over the pages. Fixed: lists that could not be scrolled with
  the keyboard, the profile's list markup, Tab leaving an open dialog, and focus being lost when one closes. Left:
  colours below 4.5:1 that come from the web's palette (white on the green buttons is 3.8:1), see Questions.
- **Parity sweep up to web `cb8bc4b`** (38 commits, nearly all a new phone layout). Ported the two that change the
  desktop: "Where did they die?" when recording deaths (`isolation.death` now takes a cause, notes and a date), and
  this week's revenue compared with the week before.
- Tried in the built app with a generated farm, never the owner's data: both damaged-database cases, a deleted
  database, the Backup tab, a restore, and deaths in quarantine. Not tried by hand: saving
  a backup to, and restoring one from, a folder picked in Windows' file window (the copying itself is tested).
- **The website's logo** (`public/logo.png`) is the app, taskbar and installer icon and sits beside the name in the
  menu. The icons are made from it with part of the white margin trimmed and rounded corners (`tauri icon`).
- In debug builds `POULTRY_LEDGER_DATA_DIR` points the app at another data folder.

### Not done in P7
- **Signing** needs a code-signing certificate from the owner. Until then Windows warns when the installer is run.
- **Auto-update** needs a place to publish versions, and a signing key for them.

## P6 – Team and admin bits (the offline parts are done; the rest needs the server)

### Done in P6
- Settings (`settings_data`): farm details, country with its currency, reminder times, egg and sales defaults,
  low-feed levels. Mutations `farm.update`, `farm.country`, `farm_settings.update`, `sales_settings.update`,
  `inventory.reorder_level`. The egg form, sales form, dashboard and inbox read them.
- Trash (`trash_list`) and the audit log (`audit_data`), with `egg_production.restore`, `feeding.restore`,
  `expense.restore`, `order.restore`, `inventory.restore` beside the older `flock.restore`.
- Profile: `profile.update` (schema v10 adds `users.middle_name`), and "Download my data", a JSON file of every
  farm table saved to Downloads (`data_export`; a test fails if a new table is forgotten).
- Inbox (`inbox_data`): `farm-alerts.ts` ported to `pl-domain::alerts` with the web's own tests.
- Daily reminders on this computer (`reminders.rs`): a Windows notification when eggs or feeding are not logged by
  the set time, once a day each, checked every minute while the app is open. New dependency:
  `tauri-plugin-notification`.
- Team: the members this computer knows, read-only.

- The menu and the page scroll separately, and each page opens at its top.
- Looked at in the built app, saving nothing: settings, trash, deletions with details, profile, inbox, team. The
  Windows notification itself has not been seen yet (its once-a-day rule is tested), and saving settings,
  restoring and exporting are covered by tests only.

### Waiting for the server (P1 decision)
Inviting and changing staff, team chat, messages and announcements from Poultry Ledger, plans (Solo / Team, license
upgrade), connected devices, passwords, and account deletion. With no server there is nobody to chat with, so the
prompt's "queued sends" wait too.

## P5 – Dashboard, analytics and reports (offline, done)

- Dashboard (`dashboard_data`): the farm overview, the owner's "Farm summary", and the finance roles' and
  workers' own dashboards. The app now opens on it. Its shortcuts open the target page with the form showing.
- Analytics (`batch_reports`): flock performance ("Batch reports" on Livestock) and the comparison page
  ("Analytics" in the sidebar) share one view, which reuses the flock page's money code. Egg, feed and sales
  analytics are linked from their pages.
- Reports (`farm_report`): the farm figures for a period, and "Make a report" for one flock or all of them, as
  PDF, Word or a WhatsApp message; also on the flock page. The eggs screen downloads CSV and PDF.
- Rust saves every download (`download_save`): only `.pdf`, `.doc` and `.csv`, only to Downloads, never over
  another file.
- `pl-domain::performance` ports `batch-performance.ts`, `executive-metrics.ts` and `farm-reminders.ts`. The
  same examples were run through the web's own TypeScript and gave identical results.
- Looked at in the built app, with the real data and with sample figures put into the window only (nothing
  saved): dashboard, summary, comparison, flock performance, egg and feed analytics, reports, the report
  maker's preview. Sales analytics, the finance roles' and workers' dashboards, and saving a file to Downloads
  are covered by tests only; the PDFs were drawn to a scratch folder and checked by eye.
- No schema change. Not ported: `productivity-index.ts` (the web works it out but no screen shows it) and the
  old `sales` table (below).


## P4 – Commerce and finance (offline, done)

### Done in P4
- Schema v7: `customers`, `suppliers`, `orders`, `order_items`, `expenses`, `expense_allocations`, with the
  Postgres names. `orders.invoice_number` stays empty offline; the server's sequence assigns it.
- Customers and suppliers: `customer.create` (no permission check, as on the web) and `supplier.create`
  (needs "edit customers"); old balances keep two decimals. The card lists, the call and profile dialogs and
  both statements read the local tables. Totals count deleted orders and stock items, as the web does.
  The farm's currency follows its country, then its settings, then GHS (`countries.ts` copied from the web).
- The sidebar now has the web's "Farm" and "Business" groups, and shows each item only to the roles the
  web lists for it.
- Finance hub: schema v8 (`financial_transactions`, `audit_logs`). `expense.create` (with the split across
  flocks in `expense_allocations`), `financial_transaction.create` / `.settle` / `.delete`,
  `batch.financials` (a flock's buying cost, logged as expenses), `health_item.cost` and
  `health_stock_expense.repair` (the purchase expense for priced health stock). Each writes the audit note
  the web writes. The web has no expenses page of its own; expenses are listed and added in the hub.

- Stock screen: `inventory.create` now also takes the price, supplier and payment (it logs the purchase
  expense and adds what is owed to the supplier's balance); `inventory.update` and `inventory.delete` are
  new. No schema change. The feed screen's "Add feed stock" opens it, replacing the stopgap form.

- Sales and orders: schema v9 (`sales_settings`, `order_item_batch_allocations`). `order.create` prices and
  checks every line again from the farm's own records, takes eggs from the oldest collections, splits the
  revenue across the flocks they came from and keeps one ledger row per order; `order.status` completes,
  cancels and puts goods back; `payment.record` settles part or all of what is owed. The invoice is drawn
  by the web's jsPDF code; Rust saves it to Downloads (never over another file) and opens only
  `https://web.whatsapp.com/send?` links. Offline orders have no invoice number yet, so the invoice shows
  the end of the order's id until the server gives one.
- The debug build has been opened and every screen looked at through the web view's debugging port (works
  with the screen locked): start it with
  `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333`. Nothing was saved that way, so
  recording a sale, saving an invoice and opening WhatsApp have been tested only by the automated tests.

- The flock page's money: `pl-domain::batch_finance` and `batch_consumption` port the web's
  `computeBatchFinance`, `farm revenue by batch` and feed / medicine cost sharing. The figures are floats
  rounded at the same steps as the web (only stored money is decimal), and one worked example was run
  through the web's own TypeScript and gave identical totals, months and shares. The page shows revenue,
  expenses and profit, both charts, the breakdowns, the initial investment, the Sale and Expense quick logs
  (`order.create`, `expense.create`) and the Sales / Expenses history. Rust sends no revenue, expense or
  profit figures to people without finance access.
- Eggs: the Sales tab (100 newest completed egg sales), the "Sales page" link and double-click to the flock.
- Adding a flock now goes on to "What did this flock cost?" (`batch.financials`), as on the web.
- The flock page and the Sales tab were looked at in the built app, with sample figures put into the window
  only (nothing saved); the cost dialog is covered by a UI test only.


## P3 – Daily operations (offline, done)

### Done in P3
- Mortality and quarantine: `health_event.log`, `isolation.return`, `isolation.death`, `isolation_room.create`;
  schema v3 (`mortality`, `isolation_rooms`). Form checks (head count, cause) run before the change is queued;
  replay runs only the server rules, so a queued change never fails on a stale form check.
- Eggs: `egg_production.create` / `.update` / `.delete`; schema v4 (`farm_settings`, `egg_categories`,
  `inventory`, `egg_production`). Good eggs go into the "Eggs (Unsorted)" stock item as on the web. Farm
  settings fall back to the web defaults (30 per crate, crates, unsorted) until a Settings screen exists.
- Feed: `inventory.create`, `feed_formulation.create`, `feeding.create` / `.update` / `.delete`; schema v5
  (`feed_formulations`, `feed_formulation_ingredients`, `daily_feeding_logs`, `weight_records`). Stock and
  mix levels move exactly as the web's decrements; stock checks run when the change is applied, as on the
  server. FCR reads `weight_records`, which get a screen with the weights work.
- Health schedules: `health_schedule.create` (several at once), `health_item.register`,
  `health_schedule.status`, `health_schedule.delete`; schema v6 (`vaccination_schedules`,
  `medication_schedules`). Completing a schedule takes it from the health stock item of the same name
  (one-time items go to zero and cannot be completed twice; measured items lose the amount); moving it
  out of "completed" puts it back. The plan check (`checkFeature(HEALTH)`) is skipped: a local profile has
  no plan.
- Weights and the flock page: `weight.log` (three decimals, as the `Decimal(10,3)` column keeps them);
  `health_event.log` takes an optional log date for the page's quick log. The page (`flock_detail` view)
  reads the unit and every log against it, works out age, FCR, mortality rate and the daily egg and
  death series in Rust, and lists the feed for the quick log. Livestock rows open it (Manage button or
  double-click) and so does "Explore" on the mortality history. The finance parts came with P4.
- Climate: the web route only redirects to Houses, which shows no climate readings; nothing to port.
- Eggs, feed, health and the flock page were opened in a debug build during P4 and display correctly;
  saving from them is covered by Rust and UI tests only.

## P2 (offline part) – Houses and Flocks (done)

The owner said "continue" without choosing how sync reaches the server, so the work went on with the
option that changes neither the web app nor the live database: the offline core.

### Done in P2 so far
- SQLite v2 schema: `users` (no password), `farms`, `farm_members`, `user_permissions`, `houses`, `batches`,
  `delete_logs`, `app_meta`, using the exact Postgres table/column names so pulled rows copy straight in.
- `pl-domain`: `AuthContext` + `checkWorkerPermissions` port, the house owner/manager rule, livestock kinds,
  breeds, `normalizeBreedValue`, labels, flock validation (RegisterBatchForm's messages), count sync on edit,
  head-count maths, timestamps, and the `Mutation` enum (`house.create|update|delete`, `flock.create|update|delete|restore`).
- `pl-store`: `run_mutation` = validate → permission → apply → outbox row, in one transaction; local profile;
  read views with labels. Tests prove: rules and messages, rollback leaves no outbox row, restart keeps data
  and queue, and replaying the outbox on another database gives identical rows (the basis of sync rebase).
- Tauri commands with ts-rs types; UI: sidebar shell, local-mode banner, offline / pending-changes indicator,
  Houses page and Livestock page.

### Next
- The server decision (see Questions), then online sign-in, pull/push and the end-to-end tests.
- Without it: P3 daily operations (feed, eggs, mortality incl. isolation, health) offline.

## P0 – Scaffold & loop (done)

### Done
- Cargo workspace with `pl-domain`, `pl-store`, `pl-sync`, `pl-auth`, `pl-reports` and the Tauri 2 app.
- `pl-domain`: UUIDv7 ids, `Money` (rust_decimal, TEXT in SQLite, JSON string like Prisma), `Role` enum matching Prisma.
- `pl-store`: SQLite with WAL, foreign keys, busy timeout; `rusqlite_migration`; v1 schema = `outbox` + `sync_state`.
- `pl-sync`: retry backoff (1 s → 5 min cap, jitter).
- Tauri app opens a window, opens the local DB in the app-data folder, writes rolling logs, exposes `app_info`.
- UI: Vite + React + TS + Tailwind 4 with the web's `globals.css` tokens; types generated from Rust by ts-rs.
- `scripts/check.ps1`, `scripts/build.ps1` (NSIS + MSI), CI workflow for Windows.

### Next (P1 – server sync foundation) — see P1 at the top
- Migrations: `sync_version_seq` + `syncVersion` triggers, `sync_tombstones`, `sync_mutations`, `device_refresh_tokens`.
- `/api/desktop/health`, `auth/{login,refresh,logout}`, `sync/{push,pull,bootstrap}`; `/api/licenses/device/activate`.
- Ed25519 license blob; per-role table/column allow-list; Vitest coverage.

### Conventions decided
- Timestamps in SQLite: UTC RFC 3339 TEXT with milliseconds (`2026-12-14T09:30:00.000Z`), so they sort as text.
- Outbox order is the local `seq` column (AUTOINCREMENT), never a clock.

## Known issues
- The installer is unsigned until there is a code-signing certificate.
- One local database for now; one SQLite file per account arrives with login in P2.

## Prompt vs code (found during P0)
- **Location:** the prompt puts the app in `poultry-pms/desktop/`. The owner chose `hosting_pfms/desktop/`
  (its own git repo next to the web app), so the web repo needs no tsconfig/ESLint/Vitest/Vercel exclusions,
  and the CI workflow lives here, not in `poultry-pms/.github`.
- `/api/licenses/device/activate`: the folder `src/app/api/licenses/device/` exists but is **empty** — build it in P1.
- `graceRescueUsedAt` exists in the schema but **no code in `src/` reads or writes it**; offline grace rules
  must come from what `licenses.ts` / `billing/access.ts` actually do.
- Soft-deleted tables carry **both** `isDeleted` (`is_deleted`) and `deletedAt` (`deleted_at`), except `DeleteLog`
  (only `deletedAt`). Desktop reads will filter on `deleted_at IS NULL` as the prompt says, and sync both columns.
- No `.vercelignore` exists in the web repo (moot now that desktop is outside it).

## Questions for the owner
- **Restore in the audit log's Deletions tab never works on the web.** The app saves deleted records as JSON, but
  `restoreDeletedRecord` expects an older header-and-values format and answers "Invalid log data format". The
  details window shows the raw JSON for the same reason. On the desktop the button takes the record out of the trash,
  shows only while it is there, and the details are readable. Deleted ledger entries cannot be restored in either app.
- **The growth target in Settings cannot be saved on the web**: the list shows "undefined" names and saves "not a
  number", and no screen uses the value. The desktop leaves the section out.
- **Anyone signed in can change farm and sales settings and feed levels** by calling the actions directly; only the
  page is limited to owners and managers. The desktop copies this in its rules, and limits the page the same way.
- **Feedings can be restored without any permission**, and the web's restore does not limit them to the farm. The
  desktop keeps the missing permission check but limits it to the farm.
- **Restoring moves no stock or head counts**, as deleting does not either. The desktop copies this.
- **"Alert below" says kg on the web** for every feed; the desktop shows the item's own unit. The trash says bags
  for feedings, not kg.
- **Owners see one of two dashboards on the web.** PREMIUM farms get "Farm summary", the others the overview.
  This computer does not know the plan, so the desktop lets owners switch, starting on the overview.
- **Web bugs the desktop does not copy**, because the page would be empty or wrong:
  - Egg analytics reads fields that do not exist, so the web always shows 0 eggs and 0 cracked.
  - Feed analytics leaves the feed's name blank for the same reason.
  - Sales analytics and `/dashboard/sales/[id]` read the old `sales` table, which nothing fills any more. The
    desktop uses the farm's orders. No web page links to sales or feed analytics; the desktop has buttons.
  - The finance roles' dashboard says "Walk-in" for every order; the desktop shows the customer and status.
  - The farm PDF says feed is in kg, but feed is logged in bags; the desktop says bags.
  - Egg and feed analytics leave out deleted records, as their main pages do.
- **The dashboard counts deleted and cancelled records.** Deleted flocks still marked active appear under
  "Active units" and "Live animals"; deleted eggs and deaths, and cancelled or deleted orders, are in the
  totals. **Decided by the owner on 2026-12-22: keep matching the web.** Change it here only if the web changes.
- **Medication alerts never wait.** Every pending medication shows as "due", however far off, while
  vaccinations show 3 days ahead. The desktop copies this.
- **"Quantity (kg)"** on the dashboard's unit cards is the number of animals. The desktop copies this.
- **The Reports page's average FCR is a guess**: it assumes 1.8 kg per bird and shows 1.65 when nothing was
  fed. "Deaths" there includes sick birds. The desktop copies both.
- **Reminders use UTC**, like the web's server: 18:00 means 18:00 in Ghana, an hour later in Nigeria.
- **The farm PDF has no button on the web** (only its address works). The desktop has "Download PDF".
- **The flock page counts deleted logs.** `getFlockDeepDive` reads the unit's feedings and egg
  collections without `isDeleted: false`, so deleted ones still show in Recent activity and the logs
  history and still count in FCR and the egg chart. The desktop copies this. It also opens deleted units.
- **The flock page's quick log for sick birds** has no head-count check, so it can take the count below zero (the
  mortality screen's form checks it). Deaths now ask where the birds died and cannot exceed that count.
- **`logWeight` has no permission check** and accepts any number, zero and negatives included. The desktop
  copies this.
- **Health schedule status changes and deletes have no permission check** on the web
  (`updateHealthScheduleStatus`, `deleteHealthSchedule`); a worker with view-only health access who calls
  them directly can complete or delete schedules. The desktop copies this; creating schedules and adding
  stock do check `health.edit`.
- **Health stock is matched on exact upper-case categories.** An item added from the feed screen's form
  as "medicine" (lower case, as that form saves it) never shows on the health screen and is not taken
  from stock when a schedule for it is completed. The desktop copies this.
- **Feeding logs have no permission check** in `createFeedingLog` / `updateFeedingLog` / `deleteFeedingLog`
  (only the page hides the buttons), and `updateFeedingLog` matches on `id` without the farm. The desktop
  keeps the missing permission check but scopes edits to the farm.
- **The FCR card** sums every feeding of an active flock, deleted ones included, and lists deleted flocks
  that are still `active`. The desktop copies this.
- **Editing or deleting a feeding** does not put the feed back in stock on the web; nor here.
- **Deleted egg collections still show on `/dashboard/eggs`**: `getAllEggProduction` has no
  `isDeleted: false` filter, so a deleted row stays in the list and its eggs still count in the totals.
  The desktop hides deleted rows. Say if you want the web's behaviour instead.
- **Editing or deleting an egg collection** leaves `eggsRemaining` and the egg stock item unchanged on the
  web; the desktop does the same.
- **Isolating sick birds with "No room"** sends `isolationRoomId: ''` to `logHealthEvent`, which the
  `mortality.isolation_room_id` foreign key refuses, so on the web that choice always fails (as does
  isolating when the farm has no rooms). The desktop stores no room, as the label promises.
- **Mortality total** on `/dashboard/mortality` adds up only the 50 newest deaths although it says
  "Total deaths (history)". The desktop shows the same number for now.
- **`transferToIsolation`** adds to `isolationCount` without taking from `currentCount` (the other isolation
  paths do both). No screen calls it, so the desktop leaves it out.
- **Houses: edit buttons vs. permission.** On the web a WORKER with "edit houses" permission sees the
  add/edit/delete buttons, but the server actions only allow the farm creator or a MANAGER, so every try
  ends in "Unauthorized". The desktop copies this exactly (buttons shown, action refused). Intended?
- **First vaccination on "Add a flock".** The web form has optional vaccination date/name fields but never
  sends them to `createBatch`, so they are lost. The desktop leaves the fields out until this is settled.
- **Deleting a house that has (even deleted) units** fails on the web with a generic "Failed to delete house";
  the desktop matches. A clearer message would need a web change first.
- **Customer and supplier totals count deleted records.** `getCustomerStats` adds up every order, and
  `getSupplierStats` every stock item, with no `isDeleted` filter, so deleted sales still count towards
  "Portfolio value" and a customer's "Sales". The desktop copies this for now.
- **Anyone can add a customer.** `createCustomer` has no permission check (only the button is hidden),
  while `createSupplier` needs "edit customers". The desktop copies this.
- **Supplier "Orders" are stock items.** The supplier card's "Orders" and "Total paid" count the stock
  items linked to the supplier (level × cost), not purchases or expenses; the statement also lists
  expenses. The desktop copies this.
- **Medicine and vaccines bought through the stock form are counted twice in Finance.** Adding a priced item
  that is paid for logs an "Inventory Purchase" expense. The next visit to Finance finds no "Health stock
  cost" expense for it and logs the cost again. The desktop copies this.
- **Vaccine purchases are filed under "Other"**, because the stock form only maps feed and medicine to an
  expense category.
- **Editing stock shows payment choices that do nothing**, and clearing an item's price or supplier keeps
  the old one. The web's edit also does not check that the supplier belongs to the farm.
- **"It cost nothing" never stops the flock cost prompt.** The prompt saves 0.001 as the flock's buying
  cost, but the column keeps two decimals, so it is stored as 0 and the flock is asked about again on the
  next visit; it also logs a 0.00 "Initial cost" expense each time. The desktop copies this.
- **Finance dates are read as UTC.** The hub's "Date and time" field is sent without a time zone and the
  server reads it as UTC, so outside UTC+0 the stored time is off by the farm's offset (no change in
  Ghana). The desktop reads it the same way.
- **A health price with nothing to bill** is saved but reported as an error ("Could not log expense…"),
  because the web's action returns the error without undoing the price. The desktop does the same.
- **Audit notes format money with commas** ("GHS 1,200.00"); the web uses the currency's home style
  (for example "EUR 1.200,00"). Only the note text differs.
- **Workers can be refused at the farm's own price.** The server prices eggs one by one to two decimals, so
  a crate at 40.00 becomes 30 x 1.33 = 39.90, while the form asks for exactly 40.00. For people who cannot
  change prices the two may not match and the sale is refused. The desktop copies the server's sums.
- **Cancelling an order leaves the money behind.** The customer still owes the unpaid part and the ledger
  entry stays. The desktop copies this.
- **"Record payment" hardly ever shows.** Credit sales handed over at once are COMPLETED, and the button
  only shows on PENDING orders. Settling them in Finance does not lower what the customer owes.
- **Who may record payments differs between button and server.** Cashiers see it and are refused; managers
  are allowed and have no button.
- **`updateOrderStatus` checks no sales permission** (only a rule for cashiers and paid orders).
- **A sale paid in full and completed at once gets no paid date.**
- **The payment dialog starts at the sale's full total**, even after a part payment.
- **Every invoice says "Amount Paid" with the full total**, also for sales on credit, and always shows 15%
  tax as included. The desktop prints the same.
- **The flock page shows buying costs to everyone.** "Initial investment" is sent and shown to people
  without finance access, while every other money figure is hidden. The desktop copies this.
- **Deleted egg sales still count as flock revenue**: the shares of an order's eggs are read without
  checking that the order was deleted. The desktop copies this.
- **Sales with no active flock are shared among the active ones.** That includes sales of flocks since
  sold out or closed: their money moves to the other flocks by head count, dated today, and the closed
  flock's own page shows no revenue. The desktop copies this.
- **Two stock items with the same name** share one usage record on the flock page (the later one wins), so
  feed or medicine costs can land on the wrong purchase. The desktop copies this.
- **The quick Sale's customer name is only text** in the item's description; no customer is linked.
  The desktop copies this.
- **Records made without an account**: should signing in offer to move them to the farm on the website? The outbox has every
  change, so it can be done once the server takes all kinds.
- **Some of the website's actions check no permission.** Their buttons are hidden, but the actions themselves let any
  signed-in member of the farm change an order's status, edit or delete feedings, change or delete vaccine and medicine
  schedules, add customers and feed recipes, and log weights. Farm and sales settings too; for the desktop those are limited
  to the owner and managers. Some also find records by id without checking the farm (`updateFeedingLog`,
  `deleteFeedingLog`, `restoreFeedingLog`): someone from another farm who knows an id could change it on the website. The
  desktop's pushes check the farm first. Worth fixing on the website.
- **Does a paid plan include the desktop app?** The web has both a farm plan and a separate licence per computer (a new
  one starts with 30 days). The signed licence carries both dates; which one makes the app read-only is not decided. For now the farm plan does.
- **Some of the web's colours are hard to read** for people with weak sight: white on green buttons (3.8:1), green
  and amber small text on grey (2.6 to 3.5:1) and red on grey (3.4 to 4.5:1); the guideline is 4.5:1. The desktop
  copies them. Change them in the web's `globals.css` first, then here.

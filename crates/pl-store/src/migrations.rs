//! Schema migrations, applied in order and tracked in `PRAGMA user_version`.
//! Append new migrations; never edit one that has shipped.

use rusqlite_migration::{Migrations, M};

/// How many migrations there are; `PRAGMA user_version` after the last one.
pub(crate) const SCHEMA_VERSION: i64 = 11;

pub(crate) fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(V1_SYNC_CORE),
        M::up(V2_FARM_CORE),
        M::up(V3_MORTALITY),
        M::up(V4_EGGS),
        M::up(V5_FEED),
        M::up(V6_HEALTH),
        M::up(V7_COMMERCE),
        M::up(V8_LEDGER),
        M::up(V9_SALES),
        M::up(V10_PROFILE),
        M::up(V11_SYNC),
    ])
}

/// What the sync engine keeps: the server's cursor is text; an applied change
/// waits as `sent` until a pull confirms it; pulled rows wait in the inbox; and
/// `base_rows` holds the server's version of each row an unsent change touched.
const V11_SYNC: &str = r#"
CREATE TABLE outbox_new (
    seq          INTEGER PRIMARY KEY AUTOINCREMENT,
    mutation_id  TEXT    NOT NULL UNIQUE,
    name         TEXT    NOT NULL,
    args_json    TEXT    NOT NULL,
    farm_id      TEXT    NOT NULL,
    created_at   TEXT    NOT NULL,
    status       TEXT    NOT NULL DEFAULT 'pending'
                         CHECK (status IN ('pending', 'sent', 'applied', 'rejected')),
    attempts     INTEGER NOT NULL DEFAULT 0,
    last_error   TEXT
);
INSERT INTO outbox_new SELECT seq, mutation_id, name, args_json, farm_id, created_at, status, attempts, last_error FROM outbox;
DROP TABLE outbox;
ALTER TABLE outbox_new RENAME TO outbox;
CREATE INDEX outbox_farm_status_seq ON outbox (farm_id, status, seq);

DROP TABLE sync_state;
CREATE TABLE sync_state (
    farm_id         TEXT PRIMARY KEY,
    cursor          TEXT,
    inbox_cursor    TEXT,
    inbox_reset     INTEGER NOT NULL DEFAULT 0,
    inbox_complete  INTEGER NOT NULL DEFAULT 0,
    last_synced_at  TEXT,
    last_error      TEXT,
    blocked_by      TEXT
);

CREATE TABLE sync_inbox (
    seq         INTEGER PRIMARY KEY AUTOINCREMENT,
    farm_id     TEXT NOT NULL,
    table_name  TEXT NOT NULL,
    row_id      TEXT NOT NULL,
    row_json    TEXT
);
CREATE INDEX sync_inbox_farm ON sync_inbox (farm_id, seq);

CREATE TABLE base_rows (
    table_name  TEXT NOT NULL,
    row_id      TEXT NOT NULL,
    row_json    TEXT,
    PRIMARY KEY (table_name, row_id)
) WITHOUT ROWID;
"#;

/// Outbox of local mutations waiting to reach the server, and per-farm pull cursors.
const V1_SYNC_CORE: &str = r#"
CREATE TABLE outbox (
    seq          INTEGER PRIMARY KEY AUTOINCREMENT, -- local apply order; never a clock
    mutation_id  TEXT    NOT NULL UNIQUE,           -- UUIDv7, the server's idempotency key
    name         TEXT    NOT NULL,                  -- e.g. 'feeding.create'
    args_json    TEXT    NOT NULL,
    farm_id      TEXT    NOT NULL,
    created_at   TEXT    NOT NULL,                  -- display/audit only
    status       TEXT    NOT NULL DEFAULT 'pending'
                         CHECK (status IN ('pending', 'applied', 'rejected')),
    attempts     INTEGER NOT NULL DEFAULT 0,
    last_error   TEXT
);
CREATE INDEX outbox_farm_status_seq ON outbox (farm_id, status, seq);

CREATE TABLE sync_state (
    farm_id         TEXT    PRIMARY KEY,
    cursor          INTEGER NOT NULL DEFAULT 0,     -- server syncVersion already applied
    last_synced_at  TEXT,
    last_error      TEXT
);
"#;

/// Local mirrors of the server tables for P2 (farms, people, houses, flocks).
/// Table and column names are the Postgres ones from `prisma/schema.prisma`
/// (`@@map` / `@map`, otherwise the Prisma field name), so a pulled row copies
/// straight in. Money and JSON stay TEXT. No password or other secret columns.
/// User ids carry no foreign key: `users` is only partly synced.
const V2_FARM_CORE: &str = r#"
CREATE TABLE app_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE users (
    id            TEXT PRIMARY KEY,
    firstname     TEXT,
    surname       TEXT,
    email         TEXT,
    role          TEXT NOT NULL DEFAULT 'OWNER',
    name          TEXT,
    phone_number  TEXT,
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
);

CREATE TABLE farms (
    id                TEXT PRIMARY KEY,
    name              TEXT NOT NULL,
    location          TEXT,
    country           TEXT,
    capacity          INTEGER NOT NULL,
    "createdAt"       TEXT NOT NULL,
    "updatedAt"       TEXT NOT NULL,
    "userId"          TEXT NOT NULL DEFAULT 'user_placeholder',
    "subscriptionTier" TEXT NOT NULL DEFAULT 'BASIC',
    plan_type         TEXT NOT NULL DEFAULT 'TEAM'
);

CREATE TABLE farm_members (
    id                TEXT PRIMARY KEY,
    "farmId"          TEXT NOT NULL REFERENCES farms (id),
    "userId"          TEXT NOT NULL,
    role              TEXT NOT NULL DEFAULT 'WORKER',
    access_paused_at  TEXT,
    "createdAt"       TEXT NOT NULL,
    "updatedAt"       TEXT NOT NULL,
    UNIQUE ("farmId", "userId")
);

CREATE TABLE user_permissions (
    id                  TEXT PRIMARY KEY,
    user_id             TEXT NOT NULL,
    farm_id             TEXT NOT NULL REFERENCES farms (id) ON DELETE CASCADE,
    can_view_finance    INTEGER NOT NULL DEFAULT 0,
    can_edit_finance    INTEGER NOT NULL DEFAULT 0,
    can_view_inventory  INTEGER NOT NULL DEFAULT 0,
    can_edit_inventory  INTEGER NOT NULL DEFAULT 0,
    can_view_batches    INTEGER NOT NULL DEFAULT 0,
    can_edit_batches    INTEGER NOT NULL DEFAULT 0,
    can_view_sales      INTEGER NOT NULL DEFAULT 0,
    can_edit_sales      INTEGER NOT NULL DEFAULT 0,
    can_view_eggs       INTEGER NOT NULL DEFAULT 0,
    can_edit_eggs       INTEGER NOT NULL DEFAULT 0,
    can_view_feeding    INTEGER NOT NULL DEFAULT 0,
    can_edit_feeding    INTEGER NOT NULL DEFAULT 0,
    can_view_houses     INTEGER NOT NULL DEFAULT 0,
    can_edit_houses     INTEGER NOT NULL DEFAULT 0,
    can_view_mortality  INTEGER NOT NULL DEFAULT 0,
    can_edit_mortality  INTEGER NOT NULL DEFAULT 0,
    can_view_health     INTEGER NOT NULL DEFAULT 0,
    can_edit_health     INTEGER NOT NULL DEFAULT 0,
    can_view_customers  INTEGER NOT NULL DEFAULT 0,
    can_edit_customers  INTEGER NOT NULL DEFAULT 0,
    can_view_team       INTEGER NOT NULL DEFAULT 0,
    can_edit_team       INTEGER NOT NULL DEFAULT 0,
    UNIQUE (user_id, farm_id)
);

CREATE TABLE houses (
    id                    TEXT PRIMARY KEY,
    "farmId"              TEXT NOT NULL REFERENCES farms (id),
    name                  TEXT NOT NULL,
    capacity              INTEGER NOT NULL,
    "currentTemperature"  TEXT,
    "currentHumidity"     TEXT,
    "userId"              TEXT NOT NULL DEFAULT 'user_placeholder',
    "createdAt"           TEXT NOT NULL,
    "updatedAt"           TEXT NOT NULL,
    "isIsolation"         INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX houses_farm ON houses ("farmId");

CREATE TABLE batches (
    id                      TEXT PRIMARY KEY,
    status                  TEXT NOT NULL DEFAULT 'active',
    "arrivalDate"           TEXT NOT NULL,
    "breedType"             TEXT NOT NULL,
    "createdAt"             TEXT NOT NULL,
    "currentCount"          INTEGER NOT NULL,
    "houseId"               TEXT NOT NULL REFERENCES houses (id),
    "initialCount"          INTEGER NOT NULL,
    "updatedAt"             TEXT NOT NULL,
    "userId"                TEXT NOT NULL DEFAULT 'user_placeholder',
    "farmId"                TEXT NOT NULL DEFAULT 'farm_placeholder' REFERENCES farms (id),
    "batchName"             TEXT NOT NULL DEFAULT 'New Batch',
    carriage_inward         TEXT,
    "growthTargetOverride"  TEXT,
    growth_target           TEXT,
    "initialCostActual"     TEXT,
    "initialCostCarriage"   TEXT,
    "initialCostOther"      TEXT,
    initial_actual_cost     TEXT,
    initial_other_costs     TEXT,
    "isolationCount"        INTEGER NOT NULL DEFAULT 0,
    type                    TEXT NOT NULL DEFAULT 'POULTRY_BROILER',
    local_batch_id          INTEGER,
    is_deleted              INTEGER NOT NULL DEFAULT 0,
    deleted_at              TEXT
);
CREATE INDEX batches_farm_deleted ON batches ("farmId", is_deleted);
CREATE INDEX batches_house ON batches ("houseId");

CREATE TABLE delete_logs (
    id                TEXT PRIMARY KEY,
    user_id           TEXT NOT NULL,
    farm_id           TEXT NOT NULL,
    table_name        TEXT NOT NULL,
    deleted_data_csv  TEXT NOT NULL,
    deleted_at        TEXT NOT NULL,
    reason            TEXT
);
CREATE INDEX delete_logs_farm ON delete_logs (farm_id);
"#;

/// P3: deaths, sick birds and isolation rooms.
const V3_MORTALITY: &str = r#"
CREATE TABLE isolation_rooms (
    id           TEXT PRIMARY KEY,
    "farmId"     TEXT NOT NULL REFERENCES farms (id),
    name         TEXT NOT NULL,
    capacity     INTEGER NOT NULL,
    "userId"     TEXT NOT NULL DEFAULT 'user_placeholder',
    "createdAt"  TEXT NOT NULL,
    "updatedAt"  TEXT NOT NULL
);
CREATE INDEX isolation_rooms_farm ON isolation_rooms ("farmId");

CREATE TABLE mortality (
    id                 TEXT PRIMARY KEY,
    "batchId"          TEXT NOT NULL REFERENCES batches (id),
    count              INTEGER NOT NULL,
    reason             TEXT,
    "logDate"          TEXT NOT NULL,
    "userId"           TEXT NOT NULL DEFAULT 'user_placeholder',
    "createdAt"        TEXT NOT NULL,
    category           TEXT,
    "farmId"           TEXT NOT NULL DEFAULT 'farm_placeholder' REFERENCES farms (id),
    sub_category       TEXT,
    isolation_room_id  TEXT REFERENCES isolation_rooms (id),
    type               TEXT NOT NULL DEFAULT 'DEAD' CHECK (type IN ('SICK', 'DEAD')),
    is_deleted         INTEGER NOT NULL DEFAULT 0,
    deleted_at         TEXT
);
CREATE INDEX mortality_farm_type_date ON mortality ("farmId", type, "logDate");
CREATE INDEX mortality_batch_date ON mortality ("batchId", "logDate");
"#;

/// P3: farm settings, stock items, egg categories and egg collections.
/// Decimal columns are TEXT, like money.
const V4_EGGS: &str = r#"
CREATE TABLE farm_settings (
    id                          TEXT PRIMARY KEY,
    "farmId"                    TEXT NOT NULL UNIQUE REFERENCES farms (id) ON DELETE CASCADE,
    "eggRecordReminderTime"     TEXT DEFAULT '18:00',
    "feedRecordReminderTime"    TEXT DEFAULT '18:00',
    "createdAt"                 TEXT NOT NULL,
    "updatedAt"                 TEXT NOT NULL,
    currency                    TEXT NOT NULL DEFAULT 'GHS',
    growth_target_standard      INTEGER,
    "eggsPerCrate"              INTEGER NOT NULL DEFAULT 30,
    default_egg_unit            TEXT NOT NULL DEFAULT 'crate',
    allow_egg_unit_change       INTEGER NOT NULL DEFAULT 0,
    default_egg_sort_mode       TEXT NOT NULL DEFAULT 'unsorted',
    allow_egg_sort_mode_change  INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE egg_categories (
    id                 TEXT PRIMARY KEY,
    "farmId"           TEXT NOT NULL REFERENCES farms (id),
    name               TEXT NOT NULL,
    description        TEXT,
    "createdAt"        TEXT NOT NULL,
    "isStockInternal"  INTEGER NOT NULL DEFAULT 1,
    "sellingPrice"     TEXT NOT NULL DEFAULT '0',
    "unitSize"         INTEGER NOT NULL DEFAULT 30,
    "updatedAt"        TEXT NOT NULL
);
CREATE INDEX egg_categories_farm ON egg_categories ("farmId");

CREATE TABLE inventory (
    id               TEXT PRIMARY KEY,
    "itemName"       TEXT NOT NULL,
    "stockLevel"     TEXT NOT NULL,
    unit             TEXT NOT NULL,
    category         TEXT,
    "userId"         TEXT NOT NULL DEFAULT 'user_placeholder',
    "createdAt"      TEXT NOT NULL,
    "updatedAt"      TEXT NOT NULL,
    "farmId"         TEXT NOT NULL DEFAULT 'farm_placeholder' REFERENCES farms (id),
    "reorderLevel"   TEXT DEFAULT '500',
    "costPerUnit"    TEXT,
    "usageType"      TEXT,
    "eggCategoryId"  TEXT REFERENCES egg_categories (id),
    "supplierId"     TEXT,
    is_deleted       INTEGER NOT NULL DEFAULT 0,
    deleted_at       TEXT
);
CREATE INDEX inventory_farm_deleted ON inventory ("farmId", is_deleted);
CREATE INDEX inventory_egg_category ON inventory ("eggCategoryId");

CREATE TABLE egg_production (
    id                 TEXT PRIMARY KEY,
    "batchId"          TEXT NOT NULL REFERENCES batches (id),
    "eggsCollected"    INTEGER NOT NULL,
    "logDate"          TEXT NOT NULL,
    "userId"           TEXT NOT NULL DEFAULT 'user_placeholder',
    "createdAt"        TEXT NOT NULL,
    "farmId"           TEXT NOT NULL DEFAULT 'farm_placeholder' REFERENCES farms (id),
    "categoryId"       TEXT REFERENCES egg_categories (id),
    "cratesCollected"  TEXT,
    "eggsRemaining"    INTEGER NOT NULL DEFAULT 0,
    "qualityGrade"     TEXT,
    "unusableCount"    INTEGER NOT NULL DEFAULT 0,
    "isSorted"         INTEGER NOT NULL DEFAULT 0,
    "largeCount"       INTEGER NOT NULL DEFAULT 0,
    "mediumCount"      INTEGER NOT NULL DEFAULT 0,
    "smallCount"       INTEGER NOT NULL DEFAULT 0,
    is_deleted         INTEGER NOT NULL DEFAULT 0,
    deleted_at         TEXT
);
CREATE INDEX egg_production_batch_date ON egg_production ("batchId", "logDate");
CREATE INDEX egg_production_farm_deleted ON egg_production ("farmId", is_deleted);
"#;

/// P3: feed mixes, feeding logs and weighings (weighings feed the FCR card).
const V5_FEED: &str = r#"
CREATE TABLE feed_formulations (
    id                 TEXT PRIMARY KEY,
    "farmId"           TEXT NOT NULL REFERENCES farms (id),
    name               TEXT NOT NULL,
    notes              TEXT,
    "createdAt"        TEXT NOT NULL,
    "updatedAt"        TEXT NOT NULL,
    "targetLivestock"  TEXT,
    type               TEXT NOT NULL,
    "stockLevel"       TEXT NOT NULL DEFAULT '0'
);
CREATE INDEX feed_formulations_farm ON feed_formulations ("farmId");

CREATE TABLE feed_formulation_ingredients (
    id               TEXT PRIMARY KEY,
    "formulationId"  TEXT NOT NULL REFERENCES feed_formulations (id),
    "inventoryId"    TEXT NOT NULL REFERENCES inventory (id),
    quantity         TEXT NOT NULL,
    unit             TEXT NOT NULL
);
CREATE INDEX feed_formulation_ingredients_formulation ON feed_formulation_ingredients ("formulationId");

CREATE TABLE daily_feeding_logs (
    id               TEXT PRIMARY KEY,
    batch_id         TEXT REFERENCES batches (id),
    feed_type_id     TEXT REFERENCES inventory (id),
    amount_consumed  TEXT NOT NULL,
    log_date         TEXT NOT NULL,
    user_id          TEXT,
    "farmId"         TEXT NOT NULL DEFAULT 'farm_placeholder' REFERENCES farms (id),
    formulation_id   TEXT REFERENCES feed_formulations (id),
    is_deleted       INTEGER NOT NULL DEFAULT 0,
    deleted_at       TEXT
);
CREATE INDEX daily_feeding_logs_farm_deleted ON daily_feeding_logs ("farmId", is_deleted, log_date);
CREATE INDEX daily_feeding_logs_batch ON daily_feeding_logs (batch_id);

CREATE TABLE weight_records (
    id               TEXT PRIMARY KEY,
    "batchId"        TEXT NOT NULL REFERENCES batches (id),
    "averageWeight"  TEXT NOT NULL,
    "logDate"        TEXT NOT NULL,
    "userId"         TEXT NOT NULL DEFAULT 'user_placeholder',
    "farmId"         TEXT NOT NULL DEFAULT 'farm_placeholder' REFERENCES farms (id),
    "createdAt"      TEXT NOT NULL
);
CREATE INDEX weight_records_batch_date ON weight_records ("batchId", "logDate");
"#;

/// P3: vaccination and medication schedules.
const V6_HEALTH: &str = r#"
CREATE TABLE vaccination_schedules (
    id               TEXT PRIMARY KEY,
    "batchId"        TEXT NOT NULL REFERENCES batches (id),
    "vaccineName"    TEXT NOT NULL,
    "scheduledDate"  TEXT NOT NULL,
    status           TEXT NOT NULL DEFAULT 'PENDING',
    notes            TEXT,
    quantity         TEXT,
    "usageType"      TEXT,
    unit             TEXT,
    "farmId"         TEXT NOT NULL DEFAULT 'farm_placeholder' REFERENCES farms (id)
);
CREATE INDEX vaccination_schedules_batch ON vaccination_schedules ("batchId");
CREATE INDEX vaccination_schedules_farm ON vaccination_schedules ("farmId", "scheduledDate");

CREATE TABLE medication_schedules (
    id               TEXT PRIMARY KEY,
    "batchId"        TEXT NOT NULL REFERENCES batches (id),
    "medicationName" TEXT NOT NULL,
    "scheduledDate"  TEXT NOT NULL,
    status           TEXT NOT NULL DEFAULT 'PENDING',
    notes            TEXT,
    quantity         TEXT,
    "usageType"      TEXT,
    unit             TEXT,
    "farmId"         TEXT NOT NULL DEFAULT 'farm_placeholder' REFERENCES farms (id)
);
CREATE INDEX medication_schedules_batch ON medication_schedules ("batchId");
CREATE INDEX medication_schedules_farm ON medication_schedules ("farmId", "scheduledDate");
"#;

/// P4: who the farm buys from and sells to, its orders and its expenses.
/// Customer totals read orders and supplier statements read expenses, so the
/// tables arrive together. `orders.invoice_number` comes from a Postgres
/// sequence, so it stays NULL here until the server assigns one.
const V7_COMMERCE: &str = r#"
CREATE TABLE customers (
    id              TEXT PRIMARY KEY,
    "farmId"        TEXT NOT NULL REFERENCES farms (id),
    name            TEXT NOT NULL,
    phone           TEXT,
    email           TEXT,
    address         TEXT,
    "createdAt"     TEXT NOT NULL,
    "updatedAt"     TEXT NOT NULL,
    "balanceOwed"   TEXT NOT NULL DEFAULT '0'
);
CREATE INDEX customers_farm ON customers ("farmId");

CREATE TABLE suppliers (
    id              TEXT PRIMARY KEY,
    "farmId"        TEXT NOT NULL REFERENCES farms (id),
    name            TEXT NOT NULL,
    phone           TEXT,
    email           TEXT,
    address         TEXT,
    "createdAt"     TEXT NOT NULL,
    "updatedAt"     TEXT NOT NULL,
    "balanceOwed"   TEXT NOT NULL DEFAULT '0'
);
CREATE INDEX suppliers_farm ON suppliers ("farmId");

CREATE TABLE orders (
    id                    TEXT PRIMARY KEY,
    "farmId"              TEXT NOT NULL REFERENCES farms (id),
    "customerId"          TEXT REFERENCES customers (id),
    invoice_number        INTEGER UNIQUE,
    subtotal_amount       TEXT NOT NULL DEFAULT '0',
    tax_amount            TEXT NOT NULL DEFAULT '0',
    "totalAmount"         TEXT NOT NULL,
    currency              TEXT NOT NULL DEFAULT 'USD',
    status                TEXT NOT NULL DEFAULT 'PENDING',
    "discountAmount"      TEXT NOT NULL DEFAULT '0',
    payment_method        TEXT,
    payment_reference     TEXT,
    payment_account_name  TEXT,
    cash_received         TEXT NOT NULL DEFAULT '0',
    created_at            TEXT NOT NULL,
    order_date            TEXT NOT NULL,
    paid_at               TEXT,
    updated_at            TEXT NOT NULL,
    user_id               TEXT NOT NULL DEFAULT 'user_placeholder',
    is_deleted            INTEGER NOT NULL DEFAULT 0,
    deleted_at            TEXT
);
CREATE INDEX orders_customer ON orders ("customerId");
CREATE INDEX orders_farm_deleted ON orders ("farmId", is_deleted);
CREATE INDEX orders_date_status ON orders (order_date, status);

CREATE TABLE order_items (
    id                    TEXT PRIMARY KEY,
    "orderId"             TEXT NOT NULL REFERENCES orders (id),
    description           TEXT NOT NULL,
    quantity              INTEGER NOT NULL,
    "unitPrice"           TEXT NOT NULL,
    "totalPrice"          TEXT NOT NULL,
    "inventoryId"         TEXT REFERENCES inventory (id),
    "livestockId"         TEXT REFERENCES batches (id),
    egg_allocation_mode   TEXT,
    egg_batch_id          TEXT,
    line_discount_amount  TEXT NOT NULL DEFAULT '0',
    line_discount_type    TEXT NOT NULL DEFAULT 'flat'
);
CREATE INDEX order_items_order ON order_items ("orderId");
CREATE INDEX order_items_inventory ON order_items ("inventoryId");
CREATE INDEX order_items_livestock ON order_items ("livestockId");

CREATE TABLE expenses (
    id              TEXT PRIMARY KEY,
    "farmId"        TEXT NOT NULL REFERENCES farms (id),
    user_id         TEXT NOT NULL,
    amount          TEXT NOT NULL,
    category        TEXT NOT NULL CHECK (category IN ('FEED', 'MEDICATION', 'EQUIPMENT', 'UTILITIES',
                        'SALARY', 'MAINTENANCE', 'OTHER', 'LIVESTOCK_PURCHASE', 'TRANSPORT')),
    description     TEXT,
    expense_date    TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    batch_id        TEXT REFERENCES batches (id),
    "supplierId"    TEXT REFERENCES suppliers (id),
    is_deleted      INTEGER NOT NULL DEFAULT 0,
    deleted_at      TEXT
);
CREATE INDEX expenses_farm_deleted ON expenses ("farmId", is_deleted);
CREATE INDEX expenses_date_category ON expenses (expense_date, category);
CREATE INDEX expenses_supplier ON expenses ("supplierId");
CREATE INDEX expenses_batch ON expenses (batch_id);

CREATE TABLE expense_allocations (
    id                     TEXT PRIMARY KEY,
    expense_id             TEXT NOT NULL REFERENCES expenses (id) ON DELETE CASCADE,
    batch_id               TEXT NOT NULL REFERENCES batches (id) ON DELETE CASCADE,
    farm_id                TEXT NOT NULL REFERENCES farms (id) ON DELETE CASCADE,
    allocated_amount       TEXT NOT NULL,
    allocation_percentage  TEXT,
    created_at             TEXT NOT NULL,
    UNIQUE (expense_id, batch_id)
);
CREATE INDEX expense_allocations_batch ON expense_allocations (batch_id);
CREATE INDEX expense_allocations_farm ON expense_allocations (farm_id);
"#;

/// P4: the Finance hub's ledger and the audit notes its actions leave.
const V8_LEDGER: &str = r#"
CREATE TABLE financial_transactions (
    id                  TEXT PRIMARY KEY,
    farm_id             TEXT NOT NULL REFERENCES farms (id) ON DELETE CASCADE,
    user_id             TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    order_id            TEXT UNIQUE REFERENCES orders (id),
    customer_id         TEXT REFERENCES customers (id),
    type                TEXT NOT NULL,
    category            TEXT NOT NULL,
    amount              TEXT NOT NULL,
    deposit_amount      TEXT NOT NULL DEFAULT '0',
    outstanding_credit  TEXT NOT NULL DEFAULT '0',
    payment_status      TEXT NOT NULL,
    payment_method      TEXT NOT NULL,
    reference_num       TEXT,
    transaction_date    TEXT NOT NULL,
    description         TEXT,
    is_deleted          INTEGER NOT NULL DEFAULT 0,
    deleted_at          TEXT,
    settled_at          TEXT,
    created_at          TEXT NOT NULL,
    updated_at          TEXT NOT NULL
);
CREATE INDEX financial_transactions_farm_type_date ON financial_transactions (farm_id, type, transaction_date);
CREATE INDEX financial_transactions_customer ON financial_transactions (customer_id);

CREATE TABLE audit_logs (
    id              TEXT PRIMARY KEY,
    table_name      TEXT NOT NULL,
    record_id       TEXT NOT NULL,
    attribute_name  TEXT NOT NULL,
    old_value       TEXT,
    new_value       TEXT,
    reason          TEXT,
    user_id         TEXT NOT NULL REFERENCES users (id),
    farm_id         TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    action_type     TEXT,
    description     TEXT,
    metadata        TEXT
);
CREATE INDEX audit_logs_farm ON audit_logs (farm_id, created_at);
CREATE INDEX audit_logs_user ON audit_logs (user_id);
"#;

/// P6: the middle name on the profile page.
const V10_PROFILE: &str = "ALTER TABLE users ADD COLUMN middle_name TEXT;";

/// P4: the farm's sales settings, and which flocks' eggs each sale took.
const V9_SALES: &str = r#"
CREATE TABLE sales_settings (
    id                      TEXT PRIMARY KEY,
    farm_id                 TEXT NOT NULL UNIQUE REFERENCES farms (id) ON DELETE CASCADE,
    allow_batch_override    INTEGER NOT NULL DEFAULT 0,
    allow_worker_discounts  INTEGER NOT NULL DEFAULT 0,
    default_discount_type   TEXT NOT NULL DEFAULT 'item',
    created_at              TEXT NOT NULL,
    updated_at              TEXT NOT NULL
);

CREATE TABLE order_item_batch_allocations (
    id              TEXT PRIMARY KEY,
    order_item_id   TEXT NOT NULL REFERENCES order_items (id) ON DELETE CASCADE,
    batch_id        TEXT NOT NULL REFERENCES batches (id),
    farm_id         TEXT NOT NULL REFERENCES farms (id),
    eggs_used       INTEGER NOT NULL,
    revenue_amount  TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);
CREATE INDEX order_item_batch_allocations_item ON order_item_batch_allocations (order_item_id);
CREATE INDEX order_item_batch_allocations_batch ON order_item_batch_allocations (batch_id, farm_id);
"#;

//! The dashboard, analytics and reports pages against a real SQLite database.

use pl_domain::access::{AuthContext, Permissions};
use pl_domain::eggs::{EggCounts, EggCreateArgs, EggDeleteArgs};
use pl_domain::feed::{FeedingCreateArgs, InventoryCreateArgs};
use pl_domain::finance::LedgerCreateArgs;
use pl_domain::flock::FlockCreateArgs;
use pl_domain::health::{ScheduleEntry, ScheduleKind, SchedulesCreateArgs};
use pl_domain::house::HouseArgs;
use pl_domain::livestock::LivestockType;
use pl_domain::money::Quantity;
use pl_domain::mortality::{HealthEventArgs, HealthEventType};
use pl_domain::partner::PartnerCreateArgs;
use pl_domain::performance::PriorityKind;
use pl_domain::weight::WeightLogArgs;
use pl_domain::{Money, Mutation, Role};
use pl_store::analytics::{batch_reports, egg_stats, feed_stats};
use pl_store::dashboard::dashboard;
use pl_store::reports::farm_report;
use pl_store::{context, profile, Store};

const AT: &str = "2026-12-22T09:00:00.000Z";
/// A Tuesday, before the 18:00 reminders.
const NOW: &str = "2026-12-22T12:00:00.000Z";
const EVENING: &str = "2026-12-22T18:30:00.000Z";

fn q(s: &str) -> Quantity {
    Quantity::from_db_text(s).unwrap()
}

fn flock(
    id: &str,
    name: &str,
    kind: LivestockType,
    breed: &str,
    count: i64,
    day: &str,
) -> Mutation {
    Mutation::FlockCreate(FlockCreateArgs {
        id: id.into(),
        house_id: "h1".into(),
        batch_name: name.into(),
        kind,
        breed_type: breed.into(),
        initial_count: count,
        arrival_date: day.into(),
        at: AT.into(),
    })
}

fn stock(id: &str, name: &str, level: &str) -> Mutation {
    Mutation::InventoryCreate(InventoryCreateArgs {
        id: id.into(),
        item_name: name.into(),
        stock_level: q(level),
        unit: "bags".into(),
        category: Some("FEED".into()),
        at: AT.into(),
        ..Default::default()
    })
}

fn feed(id: &str, batch: &str, item: &str, bags: &str, day: &str) -> Mutation {
    Mutation::FeedingCreate(FeedingCreateArgs {
        id: id.into(),
        batch_id: batch.into(),
        feed_type_id: Some(item.into()),
        formulation_id: None,
        amount_consumed: q(bags),
        log_date: day.into(),
        at: AT.into(),
    })
}

fn eggs(id: &str, n: i64, cracked: i64, day: &str) -> Mutation {
    Mutation::EggCreate(EggCreateArgs {
        id: id.into(),
        batch_id: "layers".into(),
        counts: EggCounts {
            eggs_collected: n,
            unusable_count: cracked,
            quality_grade: None,
            is_sorted: false,
            small_count: 0,
            medium_count: 0,
            large_count: 0,
            log_date: day.into(),
        },
        new_category_id: "cat".into(),
        new_inventory_id: "eggs".into(),
        at: AT.into(),
    })
}

fn weigh(id: &str, kg: &str, day: &str) -> Mutation {
    Mutation::WeightLog(WeightLogArgs {
        id: id.into(),
        batch_id: "broilers".into(),
        average_weight: q(kg),
        log_date: day.into(),
        at: AT.into(),
    })
}

fn lost(id: &str, batch: &str, n: i64, day: &str, kind: HealthEventType) -> Mutation {
    Mutation::HealthEventLog(HealthEventArgs {
        id: id.into(),
        batch_id: batch.into(),
        kind,
        count: n,
        isolation_room_id: None,
        category: "Unknown".into(),
        sub_category: "Unknown cause yet".into(),
        reason: String::new(),
        log_date: Some(day.into()),
        at: AT.into(),
    })
}

fn ledger(id: &str, kind: &str, category: &str, amount: &str, day: &str) -> Mutation {
    Mutation::LedgerCreate(LedgerCreateArgs {
        id: id.into(),
        kind: kind.into(),
        category: category.into(),
        amount: Money::from_db_text(amount).unwrap(),
        payment_status: "PAID".into(),
        payment_method: "CASH".into(),
        reference_num: None,
        transaction_date: Some(format!("{day}T10:00")),
        description: None,
        allocation_mode: None,
        allocations: Vec::new(),
        currency: "GHS".into(),
        audit_id: format!("{id}-a"),
        at: AT.into(),
    })
}

fn partner(id: &str, name: &str, owed: &str) -> PartnerCreateArgs {
    PartnerCreateArgs {
        id: id.into(),
        name: name.into(),
        phone: "0241234567".into(),
        email: String::new(),
        address: String::new(),
        balance_owed: Money::from_db_text(owed).unwrap(),
        at: AT.into(),
    }
}

fn empty() -> (Store, AuthContext) {
    let mut store = Store::open_in_memory().unwrap();
    let p = profile::ensure(store.conn_mut()).unwrap();
    let ctx = context::load(store.conn(), &p.user_id, &p.farm_id).unwrap();
    (store, ctx)
}

fn setup() -> (Store, AuthContext) {
    let (mut store, ctx) = empty();
    let schedule = |id: &str, kind, name: &str, day: &str| ScheduleEntry {
        id: id.into(),
        kind,
        batch_id: "layers".into(),
        name: name.into(),
        is_new_item: false,
        new_inventory_id: format!("{id}-i"),
        scheduled_date: day.into(),
        status: "PENDING".into(),
        usage_type: "ONE_TIME".into(),
        quantity: None,
        unit: None,
        notes: None,
    };
    for m in [
        Mutation::HouseCreate(HouseArgs {
            id: "h1".into(),
            name: "House 1".into(),
            capacity: 5000,
            at: AT.into(),
        }),
        flock(
            "layers",
            "Layers A",
            LivestockType::PoultryLayer,
            "isa_brown",
            200,
            "2026-06-01",
        ),
        flock(
            "broilers",
            "Broilers Dec",
            LivestockType::PoultryBroiler,
            "ross_308",
            100,
            "2026-12-01",
        ),
        stock("mash", "Layer mash", "600"),
        stock("grower", "Grower", "20"),
        feed("f1", "layers", "mash", "30", "2026-12-15"),
        feed("f2", "layers", "mash", "40", "2026-12-20"),
        feed("f3", "broilers", "grower", "14", "2026-12-21"),
        eggs("e1", 90, 0, "2026-12-15"),
        eggs("e2", 60, 5, "2026-12-20"),
        eggs("e3", 30, 0, "2026-12-22"),
        weigh("w1", "0.5", "2026-12-14"),
        weigh("w2", "0.6", "2026-12-22"),
        lost("d1", "layers", 4, "2026-12-10", HealthEventType::Dead),
        lost("d2", "broilers", 2, "2026-12-22", HealthEventType::Dead),
        lost("s1", "broilers", 3, "2026-12-22", HealthEventType::Sick),
        Mutation::SupplierCreate(partner("s1", "Agro Ltd", "1234.50")),
        Mutation::SupplierCreate(partner("s2", "Vet Shop", "100")),
        Mutation::CustomerCreate(partner("c1", "Ama", "65.5")),
        ledger("t1", "REVENUE", "EGG_SALE", "500", "2026-12-20"),
        ledger("t2", "EXPENSE", "FEED", "120.25", "2026-12-21"),
        ledger("t3", "EXPENSE", "FEED", "10", "2026-11-01"),
        Mutation::HealthSchedulesCreate(SchedulesCreateArgs {
            entries: vec![
                schedule("v1", ScheduleKind::Vaccination, "Gumboro", "2026-12-24"),
                schedule("v2", ScheduleKind::Vaccination, "Lasota", "2027-01-20"),
                schedule("m1", ScheduleKind::Medication, "Vitamins", "2027-03-01"),
            ],
            at: AT.into(),
        }),
    ] {
        store.run_mutation(&ctx, m).unwrap();
    }
    (store, ctx)
}

#[test]
fn dashboard_counts_the_farm() {
    let (store, ctx) = setup();
    let d = dashboard(store.conn(), &ctx, NOW).unwrap();
    let now: i64 = store
        .conn()
        .query_row(r#"SELECT SUM("currentCount") FROM batches"#, [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(d.total_birds, now);
    assert_eq!((d.overall_dead, d.today_dead), (6, 2));
    assert_eq!(d.mortality_rate, 2.0);
    // Every egg laid counts, the broken ones too.
    assert_eq!(d.today_eggs, 30);
    let week: Vec<(&str, i64)> = d
        .egg_week
        .iter()
        .map(|e| (e.date.as_str(), e.count))
        .collect();
    assert_eq!(week.len(), 7);
    assert_eq!(week[0], ("2026-12-16", 0));
    assert_eq!(week[4], ("2026-12-20", 65));
    assert_eq!(week[6], ("2026-12-22", 30));
    // f1 is older than 7 days.
    assert_eq!(d.feed_week, 54.0);

    let units: Vec<_> = d
        .active_units
        .iter()
        .map(|u| (u.batch_name.as_str(), u.age_label.as_str(), u.progress))
        .collect();
    assert_eq!(units[0], ("Layers A", "Day 204", 204.0 / 700.0 * 100.0));
    assert_eq!(units[1], ("Broilers Dec", "Day 21", 50.0));
    assert!(!d.is_premium);
}

#[test]
fn dashboard_warns_about_schedules_stock_and_missing_logs() {
    let (store, ctx) = setup();
    let titles = |now: &str| -> Vec<String> {
        dashboard(store.conn(), &ctx, now)
            .unwrap()
            .alerts
            .into_iter()
            .map(|a| a.message)
            .collect()
    };
    let due = ["Gumboro for Layers A", "Vitamins for Layers A"];
    assert_eq!(titles(NOW), due);
    // Eggs were logged today, feed was not.
    let evening = titles(EVENING);
    assert_eq!(evening[..2], due);
    assert_eq!(
        evening[2..],
        ["No feeding record logged today (reminder: 18:00)"]
    );
    // 600 − 70 bags of mash is above the default level of 500; 6 of grower is not.
    let low = dashboard(store.conn(), &ctx, NOW).unwrap().low_feed_items;
    assert_eq!(low.len(), 1);
    assert_eq!((low[0].name.as_str(), low[0].stock_level), ("Grower", 6.0));
}

#[test]
fn revenue_is_compared_with_the_week_before() {
    let (store, ctx) = setup();
    let trend = || {
        dashboard(store.conn(), &ctx, NOW)
            .unwrap()
            .executive
            .unwrap()
            .profit_trend
    };
    let order = |id: &str, amount: &str, day: &str| {
        store
            .conn()
            .execute(
                r#"INSERT INTO orders (id, "farmId", "totalAmount", created_at, order_date, updated_at)
                   VALUES (?1, ?2, ?3, ?4, ?4, ?4)"#,
                [id, &ctx.farm_id, amount, &format!("{day}T10:00:00.000Z")],
            )
            .unwrap();
    };
    order("now", "150", "2026-12-16");
    assert_eq!(trend(), 100.0);
    // The 7 days before this week are the 9th to the 15th; the 8th is too old.
    order("before", "60", "2026-12-15");
    order("before2", "40", "2026-12-09");
    order("old", "900", "2026-12-08");
    assert_eq!(trend(), 50.0);
}

#[test]
fn the_owner_gets_the_summary() {
    let (store, ctx) = setup();
    let d = dashboard(store.conn(), &ctx, NOW).unwrap();
    let e = d.executive.unwrap();
    assert_eq!(
        (e.supplier_debt, e.customer_debt, e.total_debt),
        (1334.5, 65.5, 1400.0)
    );
    // Layers: 70 bags for 185 eggs. Broilers gained 0.1 kg each.
    let birds: i64 = store
        .conn()
        .query_row(
            r#"SELECT "currentCount" FROM batches WHERE id = 'broilers'"#,
            [],
            |r| r.get(0),
        )
        .unwrap();
    let broilers = (14.0 / (birds as f64 * 0.1) * 100.0).round() / 100.0;
    assert_eq!(
        e.global_fcr,
        ((0.38 + broilers) / 2.0 * 100.0).round() / 100.0
    );
    let details: Vec<_> = e
        .priorities
        .iter()
        .map(|p| (p.kind, p.detail.as_str()))
        .collect();
    assert_eq!(
        details[0],
        (
            PriorityKind::Finance,
            "Debt to Agro Ltd — 1234.50 outstanding"
        )
    );
    // 14 bags in 7 days is 2 a day, so 6 bags last 72 hours: not short.
    assert!(details.iter().all(|d| d.0 != PriorityKind::Stock));
    assert_eq!(e.revenue.len(), 7);
    let summary = d.summary.unwrap();
    assert_eq!(summary.eggs, 185);
}

#[test]
fn money_stays_hidden_without_finance_access() {
    let (store, ctx) = setup();
    let worker = AuthContext {
        role: Role::Worker,
        is_farm_owner: false,
        membership_role: Some(Role::Worker),
        permissions: Permissions::default(),
        ..ctx.clone()
    };
    let d = dashboard(store.conn(), &worker, NOW).unwrap();
    assert!(d.summary.is_none() && d.executive.is_none() && d.recent_orders.is_empty());
    let r = batch_reports(store.conn(), &ctx.farm_id, NOW, false).unwrap();
    assert!(r.batches.iter().all(|b| b.total_expenses == 0.0));
}

#[test]
fn flock_reports_compare_feed_eggs_and_deaths() {
    let (store, ctx) = setup();
    let r = batch_reports(store.conn(), &ctx.farm_id, NOW, true).unwrap();
    // By name; the first active one is chosen.
    assert_eq!(r.batches[0].name, "Broilers Dec");
    assert_eq!(r.selected_batch_id.as_deref(), Some("broilers"));
    let layers = &r.batches[1];
    assert_eq!(
        (layers.total_feed, layers.total_eggs, layers.total_dead),
        (70.0, 185, 4)
    );
    assert_eq!((layers.fcr, layers.mortality_rate), (0.38, 2.0));
    let weeks: Vec<_> = layers
        .fcr_trend
        .iter()
        .map(|w| (w.label.as_str(), w.feed, w.output, w.fcr))
        .collect();
    assert_eq!(
        weeks,
        [("Dec 14", 70.0, 155.0, 0.45), ("Dec 21", 0.0, 30.0, 0.0)]
    );
}

#[test]
fn egg_and_feed_analytics_leave_out_deleted_rows() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(
            &ctx,
            Mutation::EggDelete(EggDeleteArgs {
                id: "e1".into(),
                reason: "Entered twice".into(),
                delete_log_id: "log".into(),
                at: AT.into(),
            }),
        )
        .unwrap();
    let e = egg_stats(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!((e.total_eggs, e.collections), (95, 2));
    assert_eq!((e.recent[1].quantity, e.recent[1].cracked), (65, 5));

    let f = feed_stats(store.conn(), &ctx.farm_id).unwrap();
    let items: Vec<_> = f
        .items
        .iter()
        .map(|i| {
            (
                i.item_name.as_str(),
                i.stock_level.as_str(),
                i.is_low,
                i.percent,
            )
        })
        .collect();
    assert_eq!(
        items,
        [
            ("Layer mash", "530", false, 100.0),
            ("Grower", "6", true, 1.2)
        ]
    );
    assert_eq!(f.recent[0].item_name, "Grower");
    assert_eq!(f.recent[0].amount_consumed, "14");
}

#[test]
fn farm_report_adds_up_the_ledger_for_the_period() {
    let (store, ctx) = setup();
    let r = farm_report(
        store.conn(),
        &ctx.farm_id,
        "2026-12-20T00:00:00.000Z",
        "2026-12-22T00:00:00.000Z",
    )
    .unwrap();
    assert_eq!(
        (
            r.kpis.total_revenue,
            r.kpis.total_expense,
            r.kpis.net_income
        ),
        (500.0, 120.25, 379.75)
    );
    assert_eq!(
        (r.kpis.total_feed_consumed, r.kpis.total_eggs_collected),
        (54.0, 95)
    );
    // Sick birds count too, as on the web.
    assert_eq!(r.kpis.total_mortality, 5);
    let days: Vec<_> = r
        .daily_trends
        .iter()
        .map(|d| (d.date.as_str(), d.revenue, d.expense))
        .collect();
    assert_eq!(
        days,
        [
            ("2026-12-20", 500.0, 0.0),
            ("2026-12-21", 0.0, 120.25),
            ("2026-12-22", 0.0, 0.0)
        ]
    );
    assert_eq!(r.expense_by_category.len(), 1);
    assert_eq!(r.expense_by_category[0].category, "FEED");
    assert_eq!(r.financials.len(), 2);
    assert_eq!(r.batches.len(), 2);
    // The ledger entries left audit notes at the time of saving.
    assert_eq!(r.audit_timeline.len(), 3);
    assert_eq!(r.audit_timeline[0].user_name, "Local user");
}

#[test]
fn an_empty_farm_has_empty_pages() {
    let (store, ctx) = empty();
    let d = dashboard(store.conn(), &ctx, NOW).unwrap();
    assert!(d.active_units.is_empty() && d.alerts.is_empty());
    assert_eq!(
        (d.total_birds, d.mortality_rate, d.egg_stock),
        (0, 0.0, 0.0)
    );
    let e = d.executive.unwrap();
    assert_eq!(e.profit_trend, 0.0);
    assert!(e.total_profit.is_sign_positive() && e.total_debt.is_sign_positive());
    let r = batch_reports(store.conn(), &ctx.farm_id, NOW, true).unwrap();
    assert!(r.batches.is_empty() && r.selected_batch_id.is_none());
    let r = farm_report(store.conn(), &ctx.farm_id, NOW, NOW).unwrap();
    assert_eq!(r.kpis.average_fcr, 1.65);
    // Rust adds up nothing to -0.0, which would show as "-0 bags".
    let summary = d.summary.unwrap();
    for zero in [
        d.feed_week,
        summary.revenue,
        summary.expenses,
        r.kpis.total_feed_consumed,
    ] {
        assert!(zero.is_sign_positive());
    }
}

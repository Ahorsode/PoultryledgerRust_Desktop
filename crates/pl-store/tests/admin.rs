//! Settings, trash, audit log, profile, team, alerts and the data export
//! against a real SQLite database.

use pl_domain::access::{AuthContext, Permissions};
use pl_domain::alerts::AlertKind;
use pl_domain::eggs::{EggCounts, EggCreateArgs, EggDeleteArgs};
use pl_domain::feed::{FeedingCreateArgs, FeedingDeleteArgs, InventoryCreateArgs};
use pl_domain::flock::{FlockCreateArgs, FlockDeleteArgs, FlockRestoreArgs};
use pl_domain::house::HouseArgs;
use pl_domain::inventory::InventoryDeleteArgs;
use pl_domain::livestock::LivestockType;
use pl_domain::money::Quantity;
use pl_domain::sale::DiscountType;
use pl_domain::settings::*;
use pl_domain::{Mutation, Role};
use pl_store::admin::{self, TrashKind};
use pl_store::sales::sales_page;
use pl_store::views::egg_settings;
use pl_store::{context, profile, Store};

const AT: &str = "2026-12-22T09:00:00.000Z";
const NOON: &str = "2026-12-22T12:00:00.000Z";
const EVENING: &str = "2026-12-22T18:30:00.000Z";

fn q(s: &str) -> Quantity {
    Quantity::from_db_text(s).unwrap()
}

fn setup() -> (Store, AuthContext) {
    let mut store = Store::open_in_memory().unwrap();
    let p = profile::ensure(store.conn_mut()).unwrap();
    let ctx = context::load(store.conn(), &p.user_id, &p.farm_id).unwrap();
    for m in [
        Mutation::HouseCreate(HouseArgs {
            id: "h1".into(),
            name: "House 1".into(),
            capacity: 5000,
            at: AT.into(),
        }),
        Mutation::FlockCreate(FlockCreateArgs {
            id: "b1".into(),
            house_id: "h1".into(),
            batch_name: "Layers A".into(),
            kind: LivestockType::PoultryLayer,
            breed_type: "isa_brown".into(),
            initial_count: 100,
            arrival_date: "2026-06-01".into(),
            at: AT.into(),
        }),
        Mutation::InventoryCreate(InventoryCreateArgs {
            id: "mash".into(),
            item_name: "Layer mash".into(),
            stock_level: q("600"),
            unit: "bags".into(),
            category: Some("FEED".into()),
            at: AT.into(),
            ..Default::default()
        }),
        Mutation::EggCreate(EggCreateArgs {
            id: "e1".into(),
            batch_id: "b1".into(),
            counts: EggCounts {
                eggs_collected: 60,
                unusable_count: 2,
                quality_grade: None,
                is_sorted: false,
                small_count: 0,
                medium_count: 0,
                large_count: 0,
                log_date: "2026-12-20".into(),
            },
            new_category_id: "cat".into(),
            new_inventory_id: "eggs".into(),
            at: AT.into(),
        }),
        Mutation::FeedingCreate(FeedingCreateArgs {
            id: "f1".into(),
            batch_id: "b1".into(),
            feed_type_id: Some("mash".into()),
            formulation_id: None,
            amount_consumed: q("2.5"),
            log_date: "2026-12-20".into(),
            at: AT.into(),
        }),
    ] {
        store.run_mutation(&ctx, m).unwrap();
    }
    (store, ctx)
}

fn as_role(ctx: &AuthContext, role: Role) -> AuthContext {
    AuthContext {
        role,
        is_farm_owner: false,
        membership_role: Some(role),
        permissions: Permissions::default(),
        ..ctx.clone()
    }
}

fn restore(id: &str) -> RestoreArgs {
    RestoreArgs {
        id: id.into(),
        at: AT.into(),
    }
}

fn delete_everything(store: &mut Store, ctx: &AuthContext) {
    let (reason, at) = ("Entered twice".to_string(), AT.to_string());
    for m in [
        Mutation::EggDelete(EggDeleteArgs {
            id: "e1".into(),
            reason: reason.clone(),
            delete_log_id: "d1".into(),
            at: at.clone(),
        }),
        Mutation::FeedingDelete(FeedingDeleteArgs {
            id: "f1".into(),
            reason: reason.clone(),
            delete_log_id: "d2".into(),
            at: at.clone(),
        }),
        Mutation::InventoryDelete(InventoryDeleteArgs {
            id: "mash".into(),
            reason: reason.clone(),
            delete_log_id: "d3".into(),
            at: at.clone(),
        }),
        Mutation::FlockDelete(FlockDeleteArgs {
            id: "b1".into(),
            reason,
            delete_log_id: "d4".into(),
            at,
        }),
    ] {
        store.run_mutation(ctx, m).unwrap();
    }
}

#[test]
fn farm_details_and_country_are_the_owners() {
    let (mut store, ctx) = setup();
    let farm = Mutation::FarmUpdate(FarmUpdateArgs {
        name: "Hill Farm".into(),
        location: "Kumasi".into(),
        capacity: 2500,
        at: AT.into(),
    });
    let country = Mutation::FarmCountry(FarmCountryArgs {
        country: "NG".into(),
        currency: "NGN".into(),
        settings_id: "s1".into(),
        at: AT.into(),
    });
    let manager = as_role(&ctx, Role::Manager);
    let e = store.run_mutation(&manager, farm.clone()).unwrap_err();
    assert_eq!(e.to_string(), FARM_UNAUTHORIZED);
    let e = store.run_mutation(&manager, country.clone()).unwrap_err();
    assert_eq!(e.to_string(), COUNTRY_UNAUTHORIZED);

    store.run_mutation(&ctx, farm).unwrap();
    store.run_mutation(&ctx, country).unwrap();
    let s = admin::settings(store.conn(), &ctx).unwrap();
    assert_eq!(
        (s.farm_name.as_str(), s.location.as_str()),
        ("Hill Farm", "Kumasi")
    );
    assert_eq!((s.capacity, s.country.as_deref()), (2500, Some("NG")));
    let currency: String = store
        .conn()
        .query_row("SELECT currency FROM farm_settings", [], |r| r.get(0))
        .unwrap();
    assert_eq!(currency, "NGN");
}

#[test]
fn each_settings_section_keeps_the_others() {
    let (mut store, ctx) = setup();
    let before = admin::settings(store.conn(), &ctx).unwrap();
    assert_eq!(before.egg_reminder_time, "18:00");
    assert_eq!(before.default_discount_type, "item");

    let base = FarmSettingsArgs {
        settings_id: "s1".into(),
        at: AT.into(),
        ..Default::default()
    };
    store
        .run_mutation(
            &ctx,
            Mutation::FarmSettings(FarmSettingsArgs {
                egg_record_reminder_time: Some("16:30".into()),
                feed_record_reminder_time: Some("17:00".into()),
                ..base.clone()
            }),
        )
        .unwrap();
    store
        .run_mutation(
            &ctx,
            Mutation::FarmSettings(FarmSettingsArgs {
                settings_id: "s2".into(),
                default_egg_unit: Some("individual".into()),
                allow_egg_unit_change: Some(true),
                ..base
            }),
        )
        .unwrap();
    store
        .run_mutation(
            &ctx,
            Mutation::SalesSettings(SalesSettingsArgs {
                settings_id: "x1".into(),
                allow_batch_override: true,
                allow_worker_discounts: false,
                default_discount_type: DiscountType::Percent,
                at: AT.into(),
            }),
        )
        .unwrap();
    store
        .run_mutation(
            &ctx,
            Mutation::ReorderLevel(ReorderLevelArgs {
                id: "mash".into(),
                reorder_level: q("700"),
                at: AT.into(),
            }),
        )
        .unwrap();

    let s = admin::settings(store.conn(), &ctx).unwrap();
    assert_eq!(
        (s.egg_reminder_time.as_str(), s.feed_reminder_time.as_str()),
        ("16:30", "17:00")
    );
    assert!(s.eggs.allow_egg_unit_change && !s.eggs.allow_egg_sort_mode_change);
    assert_eq!(s.feed.len(), 1);
    assert_eq!(s.feed[0].reorder_level, "700");
    // The egg and sales forms read the same settings.
    let eggs = egg_settings(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(eggs.default_egg_unit, "individual");
    let sales = sales_page(store.conn(), &ctx).unwrap();
    assert!(sales.allow_batch_override && !sales.allow_worker_discounts);
    assert_eq!(sales.default_discount_type, "percent");
}

#[test]
fn deleted_records_come_back_from_the_trash() {
    let (mut store, ctx) = setup();
    assert!(admin::trash(store.conn(), &ctx.farm_id).unwrap().is_empty());
    delete_everything(&mut store, &ctx);

    let trash = admin::trash(store.conn(), &ctx.farm_id).unwrap();
    let seen: Vec<_> = trash
        .iter()
        .map(|t| {
            (
                t.kind,
                t.title.as_deref().unwrap_or(""),
                t.details.join(", "),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            (
                TrashKind::Batches,
                "Layers A",
                "Brown Layer (ISA Brown / Lohmann), 100 birds".into()
            ),
            (
                TrashKind::EggProduction,
                "Layers A",
                "62 collected, 2 unusable".into()
            ),
            (TrashKind::FeedingLogs, "Layers A", "2.5 bags fed".into()),
            (
                TrashKind::Inventory,
                "Layer mash",
                "597.5 bags, FEED".into()
            ),
        ]
        .map(|(k, t, d): (_, _, String)| (k, t, d))
    );

    let worker = as_role(&ctx, Role::Worker);
    assert!(store
        .run_mutation(&worker, Mutation::EggRestore(restore("e1")))
        .is_err());
    for m in [
        Mutation::EggRestore(restore("e1")),
        Mutation::FeedingRestore(restore("f1")),
        Mutation::InventoryRestore(restore("mash")),
        Mutation::FlockRestore(FlockRestoreArgs {
            id: "b1".into(),
            at: AT.into(),
        }),
    ] {
        store.run_mutation(&ctx, m).unwrap();
    }
    assert!(admin::trash(store.conn(), &ctx.farm_id).unwrap().is_empty());
    // Like the web, restoring moves no stock.
    let level: String = store
        .conn()
        .query_row(
            r#"SELECT "stockLevel" FROM inventory WHERE id = 'mash'"#,
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(level, "597.5");
    let e = store
        .run_mutation(&ctx, Mutation::OrderRestore(restore("nope")))
        .unwrap_err();
    assert_eq!(e.to_string(), "Failed to restore order");
}

#[test]
fn the_audit_log_offers_restore_only_while_the_record_is_deleted() {
    let (mut store, ctx) = setup();
    delete_everything(&mut store, &ctx);
    store
        .run_mutation(&ctx, Mutation::EggRestore(restore("e1")))
        .unwrap();
    let a = admin::audit(store.conn(), &ctx.farm_id).unwrap();
    let seen: Vec<_> = a
        .deletions
        .iter()
        .map(|d| (d.table_name.as_str(), d.restore))
        .collect();
    assert_eq!(
        seen,
        [
            ("livestock", Some(TrashKind::Batches)),
            ("inventory", Some(TrashKind::Inventory)),
            ("feeding_logs", Some(TrashKind::FeedingLogs)),
            ("egg_production", None),
        ]
    );
    let flock = &a.deletions[0];
    assert_eq!(flock.record_id.as_deref(), Some("b1"));
    assert_eq!(flock.reason.as_deref(), Some("Entered twice"));
    assert_eq!(flock.user.as_ref().unwrap().full_name, "Local user");
}

#[test]
fn a_new_name_shows_everywhere() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(
            &ctx,
            Mutation::ProfileUpdate(ProfileUpdateArgs {
                firstname: " Ama".into(),
                middle_name: "Esi".into(),
                surname: "Owusu ".into(),
                at: AT.into(),
            }),
        )
        .unwrap();
    let p = admin::profile(store.conn(), &ctx).unwrap();
    assert_eq!(
        (
            p.firstname.as_str(),
            p.middle_name.as_str(),
            p.surname.as_str()
        ),
        ("Ama", "Esi", "Owusu")
    );
    assert_eq!(
        (p.role.as_str(), p.farm_name.as_str()),
        ("OWNER", "My farm")
    );
    let name: String = store
        .conn()
        .query_row("SELECT name FROM users", [], |r| r.get(0))
        .unwrap();
    assert_eq!(name, "Ama Esi Owusu");
    let team = admin::team(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(
        (team.len(), team[0].name.as_str(), team[0].role.as_str()),
        (1, "Ama Owusu", "OWNER")
    );
}

#[test]
fn reminders_pop_up_once_a_day() {
    let (store, ctx) = setup();
    let take = |now: &str| admin::take_due_reminders(store.conn(), &ctx, now).unwrap();
    assert!(take(NOON).is_empty());
    let titles: Vec<_> = take(EVENING).into_iter().map(|r| r.0).collect();
    assert_eq!(
        titles,
        ["Eggs not logged today", "Feeding not logged today"]
    );
    assert!(take(EVENING).is_empty());
    assert_eq!(take("2026-12-23T18:00:00.000Z").len(), 2);
    // Someone who logs neither is not bothered.
    let worker = as_role(&ctx, Role::Worker);
    let next = "2026-12-24T18:00:00.000Z";
    assert!(admin::take_due_reminders(store.conn(), &worker, next)
        .unwrap()
        .is_empty());

    let kinds: Vec<_> = admin::alerts(store.conn(), &ctx, EVENING)
        .unwrap()
        .alerts
        .iter()
        .map(|a| a.kind)
        .collect();
    // 597.5 bags is above the default level of 500.
    assert_eq!(kinds, [AlertKind::Eggs, AlertKind::Feed]);
}

#[test]
fn the_export_has_every_farm_table_and_only_for_the_owner() {
    let (store, ctx) = setup();
    let data = admin::export(store.conn(), &ctx, AT).unwrap();
    assert_eq!(data["account"]["user"]["firstname"], "Local");
    assert_eq!(data["farm"]["farm"]["name"], "My farm");
    assert_eq!(data["farm"]["batches"][0]["batchName"], "Layers A");
    assert_eq!(
        data["farm"]["daily_feeding_logs"][0]["amount_consumed"],
        "2.5"
    );
    // Every table that belongs to a farm is in the file.
    let mut stmt = store
        .conn()
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .unwrap();
    let tables: Vec<String> = stmt
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|t| t.unwrap())
        .collect();
    let mut missing: Vec<_> = tables
        .iter()
        .filter(|t| data["farm"].get(t.as_str()).is_none())
        .collect();
    missing.sort();
    // The app's own bookkeeping; users and farms are elsewhere in the file.
    assert_eq!(
        missing,
        [
            "app_meta",
            "base_rows",
            "farms",
            "outbox",
            "sync_inbox",
            "sync_state",
            "users"
        ]
    );

    let data = admin::export(store.conn(), &as_role(&ctx, Role::Worker), AT).unwrap();
    assert!(data["farm"].is_null());
}

//! The Finance hub (`createExpense`, `createFinancialTransaction`,
//! `settleTransaction`, `deleteFinancialTransaction`, `updateBatchFinancials`,
//! `setHealthItemCost`) against a real SQLite database.

use pl_domain::access::{AuthContext, Permissions};
use pl_domain::finance::*;
use pl_domain::flock::FlockCreateArgs;
use pl_domain::health::{ItemRegisterArgs, ScheduleKind};
use pl_domain::house::HouseArgs;
use pl_domain::livestock::LivestockType;
use pl_domain::{Money, Mutation, Role};
use pl_store::apply_finance::health_billable_quantity;
use pl_store::finance::{
    allocation_batches, health_expense_repair_candidates, health_items_missing_cost, ledger,
    missing_cost_batches,
};
use pl_store::{context, profile, Store};
use rusqlite::params;

const AT: &str = "2026-12-21T09:00:00.000Z";

fn m(s: &str) -> Money {
    Money::from_db_text(s).unwrap()
}

fn setup() -> (Store, AuthContext) {
    let mut store = Store::open_in_memory().unwrap();
    let p = profile::ensure(store.conn_mut()).unwrap();
    let ctx = context::load(store.conn(), &p.user_id, &p.farm_id).unwrap();
    let mut run = |mutation| store.run_mutation(&ctx, mutation).unwrap();
    run(Mutation::HouseCreate(HouseArgs {
        id: "h1".into(),
        name: "House 1".into(),
        capacity: 5000,
        at: AT.into(),
    }));
    for (id, name, count) in [("b1", "Layers", 1000), ("b2", "Broilers", 500)] {
        run(Mutation::FlockCreate(FlockCreateArgs {
            id: id.into(),
            house_id: "h1".into(),
            batch_name: name.into(),
            kind: LivestockType::PoultryLayer,
            breed_type: "isa_brown".into(),
            initial_count: count,
            arrival_date: "2026-12-01".into(),
            at: AT.into(),
        }));
    }
    (store, ctx)
}

fn alloc(batch: &str, pct: &str) -> AllocationInput {
    AllocationInput {
        batch_id: batch.into(),
        percentage: Some(m(pct)),
        amount: None,
    }
}

fn expense(id: &str, amount: &str, allocations: Vec<AllocationInput>) -> ExpenseCreateArgs {
    ExpenseCreateArgs {
        id: id.into(),
        amount: m(amount),
        category: "FEED".into(),
        description: Some("Maize".into()),
        reference: Some("R1".into()),
        expense_date: Some("2026-12-20T08:15".into()),
        supplier_id: None,
        allocation_mode: (!allocations.is_empty()).then_some(AllocationMode::Percentage),
        allocation_ids: allocations
            .iter()
            .enumerate()
            .map(|(i, _)| format!("{id}-a{i}"))
            .collect(),
        allocations,
        at: AT.into(),
    }
}

fn entry(id: &str, kind: &str, amount: &str, status: &str, date: &str) -> LedgerCreateArgs {
    LedgerCreateArgs {
        id: id.into(),
        kind: kind.into(),
        category: if kind == "REVENUE" {
            "Broiler Sales"
        } else {
            "Utilities"
        }
        .into(),
        amount: m(amount),
        payment_status: status.into(),
        payment_method: "Cash".into(),
        reference_num: None,
        transaction_date: Some(date.into()),
        description: None,
        allocation_mode: None,
        allocations: vec![],
        currency: "GHS".into(),
        audit_id: format!("{id}-audit"),
        at: AT.into(),
    }
}

#[test]
fn expenses_split_across_flocks_and_show_in_the_ledger() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(
            &ctx,
            Mutation::ExpenseCreate(expense(
                "e1",
                "100",
                vec![alloc("b1", "33.33"), alloc("b2", "66.67")],
            )),
        )
        .unwrap();
    let rows: Vec<(String, String, Option<String>)> = store
        .conn()
        .prepare("SELECT batch_id, allocated_amount, allocation_percentage FROM expense_allocations ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        rows,
        [
            ("b1".into(), "33.33".into(), Some("33.33".into())),
            ("b2".into(), "66.67".into(), Some("66.67".into()))
        ]
    );
    let lines = ledger(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].category, "Feed Purchases");
    assert_eq!(lines[0].description.as_deref(), Some("[Ref: R1] Maize"));
    assert_eq!(lines[0].transaction_date, "2026-12-20T08:15:00.000Z");
    assert_eq!(
        (lines[0].payment_method.as_str(), lines[0].source.as_str()),
        ("Operational", "EXPENSE")
    );
}

#[test]
fn expense_checks_run_in_the_web_order() {
    let (mut store, ctx) = setup();
    let run = |store: &mut Store, a: ExpenseCreateArgs| {
        store
            .run_mutation(&ctx, Mutation::ExpenseCreate(a))
            .unwrap_err()
            .to_string()
    };
    assert_eq!(run(&mut store, expense("e", "0", vec![])), AMOUNT_POSITIVE);
    assert_eq!(
        run(&mut store, expense("e", "10", vec![alloc("b1", "50")])),
        PERCENT_TOTAL
    );
    let mut a = expense("e", "10", vec![]);
    a.supplier_id = Some("nobody".into());
    assert_eq!(run(&mut store, a), SUPPLIER_NOT_FOUND);
    assert_eq!(
        run(
            &mut store,
            expense("e", "10", vec![alloc("b1", "50"), alloc("b1", "50")])
        ),
        DUPLICATE_BATCH
    );
    store
        .conn()
        .execute("UPDATE batches SET status = 'sold' WHERE id = 'b2'", [])
        .unwrap();
    assert_eq!(
        run(
            &mut store,
            expense("e", "10", vec![alloc("b1", "50"), alloc("b2", "50")])
        ),
        INACTIVE_BATCH
    );
    assert_eq!(
        allocation_batches(store.conn(), &ctx.farm_id)
            .unwrap()
            .len(),
        1
    );

    let mut worker = ctx.clone();
    worker.is_farm_owner = false;
    worker.role = Role::Worker;
    worker.membership_role = Some(Role::Worker);
    worker.permissions = Permissions::default();
    let err = store
        .run_mutation(&worker, Mutation::ExpenseCreate(expense("e", "10", vec![])))
        .unwrap_err();
    assert_eq!(err.to_string(), EXPENSE_UNAUTHORIZED);
}

#[test]
fn ledger_entries_are_created_settled_and_deleted_with_notes() {
    let (mut store, ctx) = setup();
    let mut run = |mutation| store.run_mutation(&ctx, mutation);
    run(Mutation::LedgerCreate(entry(
        "t1",
        "REVENUE",
        "1200",
        "UNPAID",
        "2026-12-18T10:00",
    )))
    .unwrap();
    run(Mutation::LedgerCreate(entry(
        "t2",
        "EXPENSE",
        "80",
        "PAID",
        "2026-12-19T10:00",
    )))
    .unwrap();
    run(Mutation::LedgerSettle(LedgerSettleArgs {
        id: "t1".into(),
        reference_num: Some("MM55".into()),
        currency: "GHS".into(),
        audit_id: "s-audit".into(),
        at: "2026-12-22T09:00:00.000Z".into(),
    }))
    .unwrap();
    let err = run(Mutation::LedgerDelete(LedgerDeleteArgs {
        id: "t2".into(),
        reason: " oops ".into(),
        delete_log_id: "d1".into(),
        audit_id: "d-audit".into(),
        at: AT.into(),
    }))
    .unwrap_err();
    assert_eq!(err.to_string(), REASON_REQUIRED);
    run(Mutation::LedgerDelete(LedgerDeleteArgs {
        id: "t2".into(),
        reason: "Entered twice".into(),
        delete_log_id: "d1".into(),
        audit_id: "d-audit".into(),
        at: AT.into(),
    }))
    .unwrap();
    let err = run(Mutation::LedgerSettle(LedgerSettleArgs {
        id: "nope".into(),
        reference_num: None,
        currency: "GHS".into(),
        audit_id: "x".into(),
        at: AT.into(),
    }))
    .unwrap_err();
    assert_eq!(err.to_string(), NOT_FOUND);

    let lines = ledger(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].payment_status, "PAID");
    assert_eq!(lines[0].reference_num.as_deref(), Some("MM55"));
    assert_eq!(
        lines[0].description.as_deref(),
        Some("Fully settled on 12/22/2026 (ref: MM55)")
    );

    let notes: Vec<(String, String)> = store
        .conn()
        .prepare("SELECT action_type, description FROM audit_logs ORDER BY rowid")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        notes[0].1,
        "Logged revenue of GHS 1,200.00 under Broiler Sales"
    );
    assert_eq!(
        notes[2].1,
        "Settled outstanding transaction #t1 of GHS 1,200.00"
    );
    assert_eq!(
        notes[3].1,
        "Deleted financial transaction #t2. Reason: Entered twice"
    );
    let (table, reason): (String, String) = store
        .conn()
        .query_row(
            "SELECT table_name, reason FROM delete_logs WHERE id = 'd1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        (table.as_str(), reason.as_str()),
        ("financial_transactions", "Entered twice")
    );
}

#[test]
fn money_in_can_be_split_and_money_out_without_a_split_is_a_plain_entry() {
    let (mut store, ctx) = setup();
    let mut a = entry("t1", "REVENUE", "100", "PAID", "");
    a.allocation_mode = Some(AllocationMode::Amount);
    a.allocations = vec![AllocationInput {
        batch_id: "b1".into(),
        percentage: None,
        amount: Some(m("60")),
    }];
    let err = store
        .run_mutation(&ctx, Mutation::LedgerCreate(a.clone()))
        .unwrap_err();
    assert_eq!(err.to_string(), REVENUE_TOTAL);
    a.allocations[0].amount = Some(m("100"));
    store.run_mutation(&ctx, Mutation::LedgerCreate(a)).unwrap();
    let line = &ledger(store.conn(), &ctx.farm_id).unwrap()[0];
    assert_eq!(
        line.description.as_deref(),
        Some(r#"[LEDGER_ALLOC:{"allocations":[{"batchId":"b1","amount":100}]})"#)
    );
    assert_eq!(
        line.transaction_date, AT,
        "an empty date means the time of saving"
    );
}

#[test]
fn a_flocks_buying_cost_is_saved_and_logged_as_expenses() {
    let (mut store, ctx) = setup();
    assert_eq!(
        missing_cost_batches(store.conn(), &ctx.farm_id)
            .unwrap()
            .len(),
        2
    );
    store
        .run_mutation(
            &ctx,
            Mutation::BatchFinancials(BatchFinancialsArgs {
                id: "b1".into(),
                actual_cost: m("5000"),
                carriage_inward: m("0"),
                other_expenses: vec![OtherCost {
                    label: "Loading".into(),
                    amount: m("20"),
                }],
                expense_ids: vec!["x1".into(), "x2".into(), "x3".into()],
                at: AT.into(),
            }),
        )
        .unwrap();
    let missing = missing_cost_batches(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(
        missing.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(),
        ["b2"]
    );
    let lines = ledger(store.conn(), &ctx.farm_id).unwrap();
    let mut seen: Vec<(String, String)> = lines
        .iter()
        .map(|l| (l.description.clone().unwrap(), l.amount.clone()))
        .collect();
    seen.sort();
    assert_eq!(
        seen,
        [
            ("Initial cost for Layers".into(), "5000".into()),
            ("Loading (Initial for Layers)".into(), "20".into())
        ]
    );

    // "It cost nothing" sends 0.001, which the two-decimal column keeps as 0: the flock is asked about again.
    store
        .run_mutation(
            &ctx,
            Mutation::BatchFinancials(BatchFinancialsArgs {
                id: "b2".into(),
                actual_cost: m("0.001"),
                carriage_inward: m("0"),
                other_expenses: vec![],
                expense_ids: vec!["y1".into(), "y2".into()],
                at: AT.into(),
            }),
        )
        .unwrap();
    assert_eq!(
        missing_cost_batches(store.conn(), &ctx.farm_id)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn pricing_health_stock_logs_its_purchase_once() {
    let (mut store, ctx) = setup();
    store
        .run_mutation(
            &ctx,
            Mutation::HealthItemRegister(ItemRegisterArgs {
                id: "vax".into(),
                kind: ScheduleKind::Vaccination,
                name: "Gumboro".into(),
                usage_type: "QUANTITY".into(),
                quantity: Some(m("10")),
                unit: Some("doses".into()),
                at: AT.into(),
            }),
        )
        .unwrap();
    let missing = health_items_missing_cost(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(
        (missing[0].item_name.as_str(), missing[0].kind.as_str()),
        ("Gumboro", "VACCINE")
    );
    store
        .conn()
        .execute(
            r#"INSERT INTO vaccination_schedules (id, "batchId", "vaccineName", "scheduledDate", status, quantity, "farmId")
               VALUES ('v1', 'b1', 'gumboro', ?1, 'COMPLETED', '5', ?2)"#,
            params![AT, ctx.farm_id],
        )
        .unwrap();
    assert_eq!(
        health_billable_quantity(
            store.conn(),
            &ctx.farm_id,
            "Gumboro",
            pl_domain::Decimal::from(10)
        )
        .unwrap(),
        pl_domain::Decimal::from(15)
    );
    let price = |id: &str, cost: &str| {
        Mutation::HealthItemCost(HealthItemCostArgs {
            inventory_id: "vax".into(),
            cost_per_unit: m(cost),
            expense_id: id.into(),
            at: AT.into(),
        })
    };
    store.run_mutation(&ctx, price("p1", "2")).unwrap();
    store.run_mutation(&ctx, price("p2", "3")).unwrap();
    let lines = ledger(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(
        lines[0].description.as_deref(),
        Some("Health stock cost: Gumboro (15 doses)")
    );
    assert_eq!(lines[0].amount, "45");
    assert!(health_items_missing_cost(store.conn(), &ctx.farm_id)
        .unwrap()
        .is_empty());

    // A priced item whose expense was deleted is backfilled by the repair.
    store
        .conn()
        .execute("UPDATE expenses SET is_deleted = 1", [])
        .unwrap();
    let todo = health_expense_repair_candidates(store.conn(), &ctx.farm_id).unwrap();
    assert_eq!(todo, ["vax"]);
    store
        .run_mutation(
            &ctx,
            Mutation::HealthExpenseRepair(HealthExpenseRepairArgs {
                items: vec![("vax".into(), "r1".into())],
                at: AT.into(),
            }),
        )
        .unwrap();
    assert!(health_expense_repair_candidates(store.conn(), &ctx.farm_id)
        .unwrap()
        .is_empty());
}

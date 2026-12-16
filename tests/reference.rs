use builder_os::{calc::*, ledger::*, model::*};
use rust_decimal::Decimal as D;
use serde_json::{Value, json};
fn d(x: &str) -> D {
    x.parse().unwrap()
}
fn expected(id: usize) -> Value {
    serde_json::from_str::<Value>(include_str!("../fixtures/expected_results.json")).unwrap()["results"][format!("V4-{id:02}")].clone()
}
fn check_calculation(id: usize, v: &Value) {
    for (k, x) in expected(id)["calculation"].as_object().unwrap() {
        let a = &v["calculation"][k];
        if let Some(s) = x.as_str() {
            assert_eq!(d(s), d(a.as_str().unwrap()), "{k}")
        } else {
            assert_eq!(x, a, "{k}")
        }
    }
}
fn empty() -> Project {
    Project {
        id: "DEMO-P-001".into(),
        ..Default::default()
    }
}
fn review(p: &mut Project, i: usize) {
    p.apply(Action::Review {
        job: Box::new(demo(i)),
    })
    .unwrap();
}
fn accept(p: &mut Project) {
    p.apply(Action::Accept {
        date: "2026-12-13".into(),
        reference: "SYN-ACCEPT".into(),
    })
    .unwrap();
}
fn order() -> Order {
    serde_json::from_value(serde_json::from_str::<Value>(include_str!("../fixtures/orders_demo.json")).unwrap()["orders"][0].clone()).unwrap()
}
fn add(p: &mut Project, order: Order) {
    p.apply(Action::Order {
        order,
        confirmed: true,
    })
    .unwrap();
    p.apply(Action::History {
        complete: true,
        eligible: true,
        uncut: true,
        stock: Default::default(),
        unavailable: Default::default(),
        note: String::new(),
    })
    .unwrap();
}
fn base() -> Project {
    let mut p = empty();
    review(&mut p, 0);
    for document in ["quote", "purchase"] {
        p.apply(Action::Export {
            document: document.into(),
            revision: 1,
        })
        .unwrap();
    }
    add(&mut p, order());
    accept(&mut p);
    p
}
fn calc(j: &Job, p: &Project) -> Value {
    j.validate().unwrap();
    calculate(j, &p.history, p.base())
}
fn line<'a>(v: &'a Value, sku: &str) -> &'a Value {
    v["materials"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["sku"] == sku)
        .unwrap()
}
fn block(v: &Value, id: usize) {
    let b = expected(id)["blocker"].as_str().unwrap().to_string();
    assert!(
        v["blocks"][&b].is_string() || v["questions"][&b].is_string(),
        "{b}"
    );
}
#[test]
fn v4_01() {
    let p = base();
    let v = calc(&demo(0), &p);
    check_calculation(1, &v);
    for k in [
        "quote_vat_minor",
        "quote_incl_vat_minor",
        "order_total_minor",
    ] {
        assert_eq!(v[k], expected(1)[k])
    }
    assert_eq!(v["accepted"], 1577800);
    assert_eq!(v["materials"][0]["additional"], 0);
    assert!(p.history.orders[0].documents.is_empty())
}
#[test]
fn v4_02() {
    let v = calc(&demo(1), &base());
    check_calculation(2, &v);
    assert_eq!(v["delta"], 223000);
    assert_eq!(v["accepted"], 1577800);
    let f = &v["materials"][0];
    assert_eq!(f["ordered_coverage"], "22.00");
    assert_eq!(f["additional"], 2);
    assert_eq!(f["extra_cost"], 110000);
    assert_eq!(v["materials"][1]["additional"], 0);
}
#[test]
fn v4_03() {
    let mut p = empty();
    review(&mut p, 0);
    p.apply(Action::Export {
        revision: 1,
        document: "purchase".into(),
    })
    .unwrap();
    assert!(p.history.orders.is_empty());
    let v = calc(&demo(0), &p);
    assert_eq!(
        v["questions"]["incomplete_order_history"],
        expected(3)["question"]
    );
    assert!(v["materials"][0]["additional"].is_null());
}
#[test]
fn v4_04() {
    let mut p = base();
    p.apply(Action::Document {
        number: order().order_number,
        document: "invoice".into(),
        reference: "SYN-INVOICE-001".into(),
    })
    .unwrap();
    let o = parse_order(include_str!("../fixtures/order_import_example.csv"), &p.id).unwrap();
    add(&mut p, o);
    assert_eq!(p.history.orders.len(), 1);
    assert_eq!(p.history.orders[0].lines.len(), 4);
    assert_eq!(calc(&demo(0), &p)["order_total_minor"], 679000)
}
#[test]
fn v4_05() {
    let mut p = base();
    p.history.complete = false;
    let v = calc(&demo(1), &p);
    block(&v, 5);
    assert!(v["materials"][0]["additional"].is_null());
    assert_eq!(v["materials"][0]["ordered"], 10)
}
#[test]
fn v4_06() {
    let mut j = demo(0);
    j.floor_sku = "000FLOOR-B".into();
    let v = calc(&j, &base());
    block(&v, 6);
    assert!(v["delta"].is_null());
    assert_eq!(v["calculation"]["sales_ex_vat_minor"], 1835800);
    assert_eq!(line(&v, "000FLOOR-B")["additional"], 9);
    assert_eq!(line(&v, "000FLOOR-A")["excess"], 10)
}
#[test]
fn v4_07() {
    let mut j = demo(0);
    j.foam = true;
    let v = calc(&j, &empty());
    block(&v, 7);
    assert_eq!(v["ready"], false);
    assert_eq!(line(&v, "000FOAM")["quantity"], 1)
}
#[test]
fn v4_08() {
    let mut j = demo(0);
    j.products[0].coverage_m2 = None;
    let v = calc(&j, &empty());
    block(&v, 8);
    for k in ["floor_packs", "sales_ex_vat_minor"] {
        assert!(v["calculation"][k].is_null())
    }
}
#[test]
fn v4_09() {
    let mut j = demo(0);
    j.products[0].purchase_price_minor = Some(25000);
    j.products[0].price_unit = "m2".into();
    let v = calc(&j, &empty());
    check_calculation(1, &v);
    assert_eq!(line(&v, "000FLOOR-A")["unit_price"], 55000)
}
#[test]
fn v4_10() {
    let mut p = base();
    p.apply(Action::Correction {
        number: order().order_number,
        line_id: "1".into(),
        price: 57000,
        reference: "invoice".into(),
    })
    .unwrap();
    let v = calc(&demo(0), &p);
    for (k, val) in [
        ("accepted", 1577800),
        ("delta", 0),
        ("variance", 20000),
        ("forecast_direct", 1156000),
        ("forecast_contribution", 421800),
        ("forecast_material", 699000),
    ] {
        assert_eq!(v[k], val, "{k}")
    }
}
#[test]
fn v4_11() {
    let mut j = demo(0);
    j.rules.internal_labor_hour_minor = None;
    let v = calc(&j, &empty());
    assert_eq!(v["ready"], true);
    assert!(v["calculation"]["contribution_minor"].is_null());
    assert_eq!(v["known_subtotal"], 779000);
    assert_eq!(v["calculation"]["sales_ex_vat_minor"], 1577800)
}
#[test]
fn v4_12() {
    let mut p = base();
    review(&mut p, 1);
    accept(&mut p);
    let mut o = order();
    o.order_number = "SECOND".into();
    o.lines.truncate(1);
    o.lines[0].quantity = D::from(2);
    add(&mut p, o);
    let v = calc(&demo(2), &p);
    check_calculation(12, &v);
    assert_eq!(v["delta"], 339520);
    assert_eq!(v["base"], 2);
    assert_eq!(v["materials"][0]["additional"], 3);
    assert_eq!(v["materials"][1]["additional"], 1);
    assert_eq!(p.versions[0].quote["sales_ex_vat_minor"], 1577800)
}
#[test]
fn v4_13() {
    let mut j = demo(0);
    let r = &mut j.rooms[0];
    r.length_m = Some(d("4"));
    r.skirting_segments_m = vec![Some(d("4")), Some(d("4")), Some(d("4")), Some(d("3"))];
    let v = calc(&j, &base());
    block(&v, 13);
    assert!(v["delta"].is_null());
    for i in 0..2 {
        assert_eq!(v["materials"][i]["excess"], 2);
        assert_eq!(v["materials"][i]["additional"], 0)
    }
}
#[test]
fn v4_14() {
    let mut j = demo(1);
    j.plan = Some(Plan {
        rooms: demo(0).rooms,
        pieces: 9,
        reviewer: "SYN".into(),
        reason: "SYN".into(),
        usable: None,
    });
    let v = calc(&j, &base());
    assert_eq!(v["ready"], false);
    assert_eq!(v["conservative"], 10);
    assert!(v["blocks"]["stale_cutplan"].is_string())
}
#[test]
fn v4_15() {
    let mut j = demo(0);
    j.products[0].conflict = Some(d("2.40"));
    let v = calc(&j, &empty());
    block(&v, 15);
    assert!(v["coverage"].is_null())
}
#[test]
fn v4_16() {
    let mut j = demo(0);
    j.products[0].purchase_price_minor = None;
    let v = calc(&j, &empty());
    block(&v, 16);
    assert_eq!(v["calculation"]["floor_packs"], 10);
    assert!(v["calculation"]["sales_ex_vat_minor"].is_null())
}
#[test]
fn v4_17() {
    let amounts = ["0.5", "0.5", "-0.5"].map(|s| amount(d(s), 1));
    assert_eq!(json!(amounts), expected(17)["rounded_line_amounts_minor"]);
    assert_eq!(amounts.iter().sum::<i64>(), 1)
}
#[test]
fn v4_18() {
    let mut p = base();
    let q = p
        .apply(Action::Export {
            revision: 1,
            document: "quote".into(),
        })
        .unwrap();
    for key in expected(18)["required_content"].as_array().unwrap() {
        assert!(!q[key.as_str().unwrap()].is_null())
    }
    for key in expected(18)["forbidden_content"].as_array().unwrap() {
        assert!(!q.to_string().contains(key.as_str().unwrap()))
    }
    assert_eq!(q["sales_ex_vat_minor"], 1577800)
}
#[test]
fn v4_19() {
    let mut p = base();
    p.history.uncut = false;
    let v = calc(&demo(1), &p);
    block(&v, 19);
    assert!(v["materials"][1]["additional"].is_null());
    assert_eq!(v["materials"][0]["additional"], 2)
}
#[test]
fn v4_20() {
    let mut p = base();
    review(&mut p, 1);
    review(&mut p, 2);
    let v = &p.versions[2].snapshot;
    check_calculation(20, v);
    assert_eq!(v["base"], 1);
    assert_eq!(v["delta"], 562520);
    assert_eq!(v["materials"][0]["additional"], 5);
    assert_eq!(v["materials"][1]["additional"], 1)
}
#[test]
fn v4_21() {
    assert_eq!(segment(d("2.40"), d("0.02"), d("2.40")), 2);
    assert_eq!(segment(d("2.4"), D::ZERO, d("2.4")), 1)
}
#[test]
fn accepted_material_book_survives_two_acceptances() {
    let mut p = base();
    let mut j = demo(1);
    j.products[0].purchase_price_minor = Some(60000);
    j.price_book_id = "NEW".into();
    p.apply(Action::Review {
        job: Box::new(j.clone()),
    })
    .unwrap();
    accept(&mut p);
    let v = calc(&j, &p);
    assert_eq!(v["delta"], 0);
    assert_eq!(v["calculation"]["sales_ex_vat_minor"], 1800800);
    assert_eq!(v["remaining_cost"], 120000);
    assert_eq!(p.versions[1].quote["price_book"], "DEMO-PRICE-R1");
    assert_eq!(p.versions[1].purchase["price_book"], "NEW");
    j.rooms = demo(2).rooms;
    assert_eq!(calc(&j, &p)["delta"], 339520);
}
#[test]
fn reject_wrong_identity_and_price_basis() {
    let mut p = base();
    let mut o = order();
    o.lines[0].order_unit = "m2".into();
    assert!(
        p.apply(Action::Order {
            order: o,
            confirmed: true
        })
        .is_err()
    );
    let mut j = demo(0);
    j.products[0].sku = "FLOOR-A".into();
    assert!(j.validate().is_err());
    let file = include_str!("../fixtures/order_import_example.csv");
    assert!(parse_order(file, "OTHER").is_err());
    assert!(parse_order(&file.replace("purchase_ex_vat", "incl_vat"), &p.id).is_err());
    let csv = "sku,order_unit,price_unit,purchase_price_minor,currency,amount_basis,source_ref\n000FLOOR-A,pack,m2,0,SEK,purchase_ex_vat,SYN";
    let draft = parse_prices(csv, demo(0)).unwrap();
    assert_eq!(draft.products[0].purchase_price_minor, None);
    assert!(!draft.price_reviewed);
}
#[test]
fn draft_rejects_stale_acceptance_and_templates_reset() {
    let mut p = empty();
    review(&mut p, 0);
    p.apply(Action::Save {
        job: Box::new(demo(1)),
    })
    .unwrap();
    assert!(
        p.apply(Action::Accept {
            date: "2026-12-13".into(),
            reference: "old".into()
        })
        .is_err()
    );
    assert_eq!(p.accepted, None);
    let j = demo(0).template();
    assert!(!j.rooms[0].dimensions_confirmed && !j.price_reviewed && !j.vat_reviewed);
    assert_eq!(calc(&j, &empty())["ready"], false);
}
#[test]
fn room_rounding_and_unknown_allowances() {
    let mut j = demo(0);
    j.rooms.push(j.rooms[0].clone());
    for room in &mut j.rooms {
        room.width_m = Some(d("1"))
    }
    assert_eq!(calc(&j, &empty())["calculation"]["floor_packs"], 6);
    j.share = true;
    assert_eq!(calc(&j, &empty())["calculation"]["floor_packs"], 5);
    j.rooms[0].skirting_cut_allowances_m[0] = None;
    let v = calc(&j, &empty());
    assert_eq!(v["ready"], false);
    assert!(v["calculation"]["skirting_pieces"].is_null());
}
#[test]
fn allocated_stock_needs_separate_cost() {
    let mut p = base();
    p.history.stock.insert("000FLOOR-A".into(), 1);
    let v = calc(&demo(1), &p);
    assert_eq!(v["materials"][0]["additional"], 1);
    assert!(v["forecast_contribution"].is_null());
}

#[test]
fn commercial_bridge_reconciles_every_cent() {
    let p = base();
    for price in [None, Some(1234567), Some(0)] {
        let mut j = demo(1);
        j.manual_price = price;
        j.reason = "SYN".into();
        let v = calc(&j, &p);
        let i = &v["impact"];
        assert_eq!(i["parts"]["work"], 91000);
        assert_eq!(i["parts"]["material"], 132000);
        assert_eq!(i["direct_delta"], 159000);
        let sum: i64 = i["parts"]
            .as_object()
            .unwrap()
            .values()
            .map(|x| x.as_i64().unwrap())
            .sum();
        assert_eq!(v["delta"], sum);
        assert_eq!(i["accepted_balance"], 282800);
        assert_eq!(i["proposal_balance"], 282800 + sum);
    }
}
#[test]
fn stress_never_inflates_committed_material() {
    use builder_os::insight::stress;
    let p = base();
    let j = demo(1);
    let v = calc(&j, &p);
    let w = stress(&j, &v, 2, 10).unwrap();
    assert_eq!(
        w,
        json!({"labor":70000,"material":11000,"cost":1376000,"accepted_balance":201800,"proposal_balance":424800})
    );
    let original = demo(0);
    assert_eq!(
        stress(&original, &calc(&original, &p), 0, 100).unwrap()["material"],
        0
    );
    assert!(stress(&j, &v, 81, 1).is_err());
    assert!(stress(&j, &v, 0, 101).is_err());
}
#[test]
fn no_balance_when_inputs_are_incomplete() {
    let mut p = base();
    let mut j = demo(1);
    for n in 0..3 {
        p.history.complete = n != 0;
        j.compatible = n != 1;
        if n == 2 {
            j.rules.internal_labor_hour_minor = None;
        }
        let v = calc(&j, &p);
        assert!(v["impact"]["proposal_balance"].is_null());
        assert!(v["impact"]["accepted_balance"].is_null());
        assert!(builder_os::insight::stress(&j, &v, 1, 1).is_err());
    }
}
#[test]
fn alternative_pack_prices_use_their_own_coverage() {
    let p = base();
    let mut j = demo(1);
    j.floor_sku = "000FLOOR-B".into();
    j.products[0].price_unit = "m2".into();
    j.products[0].purchase_price_minor = Some(25000);
    let v = calc(&j, &p);
    assert_eq!(line(&v, "000FLOOR-A")["unit_price"], 55000);
    assert_eq!(line(&v, "000FLOOR-B")["unit_price"], 85000);
}
#[test]
fn frozen_change_is_public_and_uses_accepted_not_pending() {
    let mut p = base();
    review(&mut p, 1);
    review(&mut p, 2);
    let quote = p.versions[1].quote.clone();
    assert_eq!(quote["change"]["gross_delta"], 278750);
    assert_eq!(quote["change"]["previous_total"], 1972250);
    assert_eq!(p.versions[2].quote["accepted_base"], 1);
    assert_eq!(
        p.versions[2].quote["change"]["previous_area"],
        p.versions[0].quote["area"]
    );
    accept(&mut p);
    let reprint = p
        .apply(Action::Export {
            revision: 2,
            document: "quote".into(),
        })
        .unwrap();
    assert_eq!(reprint, quote);
    for field in [
        "balance",
        "unit_price",
        "impact",
        "forecast",
        "cost",
        "reason",
        "commercial_units",
        "internal_labor",
    ] {
        assert!(!reprint.to_string().contains(field));
    }
}
#[test]
fn reported_outcome_uses_cost_rules_and_accepted_price_at_time_of_entry() {
    let mut p = base();
    review(&mut p, 1);
    let record = |hours| Action::Close {
        hours,
        material: 800000,
        reason: "SYN".into(),
    };
    assert!(p.apply(record(d("1000000"))).is_err());
    p.apply(record(d("12"))).unwrap();
    let e = p.events.last().unwrap().clone();
    assert_eq!(e["revision"], 2);
    assert_eq!(e["accepted"], 1);
    assert_eq!(e["outcome"]["material_delta"], 11000);
    assert_eq!(e["outcome"]["balance"], 257800);
    accept(&mut p);
    assert_eq!(p.events[p.events.len() - 2], e);
}
#[test]
fn portfolio_tracks_real_decisions_not_exports() {
    let mut p = empty();
    let stage = |p: &Project| {
        builder_os::insight::summary(p, &calc(p.current().unwrap(), p))["stage"].clone()
    };
    p.apply(Action::Save {
        job: Box::new(demo(0).template()),
    })
    .unwrap();
    assert_eq!(stage(&p), "blocked");
    p.apply(Action::Save {
        job: Box::new(demo(0)),
    })
    .unwrap();
    assert_eq!(stage(&p), "review");
    review(&mut p, 0);
    p.apply(Action::Export {
        revision: 1,
        document: "purchase".into(),
    })
    .unwrap();
    assert_eq!(stage(&p), "decision");
    accept(&mut p);
    assert_eq!(stage(&p), "history");
    add(&mut p, order());
    assert_eq!(stage(&p), "follow");
    review(&mut p, 1);
    assert_eq!(stage(&p), "decision");
    accept(&mut p);
    assert_eq!(stage(&p), "purchase");
}

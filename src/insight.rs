//! Internal read models. Never copy these into customer documents.
use crate::{calc::amount, model::*};
use rust_decimal::Decimal as D;
use serde_json::{Value, json};

fn diff(new: Money, old: Money) -> Money {
    Some(new? - old?)
}

/// The two sides of the comparison have identical costs. Pending revenue
/// belongs only on the proposed side, never in the accepted forecast.
pub fn impact(s: &Value, base: Option<&Version>) -> Value {
    let a = &s["calculation"];
    let known = s["ready"] == true;
    let forecast = if known {
        s["forecast_direct"].as_i64()
    } else {
        None
    };
    let accepted = s["accepted"].as_i64();
    let price = a["sales_ex_vat_minor"].as_i64();
    let old = base.map(|v| &v.snapshot["calculation"]);
    let change = |k: &str| diff(a[k].as_i64(), old.and_then(|v| v[k].as_i64()));
    let adjustment = |c: &Value| {
        Some(
            c["sales_ex_vat_minor"].as_i64()?
                - c["material_sales_minor"].as_i64()?
                - c["labor_sales_minor"].as_i64()?
                - c["fixed_sales_minor"].as_i64()?,
        )
    };
    let parts = if known && base.is_some() {
        json!({"material":change("material_sales_minor"),"work":change("labor_sales_minor"),"fixed":change("fixed_sales_minor"),"adjustment":diff(adjustment(a),old.and_then(adjustment))})
    } else {
        Value::Null
    };
    json!({"parts":parts,"accepted_balance":diff(accepted,forecast),"proposal_balance":diff(price,forecast),"direct_delta":if known {change("stated_direct_cost_minor")}else{None},"cost_drift":diff(forecast,old.and_then(|c|c["stated_direct_cost_minor"].as_i64()))})
}

/// Simulate only uncommitted material and extra labour. No mutation, rounding
/// at cost component, fail closed for incomplete or unreviewable estimates.
pub fn stress(j: &Job, s: &Value, hours: u32, increase: u32) -> Result<Value, String> {
    if hours > 80 || increase > 100 {
        return Err("Välj 0–80 timmar och 0–100 % prisökning.".into());
    }
    if s["ready"] != true {
        return Err("Lös kalkylfrågorna före simulering.".into());
    }
    let missing = "Bekräfta orderhistorik och alla direkta kostnader först.";
    let forecast = s["forecast_direct"].as_i64().ok_or(missing)?;
    let remaining = s["remaining_cost"].as_i64().ok_or(missing)?;
    let labor = amount(
        D::from(hours),
        j.rules.internal_labor_hour_minor.ok_or(missing)?,
    );
    let material = amount(D::new(increase.into(), 2), remaining);
    let cost = forecast + labor + material;
    let selected = s["calculation"]["sales_ex_vat_minor"]
        .as_i64()
        .ok_or(missing)?;
    Ok(
        json!({"labor":labor,"material":material,"cost":cost,"accepted_balance":diff(s["accepted"].as_i64(),Some(cost)),"proposal_balance":selected-cost}),
    )
}

pub fn summary(p: &Project, s: &Value) -> Value {
    let n = p.versions.len();
    let draft = p.draft.is_some();
    let issues = s["blocks"].as_object().unwrap();
    let warnings = s["warnings"].as_object().unwrap();
    let questions = s["questions"].as_object().unwrap();
    let stage = if !issues.is_empty() {
        "blocked"
    } else if draft {
        "review"
    } else if p.accepted != Some(n) {
        "decision"
    } else if !questions.is_empty() {
        "history"
    } else if s["materials"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["additional"].as_i64().unwrap_or_default() > 0)
    {
        "purchase"
    } else {
        "follow"
    };
    json!({"stage":stage,"revision":n,"accepted_revision":p.accepted,"accepted":s["accepted"],"proposal":s["calculation"]["sales_ex_vat_minor"],"delta":s["delta"],"remaining":s["remaining_cost"],"variance":s["variance"],"warnings":warnings.len(),"blocks":issues.len(),"orders":p.history.orders.len(),"draft":draft,"area":s["calculation"]["net_area_m2"]})
}

/// The walkthrough is built in memory exclusively from published fixtures.
/// No project ids, journal events or organization data are read or persisted.
pub fn walkthrough() -> Result<Value, String> {
    use crate::{calc::calculate, ledger::Action};
    let mut p = Project {
        id: "SYN-EXAMPLE".into(),
        ..Default::default()
    };
    p.apply(Action::Review {
        job: Box::new(demo(0)),
    })?;
    p.apply(Action::Accept {
        date: "2026-12-13".into(),
        reference: "SYN-EXAMPLE".into(),
    })?;
    let sample = serde_json::from_str::<Value>(include_str!("../fixtures/orders_demo.json"))
        .map_err(|_| "Fel i exempelfil")?;
    let order: Order =
        serde_json::from_value(sample["orders"][0].clone()).map_err(|_| "Fel i exempelorder")?;
    p.apply(Action::Order {
        order,
        confirmed: true,
    })?;
    p.apply(Action::History {
        complete: true,
        eligible: true,
        uncut: true,
        stock: Default::default(),
        unavailable: Default::default(),
        note: String::new(),
    })?;
    let cases = |p: &Project| {
        (0..3)
            .map(|i| calculate(&demo(i), &p.history, p.base()))
            .collect::<Vec<_>>()
    };
    let standard = cases(&p);
    p.apply(Action::Correction {
        number: "DEMO-ORDER-001".into(),
        line_id: "1".into(),
        price: 57000,
        reference: "SYN-INVOICE".into(),
    })?;
    Ok(json!({"standard":standard,"corrected":cases(&p)}))
}

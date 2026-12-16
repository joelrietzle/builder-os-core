//! Track B: fictional vehicles, one load per signed basket, Stockholm civil windows.
//! No carrier I/O. Only complete loads; changing the signed date/site is never an option.
use super::*;
use chrono::{Datelike, NaiveDate};
use serde::Serialize;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub clearance: i64,
    pub dry: bool,
    pub receiver: bool,
    pub lift: bool,
    pub ready: i64,
    pub delay: i64,
    pub install: String,
    pub incident: String,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            clearance: 350,
            dry: true,
            receiver: true,
            lift: true,
            ready: 390,
            delay: 0,
            install: String::new(),
            incident: "normal".into(),
        }
    }
}
fn invalid() -> Error {
    bad("Kontrollera testplats, last, tidsfönster och transportstatus.")
}
fn date(s: &str) -> Result<NaiveDate, Error> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .ok()
        .filter(|d| d.to_string() == s && (2020..=2100).contains(&d.year()))
        .ok_or_else(invalid)
}
fn stamp(minutes: i64) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}
fn vehicle(id: &str) -> Option<(&'static str, i64, i64, i64, bool, i64)> {
    // Name, rated kg, internal cm, required overhead cm, tail lift, travel min.
    match id {
        "city" => Some(("Stad", 350, 260, 265, true, 80)),
        "long" => Some(("Lång", 1200, 420, 330, true, 55)),
        "compact" => Some(("Mini", 400, 220, 220, false, 50)),
        _ => None,
    }
}
fn number(v: &Value) -> Result<i64, Error> {
    v.as_i64()
        .filter(|q| (1..=200).contains(q))
        .ok_or_else(invalid)
}
fn plan(d: &Value, p: &Profile, now: (NaiveDate, i64), busy: &[String]) -> Result<Value, Error> {
    let day = date(d["eta"].as_str().ok_or_else(invalid)?)?;
    let start = match d["window"].as_str() {
        Some("am") => 480,
        Some("pm") => 780,
        _ => return Err(invalid()),
    };
    let end = start + 240;
    let zone = match d["site"].as_str() {
        Some("A") => "111",
        Some("B") => "129",
        _ => return Err(invalid()),
    };
    if !(180..=600).contains(&p.clearance)
        || !(300..=1020).contains(&p.ready)
        || !(0..=360).contains(&p.delay)
        || !matches!(p.incident.as_str(), "normal" | "cancel" | "unknown")
    {
        return Err(invalid());
    }
    let count = |v: &Value| {
        if d["correction"] == true && v == 0 {
            Ok(0)
        } else {
            number(v)
        }
    };
    let kg = count(&d["needed"])? * 23
        + count(&d["pieces"])? * 2
        + count(&d["kit"])? * 5
        + count(&d["transition"])? * 2
        + 6;
    if kg == 6 {
        return Err(invalid());
    }
    let mut blocks = vec![];
    if !p.receiver {
        blocks.push("Mottagare saknas.")
    }
    if !p.dry {
        blocks.push("Torr förvaring saknas.")
    }
    if calendar::closed(day) {
        blocks.push("Stängt i testkalendern.")
    }
    if now.0 > day || (now.0 == day && now.1 >= start - 60) {
        blocks.push("Sista bokningstid har passerat.")
    }
    if !p.install.is_empty() && date(&p.install)? <= day {
        blocks.push("Planera minst en natt för mottagningskontroll före testmontage.")
    }
    let mut options = Vec::new();
    for id in ["city", "long", "compact"] {
        let (name, limit, length, height, lift, minutes) = vehicle(id).unwrap();
        let mut why = vec![];
        if kg > limit {
            why.push("För tung last.")
        }
        if length < 245 {
            why.push("För kort för emballerad sockel.")
        }
        if height > p.clearance {
            why.push("För liten fri höjd.")
        }
        if p.lift && !lift {
            why.push("Saknar bakgavellyft.")
        }
        if zone == "129" && id != "long" {
            why.push("Utanför postzonen.")
        }
        if busy.iter().any(|b| b == id) {
            why.push("Redan upptagen i detta fönster.")
        }
        let depart = p
            .ready
            .max(start - 90)
            .max(if now.0 == day { now.1 } else { 0 });
        let arrival = (depart + minutes + p.delay).max(start);
        let finish = arrival + 30;
        if finish > end {
            why.push("Lossningen hinner inte bli klar.")
        }
        options.push(json!({"id":id,"name":name,"limit":limit,"length":length,"height":height,"lift":lift,"depart":stamp(depart),"arrival":stamp(arrival),"finish":stamp(finish),"slack":end-finish,"blocks":why}));
    }
    let eligible: Vec<_> = options
        .iter()
        .filter(|o| blocks.is_empty() && o["blocks"] == json!([]))
        .collect();
    let chosen = eligible.first().copied();
    let next = eligible.get(1).copied();
    Ok(
        json!({"version":"track-b/transport/1","date":day.to_string(),"window":d["window"],"start":stamp(start),"end":stamp(end),"cutoff":stamp(start-60),"site":d["site"],"zone":zone,"kg":kg,"cm":245,"profile":p,"options":options,"chosen":chosen,"next":next,"blocks":blocks}),
    )
}

// A hypothetical fit, not a reservation. No company calendar, supplier or vehicle
// identifiers cross the customer boundary. Use the actual four calculated lines.
pub fn studio_fit(route: &Value, floor: &str, today: NaiveDate) -> Option<Value> {
    let lines = route["lines"].as_array()?;
    if route["available"] != true || lines.len() != 4 {
        return None;
    }
    let qty = |sku: &str| {
        lines
            .iter()
            .find(|line| line["sku"] == sku)?
            .get("quantity")
    };
    let demand = json!({
        "needed":qty(&format!("000FLOOR-{floor}"))?, "pieces":qty("000SKIRT")?,
        "kit":qty("000MOUNT")?, "transition":qty("000TRANS")?,
        "site":route["site"], "window":route["window"], "eta":route["eta"]
    });
    let p = Profile::default();
    let view = plan(&demand, &p, (today, 0), &[]).ok()?;
    Some(
        json!({"single":view["chosen"].is_object(), "kg":view["kg"], "cm":view["cm"], "clearance":p.clearance}),
    )
}

#[test]
fn studio_projection_is_only_a_load_check() {
    let today = date("2026-12-15").unwrap();
    let mut r = json!({"available":true,"eta":"2026-12-16","site":"A","window":"am","lines":[
        {"sku":"000MOUNT","quantity":1},{"sku":"000SKIRT","quantity":10},
        {"sku":"000TRANS","quantity":1},{"sku":"000FLOOR-A","quantity":10} ]});
    assert_eq!(
        studio_fit(&r, "A", today),
        Some(json!({"single":true,"kg":263,"cm":245,"clearance":350}))
    );
    assert!(studio_fit(&r, "B", today).is_none());
    r["lines"][3]["quantity"] = json!(52);
    assert_eq!(studio_fit(&r, "A", today).unwrap()["single"], false);
    r["lines"][2]["sku"] = json!("000MOUNT");
    assert!(studio_fit(&r, "A", today).is_none());
    r["available"] = json!(false);
    assert!(studio_fit(&r, "A", today).is_none());
}

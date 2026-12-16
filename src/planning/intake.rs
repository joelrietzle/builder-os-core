//! Public, synthetic, single-room planning. Never deserialize a Job from the customer.
use super::*;
use chrono::{Days, NaiveDate};
use regex::Regex;
use rust_decimal::Decimal as D;
use serde::Serialize;
use std::sync::LazyLock;

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
pub struct Brief {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub studio_budget: Option<i64>,
    pub text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub purpose: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub deadline: String,
    pub length: String,
    pub width: String,
    pub opening: String,
    pub floor: String,
    pub site: String,
    pub window: String,
    pub removal: String,
    pub disposal: String,
}
fn re(p: &str) -> Regex {
    Regex::new(p).unwrap()
}
static DIMS: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)(?:^|[\s(])([0-9]{1,2}(?:[.,][0-9]{1,3})?)\s*(?:m|meter|metres?)?\s*(?:x|×|gånger|by|times)\s*([0-9]{1,2}(?:[.,][0-9]{1,3})?)\s*(?:m|meter|metres?|meters?)(?:$|[\s.,;:!)])",
    )
});
static CHOICE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)\b(?:golv|floor|alternativ|option)\s*([ab])\b"));
static OPEN: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\b(?:dörr(?:öppning)?|door(?:way)?)\s*(?:är|is|:|på)?\s*([0-9](?:[.,][0-9]{1,3})?)\s*(?:meter|metres?|m)(?:$|[\s.,;:!)])",
    )
});
static INTENT: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)\b(?:[\p{L}]*golv\w*|floor(?:s|ing)?|laminat\w*|parkett\w*)\b"));
static DOUBT: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\b(?:inte|ej|kanske|not|maybe|eller|or|ungefär|cirka|about|ca)\b|\?")
});
static FOREIGN_UNIT: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"(?i)[0-9]\s*(?:cm\b|mm\b|centimet\w*|millimet\w*|feet\b|ft\b|inch\w*|['"′″])"#)
});
static ROOMS: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\b(?:vardagsrum\w*|sovrum\w*|matrum\w*|kök(?:et)?|hall(?:en)?|kontor(?:et)?|barnrum\w*|bedroom\w*|kitchen\w*|living\s+rooms?|hallway\w*|office\w*)\b",
    )
});
static PAIRS: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)[0-9]\s*(?:m|cm|mm|met(?:er|re)s?|ft)?\s*(?:x|×|gånger|by|times)\s*[0-9]")
});
static OTHER_TRADE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\b(?:\w*mål(?:a|ning)\w*|väggfärg\w*|paint\w*|(?:vita|ljusa|beige|nya)\s+väggar)\b")
});
fn scope(text: &str) -> Result<(), Error> {
    if text.len() > 2000 || text.trim().is_empty() {
        return Err(bad("Beskriv jobbet med högst 2 000 byte text."));
    }
    if OTHER_TRADE.is_match(text) {
        return Err(bad(
            "Målning kan bara planeras separat. Ingen blandad offert.",
        ));
    }
    if !INTENT.is_match(text)
        || pilot::excluded(text)
        || ROOMS.find_iter(text).count() > 1
        || PAIRS.find_iter(text).count() > 1
        || DIMS.captures_iter(text).count() > 1
    {
        return Err(bad(pilot::REFER));
    }
    Ok(())
}
pub fn understand(text: &str) -> Result<Value, Error> {
    scope(text)?;
    let mut b = Brief {
        text: text.trim().into(),
        site: "A".into(),
        window: "am".into(),
        removal: "company".into(),
        disposal: "company".into(),
        ..Default::default()
    };
    let mut evidence = vec![];
    let uncertain = DOUBT.is_match(text) || FOREIGN_UNIT.is_match(text);
    if !uncertain {
        if let Some(c) = DIMS.captures(text) {
            b.length = c[1].replace(',', ".");
            b.width = c[2].replace(',', ".");
            evidence.push(c[0].trim().to_owned())
        }
        if CHOICE.captures_iter(text).count() == 1 {
            let c = CHOICE.captures(text).unwrap();
            b.floor = c[1].to_uppercase();
            evidence.push(c[0].to_owned())
        }
        if OPEN.captures_iter(text).count() == 1 {
            let c = OPEN.captures(text).unwrap();
            b.opening = c[1].replace(',', ".");
            evidence.push(c[0].to_owned())
        }
        let lower = text.to_lowercase();
        if lower.contains("jag river") || lower.contains("i remove") {
            b.removal = "customer".into()
        }
        if lower.contains("jag kör bort") || lower.contains("jag ordnar bortforsling") {
            b.disposal = "customer".into()
        }
    }
    let mut ask = vec![];
    if uncertain {
        ask.push("Kontrollera osäkra uppgifter, enheter och val. Ange alla mått i meter.")
    }
    if b.length.is_empty() {
        ask.push("Hur långt och brett är rummet? Enbart yta räcker inte för socklar.")
    }
    if b.opening.is_empty() {
        ask.push("Hur bred är öppningen på breddväggen? Ange 0 om det inte finns någon.")
    }
    if b.floor.is_empty() {
        ask.push("Vilket golv vill du ha? Jämför båda alternativen nedan.")
    }
    Ok(
        json!({"brief":b,"evidence":evidence,"questions":ask,"when":calendar::hint(text),"today":today().to_string()}),
    )
}
fn number(s: &str) -> Result<D, Error> {
    let err = || bad("Ange mått i meter med högst tre decimaler.");
    if s.len() > 8 || !s.bytes().all(|c| c.is_ascii_digit() || b",.".contains(&c)) {
        return Err(err());
    }
    let v = D::from_str_exact(&s.replace(',', ".")).map_err(|_| err())?;
    if v.scale() > 3 || v > D::from(50) {
        return Err(err());
    }
    Ok(v)
}
pub fn job(b: &Brief) -> Result<Job, Error> {
    scope(&b.text)?;
    let l = number(&b.length)?;
    let w = number(&b.width)?;
    let d = number(&b.opening)?;
    pilot::dimensions(l, w, d)?;
    pilot::destination(&b.site, &b.window)?;
    if !matches!(b.floor.as_str(), "A" | "B") {
        return Err(bad("Välj golv A eller B."));
    }
    let mut j = demo(0).template();
    j.request = b.text.clone();
    j.title = format!(
        "Kundförfrågan · {} m² · Plats {}",
        (l * w).normalize(),
        b.site
    );
    j.floor_sku = format!("000FLOOR-{}", b.floor);
    let room = &mut j.rooms[0];
    room.length_m = Some(l);
    room.width_m = Some(w);
    room.skirting_segments_m = vec![Some(l), Some(w), Some(l), Some(w - d)];
    room.skirting_cut_allowances_m = vec![Some(D::ZERO); 4];
    room.source_ref =
        "Kundförslag · rektangel, en öppning vid hörnet på breddväggen · ej kontrollmätt".into();
    for (field, choice) in [
        ("known_floor_and_skirting_removal", &b.removal),
        ("disposal", &b.disposal),
    ] {
        j.scope.insert(
            field.into(),
            match choice.as_str() {
                "customer" => "customer_handles",
                "company" => "included",
                _ => return Err(bad("Välj vem som river respektive kör bort.")),
            }
            .into(),
        );
    }
    // The estimate assumes no extra preparation. Site suitability and all review flags stay unset.
    j.scope
        .insert("additional_preparation".into(), "excluded".into());
    j.validate().map_err(bad)?;
    pilot::check(&j)?;
    Ok(j)
}
#[test]
fn offers_skip_carrier_closures() {
    for (from, expected) in [("2026-12-23", "2026-12-28"), ("2026-12-30", "2027-01-04")] {
        assert_eq!(workday(from.parse().unwrap(), 1).to_string(), expected);
    }
}
fn workday(mut date: NaiveDate, n: usize) -> NaiveDate {
    for _ in 0..n {
        loop {
            date = date.checked_add_days(Days::new(1)).unwrap();
            if !calendar::closed(date) {
                break;
            }
        }
    }
    date
}
/// Two fictional depots. Keep a single consignment, never silently substitute a SKU.
pub fn route(
    s: &Value,
    site: &str,
    window: &str,
    date: NaiveDate,
    net: bool,
) -> Result<Value, Error> {
    let error = || bad("Hela materialbehovet måste vara känt innan leverans kan planeras.");
    let mut lines = vec![];
    let mut local = true;
    let mut shortages = vec![];
    for m in s["materials"]
        .as_array()
        .ok_or_else(error)?
        .iter()
        .filter(|m| m["selected"] == true)
    {
        let q = m[if net { "additional" } else { "quantity" }]
            .as_i64()
            .ok_or_else(error)?;
        if q == 0 {
            continue;
        }
        let sku = m["sku"].as_str().ok_or_else(error)?;
        let (near, regional) = match sku {
            "000FLOOR-A" => (10, 40),
            "000FLOOR-B" => (8, 30),
            "000SKIRT" => (12, 48),
            "000MOUNT" | "000TRANS" => (4, 12),
            _ => return Err(error()),
        };
        if q > near {
            local = false
        }
        if q > regional {
            shortages.push(json!({"sku":sku,"missing":q-regional}))
        }
        lines.push(json!({"sku":sku,"name":m["name"],"unit":m["unit"],"quantity":q}));
    }
    if lines.is_empty() {
        return Err(bad("Inget återstår att leverera."));
    }
    let days = if local { 1 } else { 3 } + usize::from(site == "B");
    let available = shortages.is_empty();
    Ok(
        json!({"sandbox":true,"site":site,"window":window,"lines":lines,"shortages":shortages,"available":available,"depot":if !available{"unavailable"}else if local{"local"}else{"regional"},"eta":available.then(||workday(date,days).to_string())}),
    )
}
pub fn today() -> NaiveDate {
    super::reference_day()
}
pub fn estimate(j: &Job, b: &Brief) -> Result<Value, Error> {
    let s = calculate(j, &History::default(), None);
    let a = &s["calculation"];
    let total = s["quote_incl_vat_minor"]
        .as_i64()
        .ok_or(bad("Underlaget räcker inte för ett pris."))?;
    let local = today();
    let route = route(&s, &b.site, &b.window, local, false)?;
    let wish = calendar::request(b, local, &route)?;
    let mut result = json!({"floor":b.floor,"area":a["net_area_m2"],"skirting":a["skirting_net_m"],"packs":a["floor_packs"],"net":a["sales_ex_vat_minor"],"vat":s["quote_vat_minor"],"total":total,"route":route});
    if let Some(budget) = b.studio_budget {
        if b.removal != "company"
            || b.disposal != "company"
            || b.site != "A"
            || b.window != "am"
            || !(0..=999999900).contains(&budget)
        {
            return Err(bad("Ogiltigt studiopaket."));
        }
        result["studio"] =
            json!({"budget":budget,"length":b.length,"width":b.width,"opening":b.opening});
    }
    if !wish.is_null() {
        result["wish"] = wish;
    }
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn brief() -> Brief {
        Brief {
            studio_budget: None,
            text: "Golv A".into(),
            deadline: String::new(),
            purpose: String::new(),
            length: "5".into(),
            width: "4".into(),
            opening: "1".into(),
            site: "A".into(),
            window: "am".into(),
            floor: "A".into(),
            removal: "company".into(),
            disposal: "company".into(),
        }
    }
    #[test]
    fn safe_scope_and_ambiguity() {
        for text in [
            "golv i våtrum",
            "Build a deck",
            "Golv 4x6 m eller 6x8 m",
            "Golvvärme 5x4m",
        ] {
            assert!(understand(text).is_err())
        }
        for text in [
            "Golv A 20 m²",
            "Golv B 5 x 4 cm",
            "Golv A kanske 5 gånger 4 meter?",
            "Golv 4 x 5 m²",
        ] {
            assert!(understand(text).unwrap()["brief"]["length"] == "", "{text}")
        }
    }
    #[test]
    fn clarify_without_guessing() {
        for input in [
            "Golv 20 m²",
            "Golv 5 × 4 m. Dörr 90 cm",
            "Floor 5 x 4 m 2 ft",
            "Golv 500 cm x 4 m",
        ] {
            let result = understand(input).unwrap();
            assert_eq!(result["brief"]["length"], "");
            assert_eq!(result["brief"]["width"], "");
            assert_eq!(result["brief"]["opening"], "");
        }
        for input in [
            "Golv i hallen och köket 5 x 4 m",
            "Floor for bedroom and living room",
            "Golv 5 x 4 m och 300 cm × 4 m",
            "Golv i ett våtrum",
        ] {
            assert!(understand(input).is_err(), "{input}");
            let mut b = brief();
            b.text = input.into();
            assert!(job(&b).is_err());
        }
    }
    #[test]
    fn draft_is_unverified() {
        let b = brief();
        let j = job(&b).unwrap();
        assert!(
            !j.compatible
                && !j.price_reviewed
                && !j.vat_reviewed
                && !j.moisture_reviewed
                && !j.rooms[0].dimensions_confirmed
                && !j.rooms[0].skirting_cut_lengths_reviewed
        );
        let e = estimate(&j, &b).unwrap();
        assert_eq!(e["net"], 1577800);
        assert_eq!(e["total"], 1972250);
        assert_eq!(e["route"]["lines"][0]["quantity"], 10)
    }
    #[test]
    fn invalid_measurements() {
        for v in ["-1", "0.0001", "50.01", "1e3", "NaN"] {
            let mut b = brief();
            b.length = v.into();
            assert!(job(&b).is_err())
        }
        let mut b = brief();
        b.opening = "4".into();
        assert!(job(&b).is_err())
    }
    #[test]
    fn weekend_stock_and_remaining_only() {
        let mut b = brief();
        b.length = "6".into();
        let j = job(&b).unwrap();
        let mut h = History {
            complete: true,
            eligible: true,
            ..Default::default()
        };
        h.stock.insert("000FLOOR-A".into(), 10);
        let s = calculate(&j, &h, None);
        let friday = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        let r = route(&s, "A", "am", friday, true).unwrap();
        assert_eq!(r["lines"][0]["quantity"], 2);
        assert_eq!(r["eta"], "2026-12-14");
        assert_eq!(
            route(&s, "B", "am", friday, false).unwrap()["eta"],
            "2026-12-17"
        )
    }
}

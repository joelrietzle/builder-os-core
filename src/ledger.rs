use crate::{
    calc::{amount, calculate},
    model::*,
};
use chrono::{NaiveDate, Utc};
use rust_decimal::Decimal as D;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
type Result<T> = std::result::Result<T, String>;
fn ensure(ok: bool, reason: &str) -> Result<()> {
    if ok { Ok(()) } else { Err(reason.into()) }
}
fn text(s: &str) -> bool {
    !s.trim().is_empty() && s.trim() == s
}
fn identifier(s: &str) -> bool {
    text(s) && s.len() <= 80 && s.chars().all(|c| c.is_alphanumeric() || "./_-".contains(c))
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    Save {
        job: Box<Job>,
    },
    Review {
        job: Box<Job>,
    },
    Accept {
        date: String,
        reference: String,
    },
    Export {
        document: String,
        revision: usize,
    },
    Order {
        order: Order,
        confirmed: bool,
    },
    Document {
        number: String,
        document: String,
        reference: String,
    },
    Correction {
        number: String,
        line_id: String,
        price: i64,
        reference: String,
    },
    History {
        complete: bool,
        eligible: bool,
        uncut: bool,
        stock: BTreeMap<String, i64>,
        unavailable: BTreeMap<String, i64>,
        note: String,
    },
    Close {
        hours: D,
        material: i64,
        reason: String,
    },
}
/// Customer payload is an allow-list, not a redacted internal snapshot.
fn documents(id: &str, n: usize, j: &Job, s: &Value) -> (Value, Value) {
    let common = json!({"synthetic_label":"Syntetiska uppgifter · Endast demo","project":id,"title":j.title,"project_revision":n,"price_basis":"SEK exkl. moms","price_book":j.price_book_id,"rules":j.rule_version,"catalog":"SYN-CAT-v4"});
    let mut quote = common.clone();
    quote["price_book"] = s["commercial_book"].clone();
    let mut purchase = common;
    let rooms: Vec<_> = j
        .rooms
        .iter()
        .map(|r| json!({"name":r.id,"length":r.length_m,"width":r.width_m}))
        .collect();
    quote.as_object_mut().unwrap().extend(json!({"scope":j.scope,"rooms":rooms,"floor":j.floor_sku,"area":s["calculation"]["net_area_m2"],"skirting":s["calculation"]["skirting_net_m"],"sales_lines":s["sales_lines"],"sales_ex_vat_minor":s["calculation"]["sales_ex_vat_minor"],"vat_rate":j.rules.demo_vat_rate,"vat":s["quote_vat_minor"],"total":s["quote_incl_vat_minor"],"delta":s["delta"],"accepted_base":s["base"]}).as_object().unwrap().clone());
    let lines:Vec<_>=s["materials"].as_array().unwrap().iter().filter(|l|l["selected"]==true).map(|l|json!({"sku":l["sku"],"unit":l["unit"],"quantity":l["quantity"],"source":l["source"],"name":l["name"]})).collect();
    purchase["supplier"] = json!("DEMO-SUPPLIER");
    purchase["lines"] = json!(lines);
    purchase["purpose"] = json!("Totalbehov – inte en order");
    (quote, purchase)
}
impl Project {
    pub fn apply(&mut self, action: Action) -> Result<Value> {
        let n = self.versions.len();
        let now = Utc::now().to_rfc3339();
        let mut payload = Value::Null;
        let active = self.draft.is_none() && n > 0;
        let event = match action {
            Action::Save { job } => {
                job.validate()?;
                self.draft = Some(*job);
                json!({"kind":"Utkast sparat"})
            }
            Action::Review { job } => {
                job.validate()?;
                let s = calculate(&job, &self.history, self.base());
                ensure(s["ready"] == true, "Lös granskningsfrågorna först.")?;
                let (mut quote, purchase) = documents(&self.id, n + 1, &job, &s);
                if let Some(base) = self.base() {
                    // Freeze only public facts from the exact accepted quote. Never
                    // compare against today's project or a newer pending proposal.
                    let prev = &base.quote;
                    let scope: TextMap = base
                        .job
                        .scope
                        .iter()
                        .filter(|(k, v)| job.scope[*k] != **v)
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect();
                    let gross = quote["total"]
                        .as_i64()
                        .zip(prev["total"].as_i64())
                        .map(|(a, b)| a - b);
                    quote["change"] = json!({"previous_area":prev["area"],"previous_skirting":prev["skirting"],"previous_floor":prev["floor"],"previous_scope":scope,"previous_total":prev["total"],"gross_delta":gross});
                }
                self.versions.push(Version {
                    job: *job,
                    snapshot: s,
                    quote,
                    purchase,
                    revision: n + 1,
                    reviewed_at: now.clone(),
                });
                self.draft = None;
                json!({"kind":"Granskad version","revision":n+1})
            }
            Action::Accept { date, reference } => {
                ensure(
                    active && self.accepted != Some(n),
                    "Inaktuell eller redan accepterad offert.",
                )?;
                ensure(
                    text(&reference) && date.parse::<NaiveDate>().is_ok(),
                    "Ange acceptdatum och bevisreferens.",
                )?;
                let current = calculate(&self.versions[n - 1].job, &self.history, self.base());
                ensure(
                    current["ready"] == true,
                    "Nya uppgifter kräver granskning före accept.",
                )?;
                self.accepted = Some(n);
                json!({"kind":"Kundaccept registrerad","reference":reference,"date":date,"revision":n})
            }
            Action::Export { document, revision } => {
                ensure(revision > 0 && revision <= n, "Välj granskad version.")?;
                let v = &self.versions[revision - 1];
                payload = match document.as_str() {
                    "quote" => v.quote.clone(),
                    "purchase" => v.purchase.clone(),
                    "remaining" => {
                        ensure(active && revision == n, "Välj aktuell granskad version.")?;
                        let current = calculate(&v.job, &self.history, self.base());
                        ensure(
                            current["questions"] == json!({}) && current["ready"] == true,
                            "Granska orderhistorik och beslut först.",
                        )?;
                        let mut out = v.purchase.clone();
                        out["purpose"] = json!("Komplettering – inte en order");
                        out["history_seq"] = json!(self.seq);
                        for line in out["lines"].as_array_mut().unwrap() {
                            let m = current["materials"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .find(|m| m["sku"] == line["sku"])
                                .unwrap();
                            line["quantity"] = m["additional"].clone();
                        }
                        out["lines"]
                            .as_array_mut()
                            .unwrap()
                            .retain(|l| l["quantity"] != 0);
                        out
                    }
                    _ => return Err("Okänt dokument".into()),
                };
                json!({"kind":"Exportunderlag skapat","document":document,"revision":revision,"snapshot":payload})
            }
            Action::Order {
                mut order,
                confirmed,
            } => {
                ensure(
                    active && confirmed,
                    "Granska projektet och bekräfta orderraderna.",
                )?;
                validate_order(&order)?;
                order.revision = n;
                order.documents.clear();
                let num = order.order_number.clone();
                let reference = order.source_ref.clone();
                if let Some(old) = self.history.orders.iter().find(|o| o.order_number == num) {
                    ensure(
                        old.lines.len() == order.lines.len()
                            && old.lines.iter().all(|l| order.lines.contains(l)),
                        "Samma ordernummer har andra uppgifter. Kontrollera rader eller registrera priskorrigering.",
                    )?;
                    return Ok(json!({"duplicate":true}));
                }
                ensure(
                    self.history.orders.len() < 100,
                    "Gränsen för demoorder är nådd.",
                )?;
                if order.lines.iter().any(|l| l.sku == "000SKIRT") {
                    self.history.uncut = false;
                }
                self.history.orders.push(order);
                self.history.complete = false;
                self.history.eligible = false;
                json!({"kind":"Order registrerad","number":num,"reference":reference,"revision":n})
            }
            Action::Document {
                number,
                document,
                reference,
            } => {
                ensure(
                    text(&reference)
                        && matches!(document.as_str(), "invoice" | "delivery" | "confirmation"),
                    "Kontrollera dokument och källa.",
                )?;
                let o = self
                    .history
                    .orders
                    .iter_mut()
                    .find(|o| o.order_number == number)
                    .ok_or("Okänd order")?;
                if let Some(prev) = o.documents.get(&reference) {
                    ensure(*prev == document, "Referensen finns redan.")?;
                    return Ok(json!({"duplicate":true}));
                }
                o.documents.insert(reference.clone(), document.clone());
                json!({"kind":"Dokument kopplat","number":number,"reference":reference,"document":document})
            }
            Action::Correction {
                number,
                line_id,
                price,
                reference,
            } => {
                ensure(
                    (0..=100_000_000).contains(&price) && text(&reference),
                    "Ange bekräftat pris och källa.",
                )?;
                let l = self
                    .history
                    .orders
                    .iter_mut()
                    .find(|o| o.order_number == number)
                    .and_then(|o| o.lines.iter_mut().find(|l| l.line_id == line_id))
                    .ok_or("Okänd orderrad")?;
                let old = std::mem::replace(&mut l.unit_price_minor, price);
                json!({"kind":"Pris korrigerat","number":number,"line":line_id,"old":old,"price":price,"reference":reference})
            }
            Action::History {
                complete,
                eligible,
                uncut,
                stock,
                unavailable,
                note,
            } => {
                let h = &mut self.history;
                for (sku, q) in stock.iter().chain(&unavailable) {
                    ensure(
                        (0..=10000).contains(q) && demo(0).products.iter().any(|p| p.sku == *sku),
                        "Kontrollera artikel och mängd.",
                    )?;
                }
                for (sku, q) in &unavailable {
                    let bought: D = h
                        .orders
                        .iter()
                        .flat_map(|o| &o.lines)
                        .filter(|l| l.sku == *sku)
                        .map(|l| l.quantity)
                        .sum();
                    ensure(
                        D::from(*q) <= bought,
                        "Otillgänglig mängd överstiger beställt.",
                    )?;
                }
                ensure(
                    !stock.values().chain(unavailable.values()).any(|n| *n > 0) || text(&note),
                    "Dokumentera separat lager och bortfall utan dubbelräkning.",
                )?;
                let e = json!({"kind":"Orderhistorik granskad","complete":complete,"eligible":eligible,"uncut":uncut,"stock":stock,"unavailable":unavailable,"note":note});
                h.complete = complete;
                h.eligible = eligible;
                h.uncut = uncut;
                h.stock = stock;
                h.unavailable = unavailable;
                h.note = note;
                e
            }
            Action::Close {
                hours,
                material,
                reason,
            } => {
                ensure(
                    active
                        && hours >= D::ZERO
                        && hours <= D::from(10000)
                        && hours.scale() <= 6
                        && (0..=10_000_000_000).contains(&material)
                        && text(&reason),
                    "Ange utfall och förklaring.",
                )?;
                let v = &self.versions[n - 1];
                let a = &v.snapshot["calculation"];
                let labor = v
                    .job
                    .rules
                    .internal_labor_hour_minor
                    .map(|unit| amount(hours, unit));
                let direct = labor
                    .zip(a["fixed_cost_minor"].as_i64())
                    .map(|(l, f)| material + l + f);
                let balance = self
                    .base()
                    .and_then(|b| b.quote["sales_ex_vat_minor"].as_i64())
                    .zip(direct)
                    .map(|(price, cost)| price - cost);
                let hours_delta = a["labor_hours"]
                    .as_str()
                    .and_then(|s| s.parse::<D>().ok())
                    .map(|h| hours - h);
                let material_delta = a["material_cost_minor"].as_i64().map(|m| material - m);
                json!({"kind":"Avslutsnotering","revision":n,"accepted":self.accepted,"hours":hours,"material":material,"reason":reason,"outcome":{"hours_delta":hours_delta,"material_delta":material_delta,"labor":labor,"direct":direct,"balance":balance}})
            }
        };
        let mut e = event;
        e["at"] = json!(now);
        self.events.push(e);
        self.seq += 1;
        Ok(payload)
    }
}
fn validate_order(o: &Order) -> Result<()> {
    ensure(
        o.supplier_id == "DEMO-SUPPLIER"
            && identifier(&o.order_number)
            && text(&o.source_ref)
            && !o.lines.is_empty()
            && o.lines.len() <= 100,
        "Ange leverantör, ordernummer, källa och rader.",
    )?;
    let cat = demo(0);
    let mut ids = BTreeSet::new();
    for l in &o.lines {
        ensure(
            identifier(&l.line_id)
                && ids.insert(&l.line_id)
                && cat
                    .products
                    .iter()
                    .any(|p| p.sku == l.sku && p.order_unit == l.order_unit)
                && l.quantity > D::ZERO
                && l.quantity <= D::from(10000)
                && l.quantity.fract().is_zero()
                && (0..=100_000_000).contains(&l.unit_price_minor),
            "Kontrollera unikt rad-ID, artikel, orderenhet, helt antal och pris.",
        )?;
    }
    Ok(())
}
#[derive(Deserialize)]
struct CsvLine {
    supplier_id: String,
    order_number: String,
    project_id: String,
    currency: String,
    amount_basis: String,
    source_ref: String,
    line_id: String,
    sku: String,
    order_unit: String,
    quantity: D,
    unit_price_minor: i64,
}
pub fn parse_order(input: &str, project: &str) -> Result<Order> {
    let mut o: Option<Order> = None;
    for row in csv::Reader::from_reader(input.as_bytes()).deserialize::<CsvLine>() {
        let row = row.map_err(|_| "Kontrollera kolumner och tal i orderfilen.")?;
        let order = o.get_or_insert_with(|| Order {
            supplier_id: row.supplier_id.clone(),
            order_number: row.order_number.clone(),
            source_ref: row.source_ref.clone(),
            lines: vec![],
            documents: TextMap::new(),
            revision: 0,
        });
        ensure(
            row.project_id == project
                && row.currency == "SEK"
                && row.amount_basis == "purchase_ex_vat"
                && order.supplier_id == row.supplier_id
                && order.order_number == row.order_number
                && order.source_ref == row.source_ref,
            "Filen måste gälla ett projekt, en order, en källa och SEK exkl. moms.",
        )?;
        order.lines.push(Line {
            line_id: row.line_id,
            sku: row.sku,
            order_unit: row.order_unit,
            quantity: row.quantity,
            unit_price_minor: row.unit_price_minor,
        });
    }
    let order = o.ok_or("Tom fil")?;
    validate_order(&order)?;
    Ok(order)
}
#[derive(Deserialize)]
struct Price {
    sku: String,
    order_unit: String,
    price_unit: String,
    purchase_price_minor: i64,
    currency: String,
    amount_basis: String,
    source_ref: String,
}
pub fn parse_prices(input: &str, mut job: Job) -> Result<Job> {
    let mut seen = BTreeSet::new();
    for row in csv::Reader::from_reader(input.as_bytes()).deserialize::<Price>() {
        let row = row.map_err(|_| "Kontrollera kolumner i prisfilen.")?;
        let p = job
            .products
            .iter_mut()
            .find(|p| p.sku == row.sku)
            .ok_or("Okänd artikel")?;
        ensure(
            seen.insert(row.sku)
                && row.order_unit == p.order_unit
                && row.currency == "SEK"
                && row.amount_basis == "purchase_ex_vat"
                && text(&row.source_ref)
                && row.purchase_price_minor >= 0
                && (row.price_unit == p.order_unit
                    || matches!(
                        (p.role.as_str(), row.price_unit.as_str()),
                        ("floor", "m2") | ("skirting", "m")
                    )),
            "Kontrollera dubbletter, enheter, prisbas och källa.",
        )?;
        p.purchase_price_minor =
            (row.purchase_price_minor != 0).then_some(row.purchase_price_minor);
        p.price_unit = row.price_unit;
        p.source_ref = row.source_ref;
    }
    ensure(!seen.is_empty(), "Tom fil")?;
    job.price_reviewed = false;
    job.validate()?;
    Ok(job)
}

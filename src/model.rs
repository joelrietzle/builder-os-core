use rust_decimal::Decimal as D;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap as Map;

pub type Money = Option<i64>;
pub type Qty = Option<D>;
pub type TextMap = Map<String, String>;
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Room {
    pub id: String,
    pub length_m: Qty,
    pub width_m: Qty,
    pub dimensions_confirmed: bool,
    pub source_ref: String,
    pub skirting_segments_m: Vec<Qty>,
    pub skirting_cut_allowances_m: Vec<Qty>,
    pub skirting_cut_lengths_reviewed: bool,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Plan {
    pub rooms: Vec<Room>,
    pub pieces: i64,
    pub reviewer: String,
    pub reason: String,
    pub usable: Option<i64>,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Product {
    pub sku: String,
    pub name: String,
    pub role: String,
    pub order_unit: String,
    pub coverage_m2: Qty,
    pub length_m: Qty,
    pub purchase_price_minor: Money,
    pub price_unit: String,
    pub source_ref: String,
    pub integrated_acoustic_backing: Option<bool>,
    pub additional_foam_allowed: Option<bool>,
    pub conflict: Qty,
    #[serde(default)]
    pub decision: String,
}
#[derive(Deserialize, Serialize, Clone, PartialEq, Debug)]
pub struct Labor {
    pub id: String,
    pub basis: String,
    #[serde(alias = "hours")]
    pub hours_per_unit: Qty,
}
#[derive(Deserialize, Serialize, Clone, PartialEq, Debug)]
pub struct Fixed {
    pub id: String,
    pub cost_minor: Money,
    pub sales_minor: Money,
}
#[derive(Deserialize, Serialize, Clone, PartialEq, Debug)]
pub struct Rules {
    pub source_ref: String,
    pub material_markup: Qty,
    pub labor_sales_hour_minor: Money,
    pub internal_labor_hour_minor: Money,
    pub floor_waste_rate: Qty,
    pub skirting_splicing_allowed: bool,
    pub labor_rules: Vec<Labor>,
    pub fixed_lines: Vec<Fixed>,
    pub mounting_quantity: Qty,
    pub transition_quantity: Qty,
    pub demo_vat_rate: Qty,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Job {
    pub title: String,
    pub request: String,
    pub rooms: Vec<Room>,
    pub scope: TextMap,
    pub floor_sku: String,
    pub products: Vec<Product>,
    pub rules: Rules,
    pub price_book_id: String,
    pub rule_version: String,
    pub price_date: String,
    pub price_reviewed: bool,
    pub vat_reviewed: bool,
    pub compatible: bool,
    pub moisture_reviewed: bool,
    pub foam: bool,
    pub share: bool,
    pub plan: Option<Plan>,
    pub manual_price: Money,
    pub reason: String,
    pub extra_hours: Qty,
    pub disposition: String,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Line {
    pub line_id: String,
    pub sku: String,
    pub order_unit: String,
    pub quantity: D,
    pub unit_price_minor: i64,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Order {
    pub supplier_id: String,
    pub order_number: String,
    pub source_ref: String,
    pub lines: Vec<Line>,
    #[serde(default)]
    pub documents: TextMap,
    #[serde(default)]
    pub revision: usize,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct History {
    pub orders: Vec<Order>,
    pub complete: bool,
    pub eligible: bool,
    pub uncut: bool,
    pub stock: Map<String, i64>,
    pub unavailable: Map<String, i64>,
    pub note: String,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Version {
    pub job: Job,
    pub snapshot: Value,
    pub quote: Value,
    pub purchase: Value,
    pub revision: usize,
    pub reviewed_at: String,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Project {
    pub id: String,
    pub seq: i64,
    pub draft: Option<Job>,
    pub versions: Vec<Version>,
    pub accepted: Option<usize>,
    pub history: History,
    pub events: Vec<Value>,
}
impl Project {
    pub fn base(&self) -> Option<&Version> {
        self.accepted.and_then(|n| self.versions.get(n - 1))
    }
    pub fn current(&self) -> Option<&Job> {
        self.draft
            .as_ref()
            .or_else(|| self.versions.last().map(|v| &v.job))
    }
}
pub fn demo(n: usize) -> Job {
    let mut j: Value = serde_json::from_str::<Value>(include_str!(
        "../fixtures/projects_demo.json"
    ))
    .unwrap()["projects"][n]
        .take();
    let mut rules: Value =
        serde_json::from_str(include_str!("../fixtures/company_rules_demo.json")).unwrap();
    for id in ["FURNITURE", "PREP"] {
        rules["labor_rules"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":id,"basis":"fixed","hours":null}));
    }
    let cat: Value = serde_json::from_str(include_str!("../fixtures/catalog_demo.json")).unwrap();
    j.as_object_mut().unwrap().extend(json!({"title":"Vardagsrum","request":"Byte av klickgolv och socklar i torrt rum. Kunden flyttar möblerna.","products":cat["products"],"rules":rules,"price_date":"2026-12-13","price_reviewed":true,"vat_reviewed":true,"compatible":true,"moisture_reviewed":true,"foam":false,"share":false,"reason":"","disposition":"","extra_hours":"0"}).as_object().unwrap().clone());
    serde_json::from_value(j).unwrap()
}
impl Job {
    pub fn template(&self) -> Job {
        let mut j = self.clone();
        j.title.clear();
        j.request.clear();
        j.plan = None;
        j.reason.clear();
        j.disposition.clear();
        j.manual_price = None;
        j.extra_hours = Some(D::ZERO);
        j.compatible = false;
        j.moisture_reviewed = false;
        j.vat_reviewed = false;
        j.price_reviewed = false;
        j.foam = false;
        j.share = false;
        j.scope
            .insert("substrate_condition".into(), "unknown".into());
        j.scope
            .insert("additional_preparation".into(), "unknown".into());
        j.rooms = vec![Room {
            id: "Rum 1".into(),
            length_m: None,
            width_m: None,
            source_ref: String::new(),
            dimensions_confirmed: false,
            skirting_segments_m: vec![None; 4],
            skirting_cut_allowances_m: vec![None; 4],
            skirting_cut_lengths_reviewed: false,
        }];
        j
    }
    // Guard the arithmetic envelope and the fixed system identities before calculating.
    pub fn validate(&self) -> Result<(), String> {
        let template = demo(0);
        let r = &self.rules;
        let bounded = |x: Qty, max: i64| {
            x.is_none_or(|v| v >= D::ZERO && v <= D::from(max) && v.scale() <= 6)
        };
        let price = |x: Money| x.is_none_or(|v| (0..=100_000_000).contains(&v));
        if !(1..=3).contains(&self.rooms.len())
            || self.rooms.iter().any(|room| {
                room.skirting_segments_m.len() > 50
                    || room.skirting_segments_m.len() != room.skirting_cut_allowances_m.len()
                    || !bounded(room.length_m, 50)
                    || !bounded(room.width_m, 50)
                    || room
                        .skirting_segments_m
                        .iter()
                        .chain(&room.skirting_cut_allowances_m)
                        .any(|x| !bounded(*x, 50))
            })
        {
            return Err("Kontrollera rum och sträckor (1–3 rum, högst 50 m per mått).".into());
        }
        if !self.scope.keys().eq(template.scope.keys())
            || !self.scope.iter().all(|(k, v)| {
                matches!(
                    v.as_str(),
                    "included" | "excluded" | "customer_handles" | "unknown"
                ) || template.scope[k] == *v
            })
            || !matches!(self.floor_sku.as_str(), "000FLOOR-A" | "000FLOOR-B")
        {
            return Err("Kontrollera golv och arbetsmoment.".into());
        }
        if self.products.len() != template.products.len()
            || self.products.iter().zip(template.products).any(|(a, b)| {
                a.sku != b.sku
                    || a.order_unit != b.order_unit
                    || a.name != b.name
                    || a.role != b.role
                    || a.length_m != b.length_m
                    || a.integrated_acoustic_backing != b.integrated_acoustic_backing
                    || a.additional_foam_allowed != b.additional_foam_allowed
                    || !price(a.purchase_price_minor)
                    || !bounded(a.coverage_m2, 20)
                    || !bounded(a.conflict, 20)
                    || a.coverage_m2
                        .is_some_and(|x| x > D::ZERO && x < D::new(1, 1))
            })
        {
            return Err(
                "Kontrollera artikelidentitet, pris, enhet och täckning (0,1–20 m²).".into(),
            );
        }
        if !r.labor_rules.iter().map(|x| (&x.id, &x.basis)).eq(template
            .rules
            .labor_rules
            .iter()
            .map(|x| (&x.id, &x.basis)))
            || !r.fixed_lines.iter().map(|x| &x.id).eq(template
                .rules
                .fixed_lines
                .iter()
                .map(|x| &x.id))
            || r.labor_rules
                .iter()
                .any(|x| !bounded(x.hours_per_unit, 100))
            || r.fixed_lines
                .iter()
                .any(|x| !price(x.cost_minor) || !price(x.sales_minor))
            || !price(r.labor_sales_hour_minor)
            || !price(r.internal_labor_hour_minor)
            || !price(self.manual_price)
            || !bounded(self.extra_hours, 1000)
            || !bounded(r.floor_waste_rate, 1)
            || !bounded(r.material_markup, 5)
            || !bounded(r.demo_vat_rate, 1)
            || !bounded(r.transition_quantity, 1000)
            || !bounded(r.mounting_quantity, 1000)
            || self.plan.as_ref().is_some_and(|p| {
                !(1..=10000).contains(&p.pieces)
                    || p.usable.is_some_and(|n| !(0..=10000).contains(&n))
            })
        {
            return Err("Kontrollera firmaregler, antal, timmar och prisintervall.".into());
        }
        Ok(())
    }
}

//! Track B. No Job from the client, database access, consent or transaction capabilities.
//! All sizes are integral mm, mm², ml or counts. Amounts are customer öre.
use super::{Error, bad, intake};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const BOOK: &str = include_str!("../../fixtures/interior-v1.json");
const VERSION: &str = "interior-1";
#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
struct Room {
    version: String,
    length: u64,
    width: u64,
    height: u64,
    door_width: u64,
    door_height: u64,
    windows: u64,
    window_width: u64,
    window_height: u64,
    substrate: String,
    checked: bool,
    shade: String,
    floor: String,
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
struct Product {
    sku: String,
    name: String,
    role: String,
    unit: String,
    size: u64,
    source: String,
    #[serde(default)]
    shade: String,
    #[serde(default)]
    batch: String,
    stock: Option<u64>,
    price: Option<u64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Book {
    id: String,
    version: String,
    issued: String,
    synthetic: bool,
    basis: String,
    substrate: String,
    coats: u64,
    coverage_min: u64,
    coverage_max: u64,
    reserve_pct: u64,
    interval_h: u64,
    work_per_m2: u64,
    freight: u64,
    disposal: u64,
    products: Vec<Product>,
}
// Edges name required roles, not invoice lines: shared dependencies resolve once.
type Graph = &'static [(&'static str, &'static [&'static str])];
const PAINT: Graph = &[
    ("finish", &["mask", "tools"]),
    ("mask", &["cover"]),
    ("tools", &["cover"]),
    ("cover", &[]),
];
const FLOOR: Graph = &[
    ("floor", &["skirting", "transition", "mounting"]),
    ("skirting", &["mounting"]),
    ("mounting", &[]),
    ("transition", &[]),
];
fn dependencies(graph: Graph) -> Result<Vec<&'static str>, Error> {
    let mut order = vec![];
    while order.len() < graph.len() {
        let Some((role, _)) = graph
            .iter()
            .find(|(r, deps)| !order.contains(r) && deps.iter().all(|d| order.contains(d)))
        else {
            return Err(bad("Ogiltiga eller cirkulära materialberoenden."));
        };
        order.push(*role);
    }
    Ok(order)
}
// Compatibility includes the order unit and pack basis. A roll of tape cannot replace a roll of protection.
fn lines(
    graph: Graph,
    products: &[Product],
    demand: &BTreeMap<String, u64>,
) -> Result<Vec<Value>, Error> {
    let mut result = vec![];
    let mut seen = BTreeSet::new();
    for role in dependencies(graph)? {
        let before = result.len();
        for p in products.iter().filter(|p| p.role == role) {
            let Some(&qty) = demand.get(&p.sku) else {
                continue;
            };
            let unit = match role {
                "floor" => "pack",
                "skirting" | "transition" => "piece",
                "mounting" | "tools" => "kit",
                "finish" => "can",
                "mask" | "cover" => "roll",
                _ => return Err(bad("Okänd artikelroll.")),
            };
            if qty == 0
                || p.sku.trim().is_empty()
                || p.size == 0
                || p.unit != unit
                || p.source.trim().is_empty()
                || p.name.trim().is_empty()
                || !seen.insert(&p.sku)
            {
                return Err(bad("Kontrollera artikel, enhet, förpackning och källa."));
            }
            if p.stock.is_some_and(|s| s < qty) {
                return Err(bad(format!("Otillräckligt testlager: {}.", p.sku)));
            }
            let size_unit = match role {
                "floor" | "cover" => "mm2",
                "skirting" | "mask" => "mm",
                "finish" => "ml",
                _ => "count",
            };
            result.push(json!({
                "sku":p.sku, "name":p.name, "role":p.role, "unit":p.unit,
                "quantity":qty, "source":p.source, "batch":p.batch,
                "size":p.size, "size_unit":size_unit, "amount":p.price.map(|v|qty*v)
            }));
        }
        if result.len() == before {
            return Err(bad(format!("Obligatorisk materialroll saknas: {role}.")));
        }
    }
    if seen.len() != demand.len() {
        return Err(bad("Okänd artikel eller blandade materialfamiljer."));
    }
    Ok(result)
}
pub fn check_geometry(value: Value) -> Result<(), Error> {
    let room: Room = serde_json::from_value(value).map_err(|_| bad("Kontrollera rummets mått."))?;
    room.validate()
}
impl Room {
    fn validate(&self) -> Result<(), Error> {
        let r = self;
        if r.version != VERSION
            || !matches!(r.shade.as_str(), "white" | "linen")
            || !matches!(r.floor.as_str(), "none" | "A" | "B")
        {
            return Err(bad("Kontrollera version, kulör och separat golvval."));
        }
        if !r.checked || r.substrate != "matte" {
            return Err(bad(
                "Behöver fackbedömning. Endast torra, hela, ljusa mattmålade innerväggar utan förarbete i testet.",
            ));
        }
        if !(1000..=12000).contains(&r.length)
            || !(1000..=12000).contains(&r.width)
            || !(2100..=3200).contains(&r.height)
        {
            return Err(bad("Ange väggar 1–12 m och takhöjd 2,1–3,2 m."));
        }
        if !(600..=1500).contains(&r.door_width)
            || r.door_width >= r.width
            || !(1800..r.height).contains(&r.door_height)
        {
            return Err(bad(
                "Kontrollera dörrmåtten. En hörndörr på breddväggen ska rymmas under taket.",
            ));
        }
        if r.windows > 3
            || (r.windows == 0 && (r.window_width != 0 || r.window_height != 0))
            || (r.windows > 0
                && (!(300..=3000).contains(&r.window_width)
                    || !(300..r.height).contains(&r.window_height)
                    || r.windows * r.window_width >= r.length))
        {
            return Err(bad(
                "Kontrollera fönstermåtten. Högst tre lika fönster på en längdvägg.",
            ));
        }
        Ok(())
    }
}
fn brief(r: &Room) -> intake::Brief {
    let metres = |n: u64| {
        rust_decimal::Decimal::new(n as i64, 3)
            .normalize()
            .to_string()
    };
    intake::Brief {
        text: "Golv i torrt rum".into(),
        floor: r.floor.clone(),
        length: metres(r.length),
        width: metres(r.width),
        opening: metres(r.door_width),
        site: "A".into(),
        window: "am".into(),
        removal: "company".into(),
        disposal: "company".into(),
        ..Default::default()
    }
}
pub fn execution_brief(report: &Value) -> Result<intake::Brief, Error> {
    let room: Room =
        serde_json::from_value(report["room"].clone()).map_err(|_| bad("Rumsprofil saknas."))?;
    let mut b = brief(&room);
    b.studio_budget = Some(0);
    Ok(b)
}
fn floor_estimate(r: &Room) -> Result<Value, Error> {
    if r.floor == "none" {
        return Ok(Value::Null);
    }
    let b = brief(r);
    let j = intake::job(&b)?;
    let plan = intake::estimate(&j, &b)?;
    let err = || bad("Kontrollera golvkatalogen.");
    let mut products = vec![];
    let mut demand = BTreeMap::new();
    for line in plan["route"]["lines"].as_array().ok_or_else(err)? {
        let p = j
            .products
            .iter()
            .find(|p| line["sku"] == p.sku)
            .ok_or_else(err)?;
        if line["unit"] != p.order_unit || (p.role == "floor" && j.floor_sku != p.sku) {
            return Err(err());
        }
        let size = match p.role.as_str() {
            "floor" => u64::try_from(
                p.coverage_m2.ok_or_else(err)? * rust_decimal::Decimal::from(1_000_000),
            )
            .map_err(|_| err())?,
            "skirting" => {
                u64::try_from(p.length_m.ok_or_else(err)? * rust_decimal::Decimal::from(1000))
                    .map_err(|_| err())?
            }
            _ => 1,
        };
        products.push(Product {
            sku: p.sku.clone(),
            role: p.role.clone(),
            name: p.name.clone(),
            unit: p.order_unit.clone(),
            source: p.source_ref.clone(),
            size,
            shade: String::new(),
            batch: String::new(),
            stock: None,
            price: None,
        });
        demand.insert(p.sku.clone(), line["quantity"].as_u64().ok_or_else(err)?);
    }
    let route = &plan["route"];
    let fit = super::logistics::studio_fit(route, &r.floor, intake::today());
    Ok(
        json!({"id":"floor-v4","graph":FLOOR,"lines":lines(FLOOR,&products,&demand)?,
        "total":plan["total"],"available":route["available"],"area_mm2":r.length*r.width,
        "fit":fit,"depot":route["depot"]}),
    )
}
fn estimate(r: &Room, b: &Book) -> Result<Value, Error> {
    r.validate()?;
    let evidence =
        || bad("Testkatalogen saknar giltiga källor, priser eller kompatibla förpackningar.");
    if !b.synthetic
        || b.version != VERSION
        || b.id != "SYN-WALL-1"
        || b.issued != "2026-12-15"
        || b.basis != "SEK_sales_ex_vat_minor"
        || b.substrate != r.substrate
        || b.coats != 2
        || b.interval_h != 6
        || b.coverage_min != 8
        || b.coverage_max != 10
        || b.reserve_pct != 10
        || [b.freight, b.disposal, b.work_per_m2]
            .iter()
            .any(|n| !(1..=1_000_000).contains(n))
    {
        return Err(evidence());
    }
    let mut products = BTreeMap::new();
    for p in &b.products {
        // The v1 manifest is closed. A valid-looking reference for another
        // product family is not evidence for this one.
        let source = match p.sku.as_str() {
            "W-W10" | "W-W25" => "SYN-WHITE-1",
            "W-L10" | "W-L25" => "SYN-LINEN-1",
            "W-TAPE" => "SYN-MASK-1",
            "W-COVER" => "SYN-COVER-1",
            "W-KIT" => "SYN-TOOLS-1",
            _ => return Err(evidence()),
        };
        if !matches!(p.price, Some(1..=1_000_000))
            || !matches!(p.stock, Some(0..=100))
            || p.source != source
            || products.insert(&p.sku, p).is_some()
        {
            return Err(evidence());
        }
    }
    let get = |sku: &str, role: &str, size: u64| {
        products
            .get(&sku.to_string())
            .copied()
            .filter(|p| p.role == role && p.size == size)
            .ok_or_else(evidence)
    };
    let (a, z) = if r.shade == "white" {
        ("W-W10", "W-W25")
    } else {
        ("W-L10", "W-L25")
    };
    let big = get(a, "finish", 10000)?;
    let small = get(z, "finish", 2500)?;
    if big.shade != r.shade
        || small.shade != r.shade
        || big.batch.trim().is_empty()
        || big.batch != small.batch
        || big.unit != "can"
        || small.unit != "can"
    {
        return Err(bad(
            "Kulör, parti eller enhet stämmer inte. Blanda inte partier.",
        ));
    }
    let perimeter = 2 * (r.length + r.width);
    let gross = perimeter * r.height;
    let openings = r.door_width * r.door_height + r.windows * r.window_width * r.window_height;
    let net = gross - openings;
    // mm² / 1e6 * coats * (100+reserve)/100 / coverage * 1000 ml. Round only once.
    let ml = |coverage: u64| (net * b.coats * (100 + b.reserve_pct)).div_ceil(100_000 * coverage);
    let need = ml(b.coverage_min);
    let (cost, volume, large, little) = (0..=big.stock.unwrap())
        .filter_map(|n| {
            let m = need.saturating_sub(n * big.size).div_ceil(small.size);
            (m <= small.stock.unwrap()).then(|| {
                (
                    n * big.price.unwrap() + m * small.price.unwrap(),
                    n * big.size + m * small.size,
                    n,
                    m,
                )
            })
        })
        .min()
        .ok_or(bad("Testlagret räcker inte för hela väggytan i ett parti."))?;
    let tape =
        2 * perimeter + 2 * r.door_height + 2 * r.windows * (r.window_width + r.window_height);
    let mut demand = BTreeMap::new();
    for (p, n) in [
        (big, large),
        (small, little),
        (get("W-TAPE", "mask", 50000)?, tape.div_ceil(50000)),
        (
            get("W-COVER", "cover", 25000000)?,
            (r.length * r.width).div_ceil(25000000),
        ),
        (get("W-KIT", "tools", 1)?, 1),
    ] {
        if n > 0 {
            demand.insert(p.sku.clone(), n);
        }
    }
    let parts = lines(PAINT, &b.products, &demand)?;
    let materials: u64 = parts.iter().map(|p| p["amount"].as_u64().unwrap()).sum();
    let work = (net * b.work_per_m2 + 500000) / 1000000;
    let base = materials + work + b.freight + b.disposal;
    let vat = (base + 2) / 4;
    let floor = floor_estimate(r)?;
    let report = json!({"version":VERSION,"synthetic":true,"orderable":false,"room":r,"floor":floor,
        "wall":{"id":b.id,"issued":b.issued,"graph":PAINT,"lines":parts,"gross_mm2":gross,"openings_mm2":openings,"net_mm2":net,"coverage":[b.coverage_min,b.coverage_max],"coats":b.coats,"interval_h":b.interval_h,"reserve_pct":b.reserve_pct,"min_ml":ml(b.coverage_max),"required_ml":need,"packed_ml":volume,"paint":cost,"tape_mm":tape,"materials":materials,"work_rate":b.work_per_m2,"work":work,"freight":b.freight,"disposal":b.disposal,"net":base,"vat":vat,"total":base+vat}});
    Ok(report)
}
pub fn preview(input: &Value) -> Result<Value, Error> {
    let room: Room = serde_json::from_value(input.clone())
        .map_err(|_| bad("Ofullständig rumsprofil. Använd millimeter och välj alla villkor."))?;
    let book: Book =
        serde_json::from_str(BOOK).map_err(|_| bad("Testkatalogen kan inte läsas."))?;
    estimate(&room, &book)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn case() -> Room {
        serde_json::from_value(json!({"version":"interior-1","length":5000,"width":4000,"height":2500,"door_width":1000,"door_height":2100,"windows":1,"window_width":1500,"window_height":1200,"substrate":"matte","checked":true,"shade":"white","floor":"A"})).unwrap()
    }
    fn book() -> Book {
        serde_json::from_str(BOOK).unwrap()
    }
    #[test]
    fn distinct_prices_and_areas() {
        let v = estimate(&case(), &book()).unwrap();
        let w = &v["wall"];
        assert_eq!(w["gross_mm2"], 45_000_000);
        assert_eq!(w["openings_mm2"], 3_900_000);
        assert_eq!(w["net_mm2"], 41_100_000);
        assert_eq!(w["required_ml"], 11303);
        assert_eq!(w["packed_ml"], 12500);
        assert_eq!(w["materials"], 164200);
        assert_eq!(w["work"], 595950);
        assert_eq!(w["total"], 1016438);
        assert_eq!(v["floor"]["total"], 1972250);
        assert_eq!(v["floor"]["lines"].as_array().unwrap().len(), 4);
        assert_eq!(v["orderable"], false);
        assert!(v.get("total").is_none());
        let mut r = case();
        r.floor = "B".into();
        let other = estimate(&r, &book()).unwrap();
        assert_eq!(other["floor"]["total"], 2294750);
        assert_eq!(other["wall"], *w);
        r.floor = "none".into();
        assert!(estimate(&r, &book()).unwrap()["floor"].is_null());
    }
    #[test]
    fn graph_unique_closed_and_acyclic() {
        assert_eq!(
            dependencies(PAINT).unwrap(),
            ["cover", "mask", "tools", "finish"]
        );
        assert!(dependencies(&[("a", &["b"]), ("b", &["a"])]).is_err());
        assert!(dependencies(&[("a", &["x"])]).is_err());
        let b = book();
        let mut d = b
            .products
            .iter()
            .map(|p| (p.sku.clone(), 1))
            .collect::<BTreeMap<_, _>>();
        d.insert("000MOUNT".into(), 1);
        assert!(lines(PAINT, &b.products, &d).is_err());
    }
    #[test]
    fn no_incomplete_evidence_or_mixed_batch() {
        for i in 0..16 {
            let mut b = book();
            match i {
                0 => b.products[0].batch.clear(),
                1 => b.products[1].batch = "V02".into(),
                2 => b.products[1].price = None,
                3 => b.products[4].source.clear(),
                4 => b.products[6].stock = None,
                5 => b.products[5].unit = "can".into(),
                6 => b.products[4].size = 1000,
                7 => b.products[0].shade = "linen".into(),
                8 => {
                    b.products.pop();
                }
                9 => b.products.push(b.products[0].clone()),
                10 => b.synthetic = false,
                11 => b.products[4].stock = Some(0),
                12 => b.products[0].source = "SYN-LINEN-1".into(),
                13 => b.products[3].sku = "000FLOOR-A".into(),
                14 => {
                    b.products[0].batch = " ".into();
                    b.products[1].batch = " ".into();
                }
                _ => b.version = "old".into(),
            };
            assert!(estimate(&case(), &b).is_err(), "{i}");
        }
    }
    #[test]
    fn whole_cans_optimised_under_stock() {
        let mut b = book();
        b.products[0].stock = Some(0);
        let v = estimate(&case(), &b).unwrap();
        assert_eq!(v["wall"]["paint"], 144500);
        b.products[1].stock = Some(4);
        assert!(estimate(&case(), &b).is_err());
    }
    #[test]
    fn unknown_input_cannot_become_authority() {
        for (k, v) in [
            ("version", json!("interior-2")),
            ("signature", json!(true)),
            ("substrate", json!("wet")),
            ("checked", json!(false)),
            ("windows", json!(0)),
            ("window_width", json!(5000)),
            ("height", json!(2100)),
            ("length", json!(u64::MAX)),
            ("floor", json!("W-W10")),
        ] {
            let mut r = json!(case());
            r[k] = v;
            assert!(preview(&r).is_err(), "{k}");
        }
    }
}

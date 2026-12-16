use crate::model::*;
use rust_decimal::{Decimal as D, RoundingStrategy, prelude::ToPrimitive};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub fn amount(q: D, unit: i64) -> i64 {
    (q * D::from(unit))
        .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
        .to_i64()
        .unwrap()
}
fn ceil(q: D, u: D) -> i64 {
    (q / u).ceil().to_i64().unwrap()
}
pub fn segment(net: D, extra: D, stock: D) -> i64 {
    ceil(net + extra, stock)
}
fn positive(q: Qty) -> Qty {
    q.filter(|v| *v > D::ZERO)
}
fn units(q: Qty) -> Money {
    positive(q).filter(|v| v.fract().is_zero())?.to_i64()
}
fn area(room: &Room) -> Qty {
    Some(positive(room.length_m)? * positive(room.width_m)?)
}
fn total(a: Money, b: Money, c: Money) -> Money {
    Some(a? + b? + c?)
}
fn diff(a: Money, b: Money) -> Money {
    Some(a? - b?)
}
fn norm(p: &Product, coverage: Qty) -> Money {
    let price = p.purchase_price_minor?;
    if p.order_unit == p.price_unit {
        Some(price)
    } else {
        match (p.role.as_str(), p.price_unit.as_str()) {
            ("floor", "m2") => Some(amount(coverage?, price)),
            ("skirting", "m") => Some(amount(p.length_m?, price)),
            _ => None,
        }
    }
}
pub const WORK: [(&str, &str); 7] = [
    ("SETUP", "setup_and_protection"),
    ("REMOVE", "known_floor_and_skirting_removal"),
    ("LAY", "floor_laying"),
    ("SKIRT", "skirting"),
    ("FINISH", "cleanup"),
    ("FURNITURE", "furniture"),
    ("PREP", "additional_preparation"),
];
fn cuts_changed(a: &[Room], b: &[Room]) -> bool {
    a.len() != b.len()
        || a.iter().zip(b).any(|(x, y)| {
            x.skirting_segments_m != y.skirting_segments_m
                || x.skirting_cut_allowances_m != y.skirting_cut_allowances_m
        })
}
fn issue(map: &mut TextMap, code: &str, message: &str) {
    map.insert(code.into(), message.into());
}

/// Inputs have passed Job::validate. No prices or document states are inferred from text.
pub fn calculate(j: &Job, h: &History, base: Option<&Version>) -> Value {
    let mut blocks = TextMap::new();
    let mut questions = TextMap::new();
    let mut warnings = TextMap::new();
    let r = &j.rules;
    let included = |s: &str| j.scope[s] == "included";
    if j.title.trim().is_empty() {
        issue(&mut blocks, "title", "Vad heter projektet?")
    }
    for (k, v) in &j.scope {
        if v == "unknown" {
            issue(
                &mut blocks,
                k,
                "Vem ansvarar för momentet? Välj omfattning.",
            )
        }
    }
    if !included("floor_laying") || !included("skirting") {
        issue(
            &mut blocks,
            "scope",
            "Den här mallen kräver både golvläggning och socklar.",
        )
    }
    if j.scope["substrate_condition"] != "reviewed_fixture_suitable" || !j.compatible {
        issue(
            &mut blocks,
            "system",
            "Har en yrkesperson granskat torrt rum, undergolv, valt golvsystem, tillbehör och spill?",
        )
    }
    if !j.moisture_reviewed {
        issue(
            &mut blocks,
            "moisture",
            "Är separat fuktskydd bedömt som obehövligt? Annars krävs annat system.",
        )
    }
    if !j.price_reviewed
        || j.price_book_id.trim().is_empty()
        || j.rule_version.trim().is_empty()
        || r.source_ref.trim().is_empty()
        || j.price_date.parse::<chrono::NaiveDate>().is_err()
    {
        issue(
            &mut blocks,
            "prices",
            "Bekräfta prislista, datum, källa och firmans regler exkl. moms.",
        )
    }
    if !j.vat_reviewed || r.demo_vat_rate.is_none() {
        issue(&mut blocks, "vat", "Vilken moms och prisbas har granskats?")
    }
    let floor = j.products.iter().find(|p| p.sku == j.floor_sku).unwrap();
    if j.foam && floor.additional_foam_allowed != Some(true) {
        issue(
            &mut blocks,
            "extra_acoustic_underlay_incompatible_with_fixture_floor",
            "Extra foam krockar med integrerad baksida. Ta bort tillvalet eller byt system.",
        )
    }
    let net: Qty = j.rooms.iter().map(area).sum();
    let required = |a: Qty| Some(a? * (D::ONE + r.floor_waste_rate?));
    let req = required(net);
    if j.rooms.iter().any(|room| {
        !room.dimensions_confirmed || room.source_ref.trim().is_empty() || room.id.trim().is_empty()
    }) || net.is_none()
    {
        issue(
            &mut blocks,
            "measure",
            "Ange rumsnamn, positiva mått och källa. Bekräfta varje rum.",
        )
    }
    if r.floor_waste_rate.is_none() {
        issue(
            &mut blocks,
            "waste",
            "Vilket spill har granskats för produkten?",
        )
    }
    let conflict = floor.conflict.is_some()
        && floor.conflict != floor.coverage_m2
        && floor.decision.trim().is_empty();
    let coverage = if conflict {
        issue(
            &mut blocks,
            "unresolved_product_fact_conflict",
            "Två källor anger olika täckning. Ange gällande värde och motivera valet.",
        );
        None
    } else {
        positive(floor.coverage_m2)
    };
    if coverage.is_none() && !conflict {
        issue(
            &mut blocks,
            "missing_coverage_per_package",
            "Hur många m² täcker ett paket enligt granskad källa?",
        )
    }
    let packs = coverage.and_then(|c| {
        if j.share {
            req.map(|q| ceil(q, c))
        } else {
            j.rooms
                .iter()
                .map(|room| required(area(room)).map(|q| ceil(q, c)))
                .sum()
        }
    });
    let stock = j.products[2].length_m.unwrap();
    let skirt_net: Qty = j
        .rooms
        .iter()
        .flat_map(|x| &x.skirting_segments_m)
        .map(|q| positive(*q))
        .sum();
    let mut cuts = vec![];
    let mut splice = false;
    for room in &j.rooms {
        if room.skirting_segments_m.is_empty() || !room.skirting_cut_lengths_reviewed {
            issue(
                &mut blocks,
                "cuts",
                "Bekräfta nettosträckor, avdrag och kap-/anslutningstillägg per rum.",
            )
        }
        for (n, a) in room
            .skirting_segments_m
            .iter()
            .zip(&room.skirting_cut_allowances_m)
        {
            let cut = positive(*n).zip(*a).map(|(n, a)| {
                splice |= n + a > stock;
                (n + a, segment(n, a, stock))
            });
            cuts.push(cut);
        }
    }
    let cut_total: Qty = cuts.iter().map(|v| v.map(|c| c.0)).sum();
    let conservative: Money = cuts.iter().map(|v| v.map(|c| c.1)).sum();
    if cut_total.is_none() || cuts.is_empty() {
        issue(
            &mut blocks,
            "allowance",
            "Vilket tillägg gäller per sträcka? Ange även 0 uttryckligen.",
        )
    }
    if splice && !r.skirting_splicing_allowed {
        issue(
            &mut blocks,
            "splice",
            "Sträcka över handelslängd. Är skarvning tillåten?",
        )
    }
    let mut pieces = conservative;
    let mut usable = None;
    if let Some(plan) = &j.plan {
        if cuts_changed(&plan.rooms, &j.rooms)
            || plan.reason.trim().is_empty()
            || plan.reviewer.trim().is_empty()
            || cut_total.is_none_or(|m| D::from(plan.pieces) * stock < m)
        {
            issue(
                &mut blocks,
                "stale_cutplan",
                "Granska ny kapplan, total längd, skäl och granskare eller välj den konservativa mängden.",
            )
        } else {
            pieces = Some(plan.pieces);
            usable = plan.usable
        }
    }
    if r.labor_sales_hour_minor.is_none() {
        issue(
            &mut blocks,
            "hour_price",
            "Vilket timpris gäller för kunden?",
        )
    }
    if r.material_markup.is_none() {
        issue(&mut blocks, "markup", "Vilket materialpåslag gäller?")
    }
    let mut sale_lines = vec![];
    let mut work = vec![];
    let mut labor = Some(D::ZERO);
    let mut labor_sales = Some(0);
    let mut internal = Some(0);
    for (id, key) in WORK.into_iter().chain([("EXTRA", "manual")]) {
        let hours = if id == "EXTRA" {
            j.extra_hours
        } else {
            if !included(key) {
                continue;
            }
            let rule = r.labor_rules.iter().find(|x| x.id == id).unwrap();
            let factor = match rule.basis.as_str() {
                "floor_net_m2" => net,
                "skirting_net_m" => skirt_net,
                _ => Some(D::ONE),
            };
            factor.zip(rule.hours_per_unit).map(|(q, k)| q * k)
        };
        if hours.is_none() {
            issue(
                &mut blocks,
                id,
                "Kontrollera mått och ange firmans arbetstid för momentet.",
            )
        }
        if id == "EXTRA" && hours == Some(D::ZERO) {
            continue;
        }
        let line = hours
            .zip(r.labor_sales_hour_minor)
            .map(|(h, p)| amount(h, p));
        let cost = hours
            .zip(r.internal_labor_hour_minor)
            .map(|(h, p)| amount(h, p));
        labor_sales = total(labor_sales, line, Some(0));
        internal = total(internal, cost, Some(0));
        labor = labor.zip(hours).map(|(a, b)| a + b);
        work.push(json!({"id":id,"hours":hours,"cost":cost,"sales":line}));
        sale_lines.push(json!({"id":id,"amount":line}));
    }
    if r.internal_labor_hour_minor.is_none() {
        issue(
            &mut warnings,
            "internal",
            "Fullständig kostnadsbild saknas: intern timkostnad.",
        )
    }
    if (j.manual_price.is_some() || j.extra_hours > Some(D::ZERO)) && j.reason.trim().is_empty() {
        issue(
            &mut blocks,
            "manual",
            "Ange skäl för manuellt pris eller extra timmar.",
        )
    }
    let mut fixed = Some(0);
    let mut fixed_sales = Some(0);
    for f in &r.fixed_lines {
        if included(&f.id.to_lowercase()) {
            if f.sales_minor.is_none() {
                issue(
                    &mut blocks,
                    &f.id,
                    "Ange försäljningspris för den fasta posten.",
                )
            }
            fixed = total(fixed, f.cost_minor, Some(0));
            fixed_sales = total(fixed_sales, f.sales_minor, Some(0));
            sale_lines.push(json!({"id":f.id,"amount":f.sales_minor}));
            if f.cost_minor.is_none() {
                issue(
                    &mut warnings,
                    &f.id,
                    "Vilken direkt kostnad gäller? Prognosen är ofullständig.",
                )
            }
        }
    }
    let mut bought = BTreeMap::<String, i64>::new();
    let mut actual = 0;
    for line in h.orders.iter().flat_map(|o| &o.lines) {
        *bought.entry(line.sku.clone()).or_default() += line.quantity.to_i64().unwrap();
        actual += amount(line.quantity, line.unit_price_minor)
    }
    if !h.complete || !h.eligible {
        issue(
            &mut questions,
            "incomplete_order_history",
            if bought.is_empty() {
                "Har du beställt material till jobbet redan? Bekräfta historiken före kompletteringsförslag."
            } else {
                "Bekräfta samtliga relevanta order och deras tilldelning."
            },
        )
    }
    let mut disposition = false;
    let mut reduced = false;
    if let Some(v) = base {
        let old = &v.job;
        disposition = old.floor_sku != j.floor_sku;
        reduced = net
            < v.snapshot["calculation"]["net_area_m2"]
                .as_str()
                .and_then(|s| s.parse().ok())
            || skirt_net
                < v.snapshot["calculation"]["skirting_net_m"]
                    .as_str()
                    .and_then(|s| s.parse().ok())
            || old
                .scope
                .iter()
                .any(|(k, v)| v == "included" && !included(k))
            || r.transition_quantity < old.rules.transition_quantity
            || r.mounting_quantity < old.rules.mounting_quantity;
        if (old.rules.labor_sales_hour_minor != r.labor_sales_hour_minor
            || old.rules.material_markup != r.material_markup
            || old.rules.labor_rules != r.labor_rules
            || old
                .rules
                .fixed_lines
                .iter()
                .zip(&r.fixed_lines)
                .any(|(a, b)| a.sales_minor != b.sales_minor)
            || old.rules.demo_vat_rate != r.demo_vat_rate
            || old.manual_price.is_some() && j.manual_price != old.manual_price)
            && j.reason.trim().is_empty()
        {
            issue(
                &mut blocks,
                "repricing",
                "Bekräfta och motivera ändrade försäljningsregler separat.",
            )
        }
    }
    // Carry all known commercial prices, not a later revision's procurement prices.
    let mut commercial_units = BTreeMap::new();
    let commercial_book = base
        .and_then(|v| v.snapshot["commercial_book"].as_str())
        .unwrap_or(&j.price_book_id);
    for p in &j.products {
        if let Some(price) = base
            .and_then(|v| v.snapshot["commercial_units"][&p.sku].as_i64())
            .or_else(|| norm(p, p.coverage_m2))
        {
            commercial_units.insert(p.sku.clone(), price);
        }
    }
    let mut materials = vec![];
    let mut mat = Some(0);
    let mut mat_sales = Some(0);
    let mut remaining = Some(0);
    let mut has_stock = false;
    for (i, p) in j.products.iter().enumerate() {
        let ordered = *bought.get(&p.sku).unwrap_or(&0);
        let allocated = *h.stock.get(&p.sku).unwrap_or(&0);
        let lost = *h.unavailable.get(&p.sku).unwrap_or(&0);
        let selected = match i {
            0 | 1 => p.sku == j.floor_sku,
            4 => included("transitions"),
            5 => j.foam,
            _ => true,
        };
        if !selected && ordered + allocated == 0 {
            continue;
        }
        if !selected && i < 2 {
            disposition = true
        }
        let count = if !selected {
            Some(0)
        } else {
            match i {
                0 | 1 => packs,
                2 => pieces,
                3 => units(r.mounting_quantity),
                4 => units(r.transition_quantity),
                _ => Some(1),
            }
        };
        if selected && count.is_none() && (3..=4).contains(&i) {
            issue(
                &mut blocks,
                &p.sku,
                "Hur många hela tillbehör krävs? Ange en granskad mängd.",
            )
        }
        let unit = norm(p, if selected { coverage } else { p.coverage_m2 });
        if selected && (unit.is_none() || p.source_ref.trim().is_empty()) {
            issue(
                &mut blocks,
                "missing_material_price_for_current_sales_policy",
                &format!(
                    "{}: vilket inköpspris, vilken enhet och källa gäller?",
                    p.sku
                ),
            )
        }
        if selected
            && i < 2
            && ordered > 0
            && base.is_some_and(|v| v.job.products[i].coverage_m2 != p.coverage_m2)
        {
            issue(
                &mut blocks,
                "package_changed",
                "Ändrad förpackning för beställd artikel. Kontrollera identitet och återställ verifierad täckning innan nettning.",
            );
        }
        let mut eligible = ordered - lost;
        let mut known = h.complete && h.eligible && !blocks.contains_key("package_changed");
        if i == 2 && ordered + allocated > 0 && !h.uncut {
            if let Some(n) = usable.filter(|n| *n <= eligible) {
                eligible = n
            } else {
                known = false;
                issue(
                    &mut questions,
                    "revised_skirting_cut_and_purchase_plan_required",
                    "Är socklarna okapade och tillgängliga? Annars krävs ny granskad kapplan med användbart antal.",
                )
            }
        }
        has_stock |= allocated > 0;
        let additional = count
            .filter(|_| known)
            .map(|n| (n - eligible - allocated).max(0));
        let excess = count
            .filter(|_| known)
            .map(|n| (eligible + allocated - n).max(0));
        if excess > Some(0) {
            issue(
                &mut warnings,
                &p.sku,
                "Överskott – bedöm användning. Ingen retur eller kredit antas.",
            )
        }
        let extra = additional.zip(unit).map(|(n, u)| n * u);
        let cost = count.zip(unit).map(|(n, u)| n * u);
        // The current price values costs only. Sales retain the accepted commercial book.
        let commercial = base
            .and_then(|v| v.snapshot["commercial_units"][&p.sku].as_i64())
            .or(unit);
        if let Some(price) = commercial {
            commercial_units.insert(p.sku.clone(), price);
        }
        let sale = count
            .zip(commercial)
            .zip(r.material_markup)
            .map(|((n, u), m)| amount(D::ONE + m, n * u));
        if selected {
            mat = total(mat, cost, Some(0));
            mat_sales = total(mat_sales, sale, Some(0));
            remaining = total(remaining, extra, Some(0));
            sale_lines.push(json!({"id":p.name,"amount":sale}));
        }
        let factor = if i < 2 {
            if selected { coverage } else { p.coverage_m2 }
        } else {
            p.length_m
        };
        materials.push(json!({"sku":p.sku,"name":p.name,"unit":p.order_unit,"selected":selected,"quantity":count,"unit_price":unit,"sales_basis":commercial,"cost":cost,"sale":sale,"ordered":ordered,"eligible":eligible,"stock":allocated,"additional":additional,"extra_cost":extra,"excess":excess,"planned_coverage":factor.zip(count).map(|(q,n)|q*D::from(n)),"ordered_coverage":factor.map(|q|q*D::from(ordered)),"source":p.source_ref}));
    }
    if has_stock {
        issue(
            &mut warnings,
            "stock",
            "Reserverat lagers kostnad saknas. Ingen fullständig prognos.",
        )
    }
    let unresolved =
        (disposition || reduced) && (j.disposition.trim().is_empty() || j.manual_price.is_none());
    if unresolved {
        issue(
            &mut blocks,
            if disposition {
                "old_material_disposition_and_commercial_change_need_review"
            } else {
                "scope_reduction_execution_and_committed_cost_review"
            },
            "Bedöm utfört arbete, beställda varor och avdrag. Dokumentera beslut och ange granskat manuellt kundpris.",
        )
    }
    let computed = total(mat_sales, labor_sales, fixed_sales);
    if computed.is_none() {
        issue(
            &mut blocks,
            "total",
            "Kontrollera säljpriser, tid, påslag och materialrader.",
        )
    }
    let sales = computed.map(|n| j.manual_price.unwrap_or(n));
    if j.manual_price.is_some() {
        sale_lines.push(json!({"id":"ADJUST","amount":diff(sales,computed)}));
    }
    let tax = sales.zip(r.demo_vat_rate).map(|(n, v)| amount(v, n));
    let direct = total(mat, internal, fixed);
    let forecast_mat = remaining.filter(|_| !has_stock).map(|n| n + actual);
    let forecast = total(forecast_mat, internal, fixed);
    let accepted = base.and_then(|v| v.quote["sales_ex_vat_minor"].as_i64());
    let delta = diff(sales, accepted).filter(|_| blocks.is_empty());
    let calc = json!({"net_area_m2":net,"required_area_m2":req,"floor_packs":packs,"planned_purchase_coverage_m2":packs.zip(coverage).map(|(n,c)|D::from(n)*c),"skirting_net_m":skirt_net,"skirting_pieces":pieces,"skirting_planned_purchase_m":pieces.map(|n|D::from(n)*stock),"labor_hours":labor,"material_cost_minor":mat,"material_sales_minor":mat_sales,"labor_sales_minor":labor_sales,"internal_labor_cost_minor":internal,"fixed_cost_minor":fixed,"fixed_sales_minor":fixed_sales,"sales_ex_vat_minor":sales,"stated_direct_cost_minor":direct,"contribution_minor":diff(sales,direct)});
    let mut snapshot = json!({"commercial_units":commercial_units,"commercial_book":commercial_book,"calculation":calc,"work":work,"cuts":cuts,"cut_total":cut_total,"conservative":conservative,"coverage":coverage,"materials":materials,"sales_lines":sale_lines,"quote_vat_minor":tax,"quote_incl_vat_minor":total(sales,tax,Some(0)),"accepted":accepted,"base":base.map(|v|v.revision),"delta":delta,"order_total_minor":actual,"remaining_cost":remaining,"forecast_material":forecast_mat,"variance":diff(forecast_mat,mat),"forecast_direct":forecast,"forecast_contribution":diff(sales,forecast),"known_subtotal":total(mat,fixed,Some(0)),"blocks":blocks,"questions":questions,"warnings":warnings,"ready":blocks.is_empty()});
    snapshot["impact"] = crate::insight::impact(&snapshot, base);
    snapshot
}

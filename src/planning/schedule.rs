//! Read-only Track B workday graph. Inputs are wishes, not slots or purchase instructions.
use super::{Error, bad, calendar};
use chrono::{Days, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Serialize, Copy, Clone, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Incident {
    Normal,
    LateFloor,
    Drying,
    Separate,
    NoReceiver,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Wish {
    version: String,
    finish: String,
    incident: Incident,
}

// Constraints are start-to-start workday offsets. Tasks can overlap only on separate branches.
type Key = &'static str;
struct Task {
    id: Key,
    days: usize,
    after: Vec<(Key, usize)>,
}
struct Slot {
    task: Task,
    first: usize,
    last: usize,
}
fn solve(mut tasks: Vec<Task>, goal: usize) -> Result<Vec<Slot>, Error> {
    let invalid = || bad("Tidsplanen saknar ett entydigt beroende.");
    let mut seen = BTreeMap::new();
    let mut slots = vec![];
    while !tasks.is_empty() {
        let i = tasks
            .iter()
            .position(|t| t.after.iter().all(|(k, _)| seen.contains_key(k)))
            .ok_or_else(invalid)?;
        let task = tasks.remove(i);
        let first = task
            .after
            .iter()
            .map(|(k, lag)| seen[k] + lag)
            .max()
            .unwrap_or(0);
        if task.days == 0 || seen.insert(task.id, first).is_some() {
            return Err(invalid());
        }
        slots.push(Slot {
            task,
            first,
            last: 0,
        });
    }
    let end = goal.max(*seen.get("handover").ok_or_else(invalid)?);
    let mut limits = BTreeMap::from([("handover", end)]);
    for slot in slots.iter_mut().rev() {
        slot.last = *limits.get(slot.task.id).ok_or_else(invalid)?;
        if slot.last < slot.first || slot.last + slot.task.days - 1 > end {
            return Err(invalid());
        }
        for (k, lag) in &slot.task.after {
            let bound = slot.last.checked_sub(*lag).ok_or_else(invalid)?;
            limits
                .entry(*k)
                .and_modify(|v| *v = (*v).min(bound))
                .or_insert(bound);
        }
    }
    Ok(slots)
}
struct Project {
    calendar: Vec<String>,
    goal: usize,
    lead: usize,
    coat: usize,
    install: usize,
    wall_kg: u64,
    floor_kg: u64,
    cover: u64,
    tools: u64,
}
fn n(v: &Value) -> Result<u64, Error> {
    v.as_u64().ok_or(bad("Underlaget saknar mängd."))
}
impl Project {
    fn new(report: &Value, today: NaiveDate, target: NaiveDate) -> Result<Self, Error> {
        let f = &report["floor"];
        let w = &report["wall"];
        if f.is_null() {
            return Err(bad("Välj ett golv för att samordna två arbeten."));
        }
        if f["available"] != true {
            return Err(bad(
                "Golvlagret räcker inte. Be firman kontrollera materialet. Ingen gemensam tidsplan.",
            ));
        }
        if f["fit"]["single"] != true
            || w["coats"] != 2
            || w["interval_h"] != 6
            || report["version"] != "interior-1"
        {
            return Err(bad("Kontrollera last och arbetsvillkor med firman."));
        }
        let lead = match f["depot"].as_str() {
            Some("local") => 1,
            Some("regional") => 3,
            _ => return Err(bad("Okänd leveranstid.")),
        };
        // Bound calendar generation and leave room for the slowest fallback.
        let dates: Vec<_> = (0..250)
            .map(|d| today + Days::new(d))
            .filter(|&day| !calendar::closed(day))
            .collect();
        let goal = dates
            .partition_point(|day| *day <= target)
            .saturating_sub(1);
        let calendar = dates.iter().map(ToString::to_string).collect();
        let mut skus = BTreeSet::new();
        let mut wall_kg = 0;
        let mut cover = 0;
        let mut tools = 0;
        for part in w["lines"].as_array().ok_or(bad("Väggmaterial saknas."))? {
            let sku = part["sku"].as_str().ok_or(bad("Artikel saknas."))?;
            if !skus.insert(sku) {
                return Err(bad("Dubbel artikel."));
            }
            let count = n(&part["quantity"])?;
            // Synthetic packaged weights. Do not equate paint litres to kilograms.
            let kg = match sku {
                "W-W10" | "W-L10" => 15,
                "W-W25" | "W-L25" => 4,
                "W-TAPE" => 1,
                "W-COVER" => {
                    cover = count;
                    3
                }
                "W-KIT" => {
                    tools = count;
                    2
                }
                _ => return Err(bad("Vikt saknas.")),
            };
            wall_kg += kg * count;
        }
        for part in f["lines"].as_array().ok_or(bad("Golvmaterial saknas."))? {
            if !skus.insert(part["sku"].as_str().ok_or(bad("Artikel saknas."))?) {
                return Err(bad("Överlapp kräver granskning."));
            }
        }
        Ok(Self {
            calendar,
            goal,
            lead,
            wall_kg,
            floor_kg: n(&f["fit"]["kg"])?,
            cover,
            tools,
            coat: n(&w["net_mm2"])?.div_ceil(45_000_000) as usize,
            install: n(&f["area_mm2"])?.div_ceil(25_000_000) as usize,
        })
    }
    fn route(&self, shared: bool, incident: Incident) -> Result<Value, Error> {
        let id = if shared { "shared" } else { "staged" };
        let blocked = |reason: &str| Ok(json!({"id":id,"blocked":reason}));
        if incident == Incident::NoReceiver {
            return blocked("Mottagare saknas. Bekräfta vem som tar emot innan ni planerar om.");
        }
        if shared && incident == Incident::Separate {
            return blocked("Samlastning nekad. Håll leveranserna åtskilda.");
        }
        if shared && self.wall_kg + self.floor_kg > 350 {
            return blocked("Över 350 kg i den gemensamma testbilen.");
        }
        let floor_lead = self.lead
            + if incident == Incident::LateFloor {
                5
            } else {
                0
            };
        let dry = if incident == Incident::Drying { 3 } else { 1 };
        let mut tasks = vec![];
        let mut add = |id, days, after| tasks.push(Task { id, days, after });
        add("review", 1, vec![]);
        let (paint, floor) = if shared {
            add("combined", 1, vec![("review", floor_lead.max(1))]);
            ("combined", "combined")
        } else {
            add("paint_drop", 1, vec![("review", 1)]);
            add(
                "floor_drop",
                1,
                vec![("review", floor_lead), ("paint_drop", 1)],
            );
            ("paint_drop", "floor_drop")
        };
        add("coat_1", self.coat, vec![(paint, 1)]);
        add("coat_2", self.coat, vec![("coat_1", self.coat)]);
        add("dry", dry, vec![("coat_2", self.coat)]);
        add("remove", 1, vec![("dry", dry), (floor, 1)]);
        add("install", self.install, vec![("remove", 1), (floor, 2)]);
        add("trim", 1, vec![("install", self.install)]);
        add("handover", 1, vec![("trim", 1)]);
        let mut slots = solve(tasks, self.goal)?;
        let earliest = slots
            .iter()
            .find(|s| s.task.id == "handover")
            .unwrap()
            .first;
        let date = |i: usize| {
            self.calendar
                .get(i)
                .ok_or(bad("Planen går utanför testkalendern."))
        };
        slots.sort_by_key(|s| s.last);
        let mut steps = vec![];
        for s in slots {
            steps.push(json!({"id":s.task.id,"start":date(s.last)?,"end":date(s.last+s.task.days-1)?,"after":s.task.after,"days":s.task.days}));
        }
        Ok(
            json!({"id":id,"visits":if shared{1}else{2},"earliest":date(earliest)?,"finish":date(earliest.max(self.goal))?,"steps":steps}),
        )
    }
    fn compare(&self, scenario: Incident, goal: NaiveDate) -> Result<Value, Error> {
        let mut options = vec![self.route(true, scenario)?, self.route(false, scenario)?];
        // First meet the target; then save a visit. If late, choose the earliest recovery.
        options.sort_by_key(|item| {
            (
                item["blocked"].is_string(),
                item["finish"].as_str().unwrap_or("").to_owned(),
                item["visits"].as_u64(),
            )
        });
        let recommended = options.iter().find(|p| p["finish"].is_string());
        let status = match recommended {
            None => "blocked",
            Some(p) if p["finish"].as_str().unwrap() > goal.to_string().as_str() => "late",
            _ => "possible",
        };
        Ok(json!({"status":status,"options":options}))
    }
}
pub fn preview(report: &Value, input: Value, today: NaiveDate) -> Result<Value, Error> {
    let wish: Wish =
        serde_json::from_value(input).map_err(|_| bad("Kontrollera scenario och slutdatum."))?;
    let invalid = || bad("Välj ett giltigt slutdatum från i dag till 120 dagar framåt.");
    let target = wish.finish.parse::<NaiveDate>().map_err(|_| invalid())?;
    if wish.version != "room-plan-1"
        || target.to_string() != wish.finish
        || target < today
        || target > today + Days::new(120)
    {
        return Err(invalid());
    }
    let p = Project::new(report, today, target)?;
    Ok(
        json!({"today":today.to_string(),"wish":wish,"room":report["room"],"zone":"Europe/Stockholm",
        "synthetic":true,"orderable":false,"confirmed":false,"held":false,
        "wall_kg":p.wall_kg,"floor_kg":p.floor_kg,"cover":p.cover,"tools":p.tools,"lead":p.lead,
        "normal":p.compare(Incident::Normal,target)?,"plan":p.compare(wish.incident,target)?}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn room() -> Value {
        super::super::assembly::preview(&json!({"version":"interior-1","length":5000,"width":4000,"height":2500,"door_width":1000,"door_height":2100,"windows":1,"window_width":1500,"window_height":1200,"substrate":"matte","checked":true,"shade":"white","floor":"A"})).unwrap()
    }
    fn wish(finish: &str, incident: &str) -> Value {
        json!({"version":"room-plan-1","finish":finish,"incident":incident})
    }
    fn day() -> NaiveDate {
        "2026-12-15".parse().unwrap()
    }
    #[test]
    fn rejects_missing_circular_and_orphan_tasks() {
        let t = |id, after| Task { id, after, days: 1 };
        assert!(solve(vec![t("handover", vec![("review", 1)])], 4).is_err());
        assert!(
            solve(
                vec![
                    t("handover", vec![("review", 1)]),
                    t("review", vec![("handover", 1)])
                ],
                4
            )
            .is_err()
        );
        assert!(solve(vec![t("handover", vec![]), t("extra", vec![])], 4).is_err());
        assert!(solve(vec![t("handover", vec![]), t("handover", vec![])], 4).is_err());
    }
    #[test]
    fn january_target_and_tight_recovery() {
        let r = room();
        let p = preview(&r, wish("2027-01-15", "normal"), day()).unwrap();
        let a = &p["plan"]["options"][0];
        assert_eq!(a["id"], "shared");
        assert_eq!(a["earliest"], "2026-12-29");
        assert_eq!(a["finish"], "2027-01-15");
        assert_eq!(a["steps"][0]["start"], "2027-01-04");
        assert_eq!(p["floor_kg"], 263);
        assert_eq!(p["wall_kg"], 25);
        let q = preview(&r, wish("2026-12-29", "late_floor"), day()).unwrap();
        assert_eq!(q["plan"]["status"], "late");
        let routes = &q["plan"]["options"];
        assert_eq!(routes[0]["id"], "staged");
        assert_eq!(routes[0]["finish"], "2027-01-04");
        assert_eq!(routes[1]["finish"], "2027-01-08");
    }
    #[test]
    fn date_bounds_unknown_fields_and_resources() {
        let mut r = room();
        for bad in ["2026-12-14", "2027-02-29", "2027-04-15", "2027-1-2"] {
            assert!(preview(&r, wish(bad, "normal"), day()).is_err())
        }
        let mut w = wish("2027-01-16", "normal");
        let p = preview(&r, w.clone(), day()).unwrap();
        assert_eq!(p["plan"]["options"][0]["finish"], "2027-01-15");
        w["confirmed"] = json!(true);
        assert!(preview(&r, w, day()).is_err());
        let w = wish("2027-01-15", "normal");
        for kg in [325, 326] {
            r["floor"]["fit"]["kg"] = json!(kg);
            let v = preview(&r, w.clone(), day()).unwrap();
            assert_eq!(
                v["plan"]["options"][0]["visits"],
                if kg == 325 { 1 } else { 2 }
            )
        }
        r["floor"]["lines"][0]["sku"] = json!("W-KIT");
        assert!(preview(&r, w, day()).is_err());
    }
    #[test]
    fn check_horizon() {
        let r = room();
        for delta in 0..=120 {
            let end = day() + Days::new(delta);
            let p = Project::new(&r, day(), end).unwrap();
            for i in [
                Incident::Normal,
                Incident::LateFloor,
                Incident::Drying,
                Incident::Separate,
                Incident::NoReceiver,
            ] {
                let a = p.compare(i, end).unwrap();
                if matches!(i, Incident::NoReceiver) {
                    assert_eq!(a["status"], "blocked");
                }
                for path in a["options"].as_array().unwrap() {
                    if path["blocked"].is_string() {
                        assert!(path.get("steps").is_none());
                        continue;
                    }
                    let mut starts = BTreeMap::new();
                    for step in path["steps"].as_array().unwrap() {
                        let idx = p.calendar.iter().position(|v| step["start"] == *v).unwrap();
                        for dep in step["after"].as_array().unwrap() {
                            assert!(
                                idx >= starts[dep[0].as_str().unwrap()]
                                    + dep[1].as_u64().unwrap() as usize
                            )
                        }
                        starts.insert(step["id"].as_str().unwrap(), idx);
                        assert_eq!(
                            step["end"],
                            p.calendar[idx + step["days"].as_u64().unwrap() as usize - 1]
                        );
                    }
                    assert_eq!(path["finish"], p.calendar[starts["handover"]]);
                    assert_eq!(
                        path["finish"],
                        path["earliest"]
                            .as_str()
                            .unwrap()
                            .max(p.calendar[p.goal].as_str())
                    );
                }
            }
        }
    }
}

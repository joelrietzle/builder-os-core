//! Build an offline page with a finite set of scenarios, or emit one as JSON.
use builder_os::planning::{assembly, reference_day, schedule};
use serde_json::{Value, json};

fn estimate(length: u64, floor: &str, shade: &str) -> Result<Value, String> {
    assembly::preview(
        &json!({"version":"interior-1","length":length,"width":4000,"height":2500,
        "door_width":1000,"door_height":2100,"windows":1,"window_width":1500,"window_height":1200,
        "substrate":"matte","checked":true,"shade":shade,"floor":floor}),
    )
}
fn plan(report: &Value, incident: &str) -> Result<Value, String> {
    schedule::preview(
        report,
        json!({"version":"room-plan-1","finish":"2026-12-29","incident":incident}),
        reference_day(),
    )
}
fn scenarios() -> Result<Vec<Value>, String> {
    let mut cases = Vec::new();
    for length in [5000, 4000] {
        for floor in ["A", "B"] {
            for shade in ["white", "linen"] {
                let report = estimate(length, floor, shade)?;
                let mut options = json!({});
                for incident in ["normal", "late_floor", "drying", "separate", "no_receiver"] {
                    let schedule = plan(&report, incident)?;
                    options[incident] = schedule["plan"].clone();
                }
                cases.push(json!({"report":report,"plans":options}));
            }
        }
    }
    Ok(cases)
}
fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [length, floor, shade, incident] = args.as_slice() {
        let room = estimate(length.parse().map_err(|_| "length in mm")?, floor, shade)?;
        let schedule = plan(&room, incident)?;
        println!("{}", json!({"estimate":room,"schedule":schedule}));
        return Ok(());
    }
    if !args.is_empty() {
        return Err(
            "Expected: LENGTH_MM A|B white|linen INCIDENT, or no arguments for HTML".into(),
        );
    }
    let data = serde_json::to_string(&scenarios()?)
        .map_err(|e| e.to_string())?
        .replace('<', "\\u003c");
    // Bundle only our own statically included modules. No web server or remote requests.
    let scripts = [
        include_str!("../public/twin-core.mjs"),
        include_str!("../public/plan-geometry.mjs"),
        include_str!("../public/lind-surfaces.mjs"),
    ]
    .join("\n")
    .replace("import { detect } from \"./twin-core.mjs\";", "")
    .replace("export ", "");
    print!(
        "{}",
        include_str!("../public/planner.html")
            .replace("/* MODULES */", &scripts)
            .replace("/* REPORTS */", &data)
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_finish_combinations_are_read_only() {
        let rows = scenarios().unwrap();
        assert_eq!(rows.len(), 8);
        for row in rows {
            assert_eq!(row["report"]["orderable"], false);
            assert_eq!(row["plans"].as_object().unwrap().len(), 5);
            assert_eq!(row["plans"]["no_receiver"]["status"], "blocked");
            assert!(row["plans"]["normal"]["options"][0]["finish"].is_string());
        }
    }
}

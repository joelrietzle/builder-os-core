//! Read-only simulation. No order, price change or acceptance is persisted.
use builder_os::{
    insight::{stress, walkthrough},
    model::demo,
};
use serde_json::{Value, json};
use std::{env, process::ExitCode};

fn report(hours: u32, increase: u32) -> Result<Value, String> {
    if hours > 80 || increase > 100 {
        return Err("Expected 0–80 extra hours and 0–100 percent material increase.".into());
    }
    let run = walkthrough()?;
    let revised = &run["standard"][1];
    let corrected = &run["corrected"][1];
    let job = demo(1);
    let floor = revised["materials"]
        .as_array()
        .and_then(|lines| lines.iter().find(|line| line["sku"] == job.floor_sku))
        .ok_or("Missing floor SKU in the example")?;
    let scenario = stress(&job, revised, hours, increase)?;
    Ok(json!({
       "synthetic": true, "currency": "SEK", "basis": "ore_ex_vat",
       "packs": {"required":floor["quantity"], "eligible":floor["eligible"], "additional":floor["additional"]},
       "accepted":revised["accepted"], "proposal":revised["calculation"]["sales_ex_vat_minor"],
       "delta":revised["delta"], "additional_floor_cost":floor["extra_cost"],
       "accepted_balance":revised["impact"]["accepted_balance"],
       "accepted_balance_after_invoice_correction":corrected["impact"]["accepted_balance"],
       "stress_before_correction":scenario
    }))
}
fn run() -> Result<(), String> {
    let usage = "Usage: cargo run --locked -- [EXTRA_HOURS MATERIAL_INCREASE_PERCENT]";
    let (hours, increase) = match env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => (0, 0),
        [h, p] => (h.parse().map_err(|_| usage)?, p.parse().map_err(|_| usage)?),
        _ => return Err(usage.into()),
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&report(hours, increase)?).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

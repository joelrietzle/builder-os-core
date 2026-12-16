//! Offline room estimates and scheduling. Use a fixed civil date for reproducible simulations.
use crate::{
    calc::calculate,
    model::{History, Job, demo},
};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};

pub mod assembly;
pub mod calendar;
pub mod intake;
mod logistics;
mod pilot;
pub mod schedule;

type Error = String;
fn bad(reason: impl ToString) -> Error {
    reason.to_string()
}
pub fn reference_day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 15).expect("fixed simulation date")
}

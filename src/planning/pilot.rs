//! F01: the customer-led simulation is deliberately narrower than the job editor.
//! No positive result in this module grants authority to purchase or release goods.
use super::{Error, bad};
use crate::model::Job;
use regex::Regex;
use rust_decimal::Decimal as D;
use std::sync::LazyLock;

pub const REFER: &str = "Behöver manuell bedömning. Testflödet gäller ett torrt rektangulärt rum, klickgolv och socklar, högst en hörnöppning och inget extra underarbete. Ingen leverans har skapats.";

// A stop list, not a classifier of construction safety. The structured check
// below and existing professional review requirements apply even on no match.
static EXCLUSIONS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
 r"(?ix)\b(?:",
 r"badrum\w*|våtrum\w*|dusch\w*|bathroom\w*|wet[\s-]*rooms?|asbest\w*|mögel\w*|mould|mold|fuktskada\w*|",
 r"utomhus|outdoor\w*|trapp\w*|stairs?|staircase|terrass\w*|altan\w*|kakel|klinker|garage|golvvärme|underfloor\s+heating|pool|tak|roof|deck|",
 r"(?:flera|två|tre|fyra|fem|sex|sju|åtta|nio|tio|two|three|four|five|multiple|several|[2-9]|[1-9][0-9]+)\s+(?:rum\w*|rooms?|dörr\w*|öppningar|doors?|doorways?|openings?)|",
 r"l[\s-]?(?:format|formad\w*|shaped?)|oregelbundet|irregular|runt\s+rum|round\s+room|bärande\s+vägg|load[\s-]bearing",
 r")\b"
)).expect("fixed F01 exclusions")
});

pub fn excluded(text: &str) -> bool {
    EXCLUSIONS.is_match(text)
}
pub fn dimensions(length: D, width: D, opening: D) -> Result<(), Error> {
    if [length, width]
        .iter()
        .any(|v| v.scale() > 3 || *v < D::ONE || *v > D::from(50))
        || opening.scale() > 3
        || opening < D::ZERO
        || opening >= width
        || opening > D::from(3)
    {
        return Err(bad(
            "Rummet ska vara 1–50 m per sida. Öppning 0–3 m, mindre än väggens bredd. Högst tre decimaler.",
        ));
    }
    Ok(())
}
pub fn destination(site: &str, window: &str) -> Result<(), Error> {
    if !matches!(site, "A" | "B") || !matches!(window, "am" | "pm") {
        return Err(bad("Välj en testplats och ett giltigt tidsfönster."));
    }
    Ok(())
}
pub fn check(j: &Job) -> Result<(), Error> {
    let [room] = j.rooms.as_slice() else {
        return Err(bad(REFER));
    };
    let (Some(l), Some(w)) = (room.length_m, room.width_m) else {
        return Err(bad(REFER));
    };
    let [Some(a), Some(b), Some(c), Some(last)] = room.skirting_segments_m.as_slice() else {
        return Err(bad(REFER));
    };
    // The public sketch and estimate model use the same fixed wall order.
    if (*a, *b, *c) != (l, w, l)
        || excluded(&j.request)
        || j.scope.get("furniture").map(String::as_str) != Some("customer_handles")
        || !matches!(
            j.scope.get("additional_preparation").map(String::as_str),
            Some("excluded" | "reviewed_not_required")
        )
        || j.rules.transition_quantity != Some(D::ONE)
        || j.scope.get("transitions").map(String::as_str) != Some("included")
    {
        return Err(bad(REFER));
    }
    dimensions(l, w, w - *last)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::demo;
    #[test]
    fn stop_known_exclusions() {
        for input in [
            "Golv A i tre rum",
            "Flooring for 12 rooms",
            "Golv med två dörrar",
            "Flooring for L-shaped room",
            "Golv i badrummet",
            "Stairs and flooring",
            "Flooring for wet-room",
            "Golv med golvvärme",
        ] {
            assert!(excluded(input), "{input}")
        }
        for input in [
            "Golv i ett torrt rum 5 × 4 m",
            "Floor A, 6 x 4 m. Door 1 m.",
        ] {
            assert!(!excluded(input), "{input}")
        }
    }
    #[test]
    fn internal_jobs_are_not_automatically_pilot_eligible() {
        let mut j = demo(0);
        assert!(check(&j).is_ok());
        j.rooms.push(j.rooms[0].clone());
        assert!(j.validate().is_ok());
        assert!(check(&j).is_err());
        j.rooms.pop();
        j.rooms[0].skirting_segments_m[1] = Some(D::from(3));
        assert!(check(&j).is_err());
    }
    #[test]
    fn recheck_technical_changes() {
        let mut j = demo(0);
        j.scope
            .insert("additional_preparation".into(), "included".into());
        assert!(check(&j).is_err());
        let mut j = demo(0);
        j.rules.transition_quantity = Some(2.into());
        assert!(check(&j).is_err());
        let mut j = demo(0);
        j.request = "Golv på trappan".into();
        assert!(check(&j).is_err());
    }
    #[test]
    fn sandbox_limits() {
        assert!(dimensions(1.into(), 50.into(), 3.into()).is_ok());
        assert!(dimensions(5.into(), 4.into(), D::new(-1, 1)).is_err());
        assert!(dimensions(5.into(), 4.into(), D::new(1, 4)).is_err());
        assert!(destination("A", "am").is_ok());
        assert!(destination("B", "pm").is_ok());
        assert!(destination("other", "am").is_err());
        assert!(destination("A", "other").is_err());
    }
}

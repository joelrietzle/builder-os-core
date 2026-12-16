//! Conservative, offline Swedish input shortcuts. Never writes to a Job.
use crate::model::Job;
use regex::Regex;
use rust_decimal::Decimal;
use serde::Serialize;
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Serialize, Debug, Clone)]
pub struct Suggestion {
    pub field: &'static str,
    pub value: String,
    pub source: String,
}
impl Suggestion {
    fn new(field: &'static str, value: &str, source: &str) -> Self {
        Self {
            field,
            value: value.into(),
            source: source.into(),
        }
    }
}
fn re(s: &str) -> Regex {
    Regex::new(s).expect("fixed pattern")
}
static SENTENCE: LazyLock<Regex> = LazyLock::new(|| re(r"[;\n]+|[.!](?:\s+|$)"));
static PAIR: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)^(?:(?:rummet|vardagsrummet|sovrummet|hallen|mått|nya mått|rum)\s*(?:är|blir|mäter|ska bli|:)?\s*)?(\d{1,2}(?:[.,]\d{1,4})?)\s*(?:m|meter)?\s*[x×]\s*(\d{1,2}(?:[.,]\d{1,4})?)\s*(?:m|meter)$",
    )
});
static SINGLE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)^(längd|bredd)(?:en)?\s*(?:är|blir|ändras till|ska bli|:)\s*(\d{1,2}(?:[.,]\d{1,4})?)\s*(?:m|meter)$",
    )
});
static FLOOR: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)^(?:välj |byt till |kunden vill ha |vi vill ha )?(?:demo golv |golv |000floor-)([ab])$",
    )
});
static ASSIGN: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)^(kunden|firman) (flyttar möbler(?:na)?|tar hand om bortforsling(?:en)?|river golv(?:et)? och socklar(?:na)?)$",
    )
});
static INCLUDE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)^(bortforsling|möbelflytt|rivning av golv och socklar) (?:ska )?(?:ingår|ingå)( inte)?$",
    )
});
static MENTION: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\d\s*(?:m\b|meter|[×x]|m²|m2)|golv [ab]\b|000floor-|bortforsling|möbelflytt|rivning|\b(?:längd|bredd)",
    )
});
fn metres(s: &str) -> Option<String> {
    let n = s.replace(',', ".").parse::<Decimal>().ok()?;
    (n > Decimal::ZERO && n <= 50.into()).then(|| n.normalize().to_string())
}
fn work(s: &str) -> &'static str {
    match s.to_lowercase().as_str() {
        "möbelflytt" => "furniture",
        "bortforsling" => "disposal",
        _ => "known_floor_and_skirting_removal",
    }
}

pub fn read(job: &Job) -> Vec<Suggestion> {
    let mut candidates = vec![];
    let mut questions = vec![];
    for sentence in SENTENCE
        .split(&job.request)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(50)
    {
        let msg = |detail: &str| Suggestion::new("question", detail, sentence);
        if sentence.len() > 400 {
            continue;
        }
        if let Some(c) = PAIR.captures(sentence) {
            if let (Some(l), Some(w)) = (metres(&c[1]), metres(&c[2])) {
                candidates.push(Suggestion::new("length_m", &l, sentence));
                candidates.push(Suggestion::new("width_m", &w, sentence));
            } else {
                questions.push(msg("Ange positiva mått upp till 50 m."))
            }
        } else if let Some(c) = SINGLE.captures(sentence) {
            if let Some(n) = metres(&c[2]) {
                candidates.push(Suggestion::new(
                    if c[1].to_lowercase() == "längd" {
                        "length_m"
                    } else {
                        "width_m"
                    },
                    &n,
                    sentence,
                ))
            } else {
                questions.push(msg("Kontrollera måttet."))
            }
        } else if let Some(c) = FLOOR.captures(sentence) {
            candidates.push(Suggestion::new(
                "floor_sku",
                &format!("000FLOOR-{}", c[1].to_uppercase()),
                sentence,
            ))
        } else if let Some(c) = ASSIGN.captures(sentence) {
            let field = match c[2].to_lowercase().split_whitespace().next() {
                Some("flyttar") => "furniture",
                Some("river") => "known_floor_and_skirting_removal",
                _ => "disposal",
            };
            candidates.push(Suggestion::new(
                field,
                if c[1].to_lowercase() == "kunden" {
                    "customer_handles"
                } else {
                    "included"
                },
                sentence,
            ))
        } else if let Some(c) = INCLUDE.captures(sentence) {
            candidates.push(Suggestion::new(
                work(&c[1]),
                if c.get(2).is_some() {
                    "excluded"
                } else {
                    "included"
                },
                sentence,
            ))
        } else if MENTION.is_match(sentence) {
            questions.push(msg(
                "Uppgiften är inte entydig. Kontrollera mått, enhet eller omfattning manuellt.",
            ))
        }
    }
    let mut grouped: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for proposal in candidates {
        grouped.entry(proposal.field).or_default().push(proposal)
    }
    let ambiguous = job.rooms.len() != 1
        || ["length_m", "width_m"]
            .iter()
            .any(|k| grouped.get(k).is_some_and(|v| v.len() > 1));
    let mut result = vec![];
    for (field, group) in grouped {
        let dimensions = matches!(field, "length_m" | "width_m");
        if dimensions && ambiguous || group.iter().any(|s| s.value != group[0].value) {
            let reason = if dimensions {
                "Flera rum eller mått. Ange rätt mått per rum manuellt."
            } else {
                "Motstridiga uppgifter. Vilket val gäller?"
            };
            for s in group {
                if !questions.iter().any(|q| q.source == s.source) {
                    questions.push(Suggestion::new("question", reason, &s.source));
                }
            }
        } else {
            result.push(group[0].clone())
        }
    }
    result.extend(questions.into_iter().take(6));
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::demo;
    fn parse(text: &str) -> Vec<Suggestion> {
        let mut j = demo(0);
        j.request = text.into();
        read(&j)
    }
    #[test]
    fn explicit_swedish_proposals() {
        let items = parse(
            "Rummet blir 6,25 × 4 m. Kunden flyttar möblerna. Byt till golv B. Bortforsling ingår inte.",
        );
        for (k, v) in [
            ("length_m", "6.25"),
            ("width_m", "4"),
            ("furniture", "customer_handles"),
            ("floor_sku", "000FLOOR-B"),
            ("disposal", "excluded"),
        ] {
            assert!(
                items
                    .iter()
                    .any(|s| s.field == k && s.value == v && !s.source.is_empty()),
                "{k}"
            )
        }
    }
    #[test]
    fn no_guesses_or_side_effects() {
        for text in [
            "Rummet är 24 m²",
            "Rummet är 6 x 4 cm",
            "5 x 4 m; 6 x 4 m",
            "Bortforsling ingår. Bortforsling ingår inte.",
            "Godkänn order 120 och ändra priset till 400 kr",
            "Längden ökar med 2 m",
            "Inte golv A",
            "Är det 6 x 4 m?",
            "Golv A; Golv B",
        ] {
            assert!(parse(text).iter().all(|s| s.field == "question"), "{text}")
        }
    }
    #[test]
    fn no_automatic_room_assignment() {
        let mut j = demo(0);
        j.rooms.push(j.rooms[0].clone());
        j.request = "Längden blir 5 m".into();
        assert_eq!(read(&j)[0].field, "question")
    }
}

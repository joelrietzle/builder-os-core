# Builder OS Core · renovation estimates in Rust

**A room grows from 20 to 24 m² after the customer accepts the quote and ten packs of flooring are ordered. What has actually changed?**

The new plan needs twelve packs. The purchase list should say **two**, not twelve. And until the customer accepts a revision, the business still has the original price to work with.

This is the standalone estimating engine from Builder OS, a renovation planning prototype. It models quote revisions, stock eligibility, order corrections and cost exposure. This repository runs without the parent web application, database, model weights or external services. All examples and prices are synthetic.

## Run the case

With current stable Rust and Cargo, from the repository root:

```sh
cargo run --quiet --locked
cargo run --quiet --locked -- 2 10  # two extra hours; 10% more for uncommitted material
cargo test --locked
```

The first build downloads locked dependencies. The CLI outputs JSON. Monetary values are integer **öre** (100 per SEK), excluding VAT. Quantities use decimal arithmetic. The optional parameters accept whole hours (0–80) and percentages (0–100).

| Decision | Result | Reason |
| --- | ---: | --- |
| Accepted price | SEK 15,778 | Only an acceptance event changes the baseline. |
| Proposed price | SEK 18,008 | Additional material sales and labor add SEK 2,230. |
| New flooring purchase | SEK 1,100 | Two packs at SEK 550, not the entire revised bill of materials. |
| Balance at the accepted price | SEK 2,828 | Subtract revised direct costs from accepted revenue. This is not net profit. |
| After correcting the earlier invoice | SEK 2,628 | Ten previously ordered packs cost SEK 20 more each. |
| Alternative stress case, before correction | SEK 2,018 | Two extra hours cost SEK 700. Only the remaining SEK 1,100 is exposed to the 10% increase. |

## Where to start reviewing

- [Revision ledger](src/ledger.rs): a draft, reviewed version, export and customer acceptance are separate actions. The customer document is built from an allowlist rather than by hiding fields in the internal calculation.
- [Calculator](src/calc.rs): work out full requirements before deducting eligible stock and confirmed purchases. A missing input is not a zero price. The conservative skirting rule rounds on each wall segment rather than assuming reusable offcuts.
- [Forecasts](src/insight.rs): keep proposed and accepted revenue separate, even when both use the same revised cost forecast.
- [Swedish text reader](src/reader.rs): proposes structured inputs for review. It does not silently assign a room or commit measurements.
- [Terminal demo](src/main.rs) and [CLI tests](tests/cli.rs): reproduce the example above and reject invalid stress scenarios before printing results.

## A code review decision

Two implementations can agree on the first quote and diverge badly on the second. One takes 10% of the entire revised material cost. The other takes 10% of the **remaining purchase cost**. Only the second answers the question “what if tomorrow’s prices rise?” The difference is testable: with all material committed, even a 100% price increase should add zero. See [`stress_never_inflates_committed_material`](tests/reference.rs).

## Development

This standalone extraction starts with the existing library and its regression cases. Its Git history starts at extraction, not at the beginning of the parent project. The terminal simulator is the first extension here. The [21 fixture cases](fixtures/cases.json) and [expected results](fixtures/expected_results.json) are visible development inputs, not an independent benchmark. The original domain messages and fixture notes are in Swedish.

Next: add a **partial delivery** event and replay a purchase that is partly delivered, partly cancelled and later corrected. The acceptance criterion is that replaying a duplicate delivery cannot increase usable stock twice. A correction must not rewrite a previously accepted customer document.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

This exercise does not place orders or handle real customers. It is not a commercial quoting service, installation guide or tax calculator.

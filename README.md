# Builder OS Core · from a floor plan to a work schedule

A Rust renovation simulator for comparing finishes, planning deliveries and tracking the difference between a proposed price and a customer’s accepted price. All examples use synthetic data. No database, web server, live supplier or account is required.

![The room planner showing separate estimates and a combined delivery schedule](docs/planner.png)

## Try the interactive planner

With current stable Rust and Cargo, run this from the repository root and open `planner.html` in a browser:

```sh
cargo run --quiet --locked --example planner > planner.html
```

The first build downloads locked Rust dependencies. The resulting page works offline. Rust precomputes **40 scenarios**: two rooms × two floors × two wall finishes × five delivery conditions. JavaScript renders the selections; it never calculates prices.

1. Switch between **Natural oak** and **Smoked oak**. The floor estimate changes, but the wall estimate should not.
2. Select **Late flooring** for the 20 m² room with natural oak. The scheduler compares one combined delivery with two staged visits. The earlier recovery takes priority over saving a trip.
3. Select **No receiver**. Neither route is available, so the timeline disappears instead of showing an impossible completion date.
4. Open **Inspect floor plan**. The browser detects two rooms on a generated raster using a known reference length. The drawing is a geometry demonstration, not a quotation input.

The simulation starts on 15 December 2026 in Stockholm. Its fixed workday calendar, capacity rules and illustrated room are examples, not current availability or installation advice. Wall and floor estimates include VAT and remain separate. The illustration is not to scale.

### Trace the calculation

```sh
# JSON: room length in mm, floor A/B, wall white/linen, incident
cargo run --quiet --locked --example planner -- 5000 A white late_floor
```

The CLI keeps width at 4 m and height at 2.5 m. Incidents: `normal`, `late_floor`, `drying`, `separate`, `no_receiver`. Try `4000 B linen drying` for the second room. An invalid or unsupported room can be rejected rather than priced.

| Stage | Code | Design choice |
| --- | --- | --- |
| Intake | [Brief parser](src/planning/intake.rs) · [scope checks](src/planning/pilot.rs) | Text can suggest measurements, but uncertain input still requires review. |
| Materials | [Room assembly](src/planning/assembly.rs) | Deduct openings, account for paint coverage and pack sizes, and keep wall costs independent of flooring. |
| Logistics | [Load fit](src/planning/logistics.rs) · [calendar](src/planning/calendar.rs) | Test a hypothetical vehicle against the complete load. No reservations. |
| Schedule | [Dependency solver](src/planning/schedule.rs) | Compare separate and shared routes, respecting drying time, workdays and dependencies. |
| Browser | [Geometry](public/plan-geometry.mjs) · [finish rendering](public/lind-surfaces.mjs) | Keep visual edits separate from numerical measurements. |

## A different problem: the quote changed after acceptance

**A room grows from 20 to 24 m² after the customer accepts the quote and ten packs of flooring are ordered. What has actually changed?**

The new plan needs twelve packs. The purchase list should say **two**, not twelve. And until the customer accepts a revision, the business still has the original price to work with.

This is the standalone estimating engine from Builder OS, a renovation planning prototype. It models quote revisions, stock eligibility, order corrections and cost exposure. This repository runs without the parent web application, database, model weights or external services. All examples and prices are synthetic.

### Run the financial case

With current stable Rust and Cargo, from the repository root:

```sh
cargo run --quiet --locked
cargo run --quiet --locked -- 2 10  # two extra hours; 10% more for uncommitted material
cargo test --locked --all-targets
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
cargo test --locked --all-targets
```

This exercise does not place orders or handle real customers. It is not a commercial quoting service, installation guide or tax calculator.


The Rust suite includes a 121-day scheduling sweep across five incident types. To check the browser algorithms independently, run these with Node.js 20+ (no npm packages):

```sh
node tests/plan-geometry.mjs   # 18 known layouts plus a blank raster
node tests/lind-pixels.mjs     # pixel isolation, restoration and synthetic image headers
```

Optional end-to-end browser test: generate `planner.html`, install Playwright locally (`npm install --no-save --package-lock=false playwright` and `npx playwright install chromium`), then run `node tests/browser.cjs`. This exercises all 40 scenarios and checks viewport overflow, page errors and unexpected network requests.

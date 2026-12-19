# Testing

This repo is qualified by a Rust contract model plus an Atto fixture, per
the mandatory language policy in README.md: Rust and Atto are the only
implementation and testing languages, negative cases are required, skipped
cases never count as passing, and runs record exact revisions and outcomes.

## How to run

```bash
cargo test --all-targets
```

The CI contract workflow (`.github/workflows/contract.yml`) runs the same
command on every push and pull request.

## Rust contract model — `tests/model.rs`

A std-only model of the ingress contract: rate-limited admission, explicit
shedding, recorded shed outcomes and backpressure propagation. Each rule
carries a positive and a negative case:

- `admission_is_rate_limited` — excess is shed, not queued unbounded.
- `shedding_is_explicit` — shed requests get a distinct signal.
- `a_shed_request_is_recorded` — shedding never happens silently.
- `backpressure_propagates_to_the_edge` — a full downstream slows
  admission.

Seeded tests use a deterministic LCG so a failure is replayable from the
same seed.

## Atto fixture — `atto/ingress.atto`

The same rules expressed in Atto. Marked NOT_EXECUTED: the Atto backend
for this repo is not yet verified, so the fixture is a written contract,
not a passing test, until a backend runs it. Outcomes will be recorded
here with the exact revision.

## Qualification areas

Derived from the README mission: admission control, shedding and
backpressure at the cluster edge. All three are covered by the cases
above.
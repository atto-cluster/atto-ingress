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

## Atto fixture — `atto/ingress.atto` (executed)

The same rules expressed in Atto. `atto/run.atto` drives every contract
function in the fixture — one positive and one negative case per function —
each scoring a bit (1, 2, 4, … 128); the exported `main` returns the sum of
passing-case bits. `tests/atto.rs` compiles the fixture with the Atto
compiler (`atto-compiler-browser`, dev-dependency pinned to
`atto-lang/atto-source.rs` rev `a034f20bbf1821848e59a424dc2b8dbd0a371860`)
via `compile_with_imports` rooted at `atto/`, instantiates the result in
Wasmtime 29, and asserts the score.

Outcome: **passed** — score 255 (all 8 cases: 1+2+4+8+16+32+64+128), on
branch `cluster/fixture-exec`. Skipped cases never count as passing; this
run executes every case.

## Qualification areas

Derived from the README mission: admission control, shedding and
backpressure at the cluster edge. All three are covered by the cases
above.
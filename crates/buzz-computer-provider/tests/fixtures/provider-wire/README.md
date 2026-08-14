# Computer-provider wire fixtures

Golden request/response pairs for `buzz-computer-mock`, replayed against the
built binary by `tests/wire_fixtures.rs` (see that file's module doc for why
fixtures are compared against the binary over a pipe rather than in-process).

Every fixture run in this directory uses a fixed clock
(`BUZZ_COMPUTER_MOCK_CLOCK=2026-01-01T00:00:00+00:00`, set by the test
harness) and a freshly emptied state file, so `computer_id` values and
timestamps are reproducible: the first computer provisioned in an empty state
is always `cmp_mock_000001`.

Mirrors the fixture convention in
`crates/buzz-backend-kubernetes/tests/fixtures/provider-wire/`.

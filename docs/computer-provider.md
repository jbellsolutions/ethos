# The Computer-Provider Contract: v1 Specification

Status: 🟡 specification and mock implementation in progress
([ROADMAP.md](../ROADMAP.md) Milestone A). See
[ADR 0001](adr/0001-computer-provider-contract.md) for why this is a new
contract rather than an extension of `docs/remote-agents.md`.

## Scope

This contract lets a Buzz agent identity be assigned a persistent *computer*
— desktop, browser, filesystem, and constrained shell — owned across harness
runs, with human takeover. It does not cover: deploying a harness process
(`docs/remote-agents.md`), routing individual web tasks to a browser
(Milestone D, Super Browser), or the product UI for it (Milestone E).

Non-goals for v1: multi-tenant quota policy, provider-side billing
reconciliation, live streaming connections. Those are Milestone F/product
surface concerns layered on top of the events this contract emits.

## Wire shape

Identical transport idiom to `buzz-backend-kubernetes`: a provider is an
executable discovered on `PATH` (`buzz-computer-<id>`, e.g.
`buzz-computer-orgo`, `buzz-computer-mock`). One invocation handles exactly
one operation: the caller writes one JSON `Request` object to stdin, the
provider writes exactly one JSON `Response` object to stdout, and exits 0 if
a response was produced at all — even an error response — or 1 only if it
could not produce one (stdin unreadable, panic before serialization). Outcome
lives entirely in the response body's `ok` field; the exit code is not a
second error channel.

```json
{"op": "status", "computer_id": "cmp_9f2a", "agent_identity": "<hex pubkey>"}
```

```json
{"ok": true, "computer_id": "cmp_9f2a", "agent_identity": "<hex pubkey>", "status": "running", "provider": "mock", "created_at": "...", "updated_at": "...", "connect_url": "https://.../takeover/cmp_9f2a"}
```

Provider output is untrusted input to the caller, same as
`docs/remote-agents.md` §Provider Output Is Untrusted: every field is
validated before use; a provider that lies about `ok` or omits required
fields produces a caller-side parse error, not a caller-side crash.

## Discovery: `info`

Returns `protocol_version`, the provider's declared `name`, its
`capabilities` (the subset of operations below it actually implements — see
Capability negotiation), and a `config_schema` for `provider_config`
(mirrors `remote-agents.md` §Info, e.g. the k8s binding's `namespace`/`image`
schema).

## Lifecycle operations

| op | mutates | idempotent via | notes |
|---|---|---|---|
| `info` | no | — | discovery, always available |
| `provision` | yes | `idempotency_key` | create from template; returns new `computer_id` |
| `assign` | yes | `idempotency_key` | bind an agent identity to an out-of-band-provisioned computer |
| `start` | yes | `idempotency_key` | no-op if already running |
| `stop` | yes | `idempotency_key` | no-op if already stopped |
| `restart` | yes | `idempotency_key` | stop-then-start as one convergence step |
| `status` | no | — | current lifecycle state and heartbeat |
| `screenshot` | no | — | current framebuffer as base64 |
| `connect` | no | — | returns a human-takeover URL/descriptor; does not change state |
| `exec` | yes (side effects on the computer) | `idempotency_key` | constrained shell; provider may reject if not in `capabilities()` |
| `upload` | yes | `idempotency_key` | write a file to the computer |
| `download` | no | — | read a file from the computer |
| `clone` | yes | `idempotency_key` | copy computer state to a new owner; deferred to Milestone G's migration work for anything beyond mock |
| `destroy` | yes | `idempotency_key` | terminal; a destroyed computer's `computer_id` is never reused |
| `usage` | no | — | cost/resource report for an interval |

Every op except `info` and `provision` requires `computer_id` and
`agent_identity`. A request whose `agent_identity` does not match the
computer's recorded owner is rejected with `error_class: "unauthorized"` —
this is the ownership check ROADMAP.md Milestone A calls out explicitly, and
it is enforced in the contract layer so every provider gets it for free
rather than reimplementing it.

### Idempotency (convergence, not create-only)

Mutating operations accept an optional `idempotency_key`. A provider MUST
record the `(computer_id, op, idempotency_key)` triple with its result; a
repeated request with the same triple and the same request body returns the
original result without repeating the side effect. A repeated key with a
*different* body is `error_class: "conflict"`. This is the same convergence
principle `docs/remote-agents.md` uses for `deploy` (re-running is a
no-op, not a duplicate resource), generalized to every mutating op instead of
one.

## Capability negotiation

`info.capabilities` is the authoritative list of ops a provider supports. A
caller MUST check `capabilities()` before calling an op the provider hasn't
declared; a provider MUST reject an undeclared op at the request layer with
`error_class: "invalid_request"` rather than silently no-op'ing it. This
lets, e.g., an early Orgo adapter ship without `clone` or `upload` while
still passing conformance for the ops it does declare — the conformance
suite only runs the ops in `capabilities()` against a given provider (see
Conformance below).

## Error taxonomy

```rust
enum ErrorClass {
    NotFound,        // unknown computer_id — terminal
    Unauthorized,     // agent_identity does not own computer_id — terminal
    InvalidRequest,   // malformed fields, or an op outside capabilities() — terminal
    Conflict,         // idempotency_key reused with a different body — terminal
    QuotaExceeded,    // terminal until external quota changes — not caller-retryable
    Unavailable,      // backend temporarily unreachable — retryable with backoff
    Timeout,          // operation did not complete in time — retryable
    Internal,         // unexpected provider fault — retryable with backoff
}
```

Retryable classes (`Unavailable`, `Timeout`, `Internal`) are exactly the
ones a caller may retry the identical request (same `idempotency_key`) with
backoff without risking a duplicate effect, because idempotency covers the
retry. Terminal classes require caller-side correction, not a retry.

## Evidence, usage, and cost events

Every mutating operation's response includes `computer_id`, `agent_identity`,
`updated_at`, and enough of the new state to serve as read-back evidence
(`ETHOS.md` principle 8: "completion requires evidence"). The `usage`
operation additionally reports `cpu_seconds`, `memory_gb_hours`, `disk_gb`,
and `cost_usd_cents` for an interval, so cost is attributable per
`ETHOS.md` principle 9. Bridging these responses into Buzz workspace events
(so they show up as an auditable timeline, not just a CLI return value) is
Milestone C/E's approval-event-bridge and product-surface work; this
contract defines the data those events will carry, not the event kind
itself.

## Secret-reference rule

`provider_config` (accepted by `provision`) MUST NOT contain plaintext
credentials. The v1 mock and any conforming provider reject any
`provider_config` field whose key contains `key`, `token`, `secret`,
`password`, or `credential` (case-insensitive, anywhere in the name — not
just as a suffix, so `orgo_api_key_ref` is still caught) unless its value
starts with `secretref://` — a real value is resolved by the provider
against its own secret store or control plane, per
`ETHOS_ARCHITECTURE.md`'s "Secrets belong in a dedicated secret store or
provider control plane." This is enforced by the contract layer (see
`buzz-computer-provider::validate_no_plaintext_secrets`), not left as
convention.

## Ownership and data model

Matches `ETHOS_ARCHITECTURE.md` §Data ownership: the workspace (Buzz events,
outside this contract) owns provider *assignment metadata* — which
`computer_id` belongs to which agent identity, and under which policy. The
computer, reached only through this contract, owns its own replaceable
execution state (files, browser profile, processes). This contract is the
seam between the two: `agent_identity` is always a Buzz agent's hex pubkey,
never a provider-specific user ID, so workspace-side event history can join
against it without a translation table.

## Conformance

A provider is conforming for a given op if and only if that op is listed in
its `capabilities()` response and it passes the shared fixture suite (or an
equivalent generated fixture set) for that op's request/response shapes,
idempotency behavior, ownership rejection, and the secret-reference rule.
`crates/buzz-computer-provider/tests/wire_fixtures.rs` runs this suite
against the mock provider binary; a future Orgo adapter is conforming when
the same suite (with an Orgo-appropriate `capabilities()` subset) passes
against its binary.

**Acceptance evidence for this milestone** (ROADMAP.md Milestone A): two
implementations, including the mock, pass the same lifecycle and
failure-path fixtures. The mock is implementation #1 in this PR; the Orgo
adapter (issue #3) is implementation #2, developed in parallel against this
same contract.

## Open decisions

- Whether `screenshot`/`download` should return content inline
  (`*_base64`) or as a reference to fetch out-of-band, once payload sizes are
  measured against a real Orgo backend. v1 ships inline for simplicity and
  fixture-testability; large-payload handling is left for the Orgo adapter to
  surface as a concrete problem before optimizing for it.
- Exact Buzz event kind(s) for bridging usage/evidence into the workspace
  timeline — deferred to Milestone C's approval event bridge, tracked as
  🔴 aspirational per the architecture doc's honesty labeling.

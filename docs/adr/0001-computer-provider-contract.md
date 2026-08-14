# ADR 0001: A New Versioned Computer-Provider Contract

Status: proposed
Relates to: [ROADMAP.md Milestone A](../../ROADMAP.md#milestone-a--versioned-computer-provider-contract), [issue #2](https://github.com/jbellsolutions/ethos/issues/2)

## Question

Ethos already ships a remote-agent provider protocol (`docs/remote-agents.md`,
implemented by `crates/buzz-backend-kubernetes`). That protocol places an
agent's *harness process* onto compute (a Kubernetes pod today). The new
requirement is different: give an agent a *persistent computer* — a desktop,
browser, filesystem, and shell that outlives any one harness run and that a
human can take over — with Orgo as the first backend (`ETHOS.md` principle
5).

Should the computer-provider contract extend the existing remote-agent
protocol, or should it be a new, separate contract?

## Decision

**New contract, same idioms.** Add `crates/buzz-computer-provider` as an
independent versioned contract. Do not add computer operations to
`buzz-backend-kubernetes` or to `docs/remote-agents.md`.

Reuse, deliberately, the wire idioms the existing protocol already proved:

- One process per operation: exactly one JSON object on stdin, exactly one
  JSON object on stdout, exit 0 if a response was produced, exit 1 only if it
  could not be (`wire.rs:1-9`, `main.rs:1-9` in `buzz-backend-kubernetes`).
- Discovery via an `info` operation that returns a capability list and a
  config schema, not a hardcoded vendor assumption (`remote-agents.md:387`).
- Convergence semantics for mutating operations, not create-only calls, so a
  retried request against an already-satisfied state is a no-op instead of a
  duplicate side effect (`remote-agents.md` §Deploy State Machine).
- Golden wire fixtures replayed against the *built binary* over a real pipe,
  because that is what actually catches "writes nothing," "writes two
  objects," or "signals the outcome through the exit code" — failure modes an
  in-process function call cannot exercise (`wire_fixtures.rs:1-9`).

## Why not extend the existing protocol

1. **Different lifecycle shape.** The existing protocol has exactly two
   operations (`info`, `deploy`) because a harness deployment either
   converges to "one live instance" or it doesn't — there is no in-between
   state a caller needs to inspect. A computer has many independently
   observable and controllable states (provisioning, running, stopped,
   destroyed) and many operations that only make sense mid-lifecycle
   (screenshot, exec, connect, upload/download). Folding these into `deploy`
   would turn one reconciliation call into a dispatch table hidden inside a
   single request variant — the opposite of the existing protocol's design.

2. **Different ownership object.** The existing protocol's unit of identity
   is the agent (a Buzz keypair) being placed on compute *for one run*. A
   computer is a longer-lived resource an agent *owns across runs*, can be
   reassigned, and — per `ETHOS_ARCHITECTURE.md`'s "computer owns replaceable
   execution state" — holds state (browser profile, files, processes) the
   harness protocol has no concept of and must not be responsible for.

3. **Different substrate, same pattern would collide on naming.** The
   Kubernetes binding is literally named for its substrate
   (`buzz-backend-kubernetes`); a `buzz-backend-orgo` under the *harness*
   protocol would imply Orgo can run a harness process, when what it actually
   runs is a desktop the harness *drives*. Keeping the two contracts separate
   keeps that distinction visible in the crate graph, not just in prose.

4. **Independent versioning.** `ROADMAP.md` gates Milestone B (the Orgo
   adapter) on Milestone A alone, and Milestone D (Super Browser policy) on
   both B and C. A shared contract would force every consumer of the harness
   protocol's `PROTOCOL_VERSION` to absorb computer-contract churn, and vice
   versa, well before either side is stable.

## Why not a Rust trait instead of a wire contract

The existing protocol deliberately avoids Rust traits in favor of a
subprocess/JSON boundary (see `wire.rs` module doc, and
`docs/remote-agents.md` §Provider Protocol). That reasoning transfers
directly:

- **Language-agnostic providers.** An Orgo adapter, a future local/libvirt
  adapter (Milestone G), and the mock provider do not need to share a Rust
  ABI or even a Rust toolchain.
- **No long-lived credentialed handle.** One request, one response, exit —
  there is no provider object sitting in memory holding an Orgo API key past
  the single operation it needed it for.
- **The fixture directory is the spec.** A JSON wire contract can be
  golden-fixture-tested byte-for-byte across every implementation using the
  identical harness this repo already has
  (`buzz-backend-kubernetes/tests/wire_fixtures.rs`), which is a stronger
  conformance guarantee than "implements the trait."

## Where the fixtures and conformance tests live

Not `crates/buzz-conformance` — that crate is the *workflow/DB replay*
conformance checker (`checker.rs`, `transitions.rs`, `TRACE_SCHEMA.md`, JSONL
trace fixtures), an unrelated subsystem that happens to share the word
"conformance." The computer-provider contract's own fixtures live at
`crates/buzz-computer-provider/tests/fixtures/provider-wire/`, mirroring
where `buzz-backend-kubernetes` keeps its wire fixtures, not the shared
crate.

## Consequences

- A future Orgo adapter is a second binary (`buzz-backend-orgo`, or similar)
  that links `buzz-computer-provider`'s wire types and passes the same
  fixture suite the mock provider passes — this is the acceptance evidence
  ROADMAP.md Milestone A already specifies ("Two provider implementations,
  including the mock, pass the same lifecycle and failure-path fixtures").
- `buzz-backend-kubernetes` and `docs/remote-agents.md` are untouched by this
  work.
- If, later, a computer provider also wants to *host* a harness process
  (e.g., Orgo running the agent's harness on the same box as its desktop),
  that agent would be deployed through the existing remote-agent protocol
  with a provider that happens to be backed by the same computer — the two
  contracts compose instead of merging.

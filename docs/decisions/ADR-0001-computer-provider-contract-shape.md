# ADR-0001: Computer-provider contract — extension versus new contract

Status: Proposed

## Context

Roadmap Milestone A (`ROADMAP.md`) requires "Architecture decision record
comparing extension versus new contract" as its first deliverable, against
the stated dependency "Existing Buzz remote-agent/provider protocol
inspection." `docs/ETHOS_ARCHITECTURE.md` sketches the conceptual
computer-provider operation set:

```text
capabilities() provision() assign() start() stop() restart() status()
screenshot() connect() exec() upload() download() clone() destroy() usage()
```

with required properties: idempotent lifecycle operations, explicit
ownership by an agent identity, capability negotiation, no plaintext
credentials in configuration, auditable side effects, bounded retries, a
human-takeover path, and usage/cost reporting.

Buzz already has an adjacent, working provider concept: `docs/remote-agents.md`
specifies how the desktop delegates *where an agent's process runs* to a
`buzz-backend-<id>` executable via a one-request-per-process stdin/stdout
JSON protocol (`info`, `deploy`), formalized with five invariants (I1–I5)
and one governing axiom (M1). `buzz-backend-kubernetes` is the reference
implementation (`crates/buzz-backend-kubernetes/src/wire.rs`).

Two candidate shapes for the computer-provider contract:

- **(a) Extension.** Add `status`, `screenshot`, `exec`, etc. as new
  `Request`/`Response` variants on the existing remote-agent wire protocol,
  and treat a computer as a property of a deployed agent.
- **(b) New contract.** Define an independent contract for computer
  providers — a sibling to `docs/remote-agents.md` — reusing only the
  invocation mechanics that generalize.

## Decision

**(b) New contract.** Reused verbatim: executable-name discovery
(`buzz-computer-<id>`, mirroring `buzz-backend-<id>`), one process per
operation, JSON on stdin/stdout, exit code carrying the trust bit, and a
pure self-describing `info` op. Not reused: the remote-agent protocol's
lifecycle and identity model.

Three reasons, each tied to a specific invariant in `docs/remote-agents.md`
rather than to taste:

1. **M1 forbids exactly the surface a computer needs.** Axiom M1 ("No
   management channel") states the desktop↔provider protocol "contains no
   substrate API: no status query, no exec, no log fetch, no kill" — and
   names that omission as the source of the protocol's small complexity
   budget (§Invariants preamble: "the complexity budget is spent in this
   document, not in the code"). `status`, `exec`, and `screenshot` are not
   incidental additions to that protocol; they are the specific surface M1
   exists to keep out of it. Adding them there breaks the invariant that
   makes the rest of the spec cheap to reason about.

2. **I3 has no referent for a computer.** Invariant I3 ("Presence is the
   status") derives all liveness exclusively from relay presence events
   self-signed by *the agent's own Nostr keypair* (kind:20001, ephemeral).
   A computer is not a Buzz agent identity: it has no keypair and publishes
   no presence. There is no way to satisfy "presence is the status" for a
   principal that has no presence to have — the remote-agent protocol's
   status model does not generalize to a second class of principal, it is
   specific to the first.

3. **Ownership cardinality and lifetime differ.** A remote-deployed agent is
   1:1 with one `deploy` call and dies with its process (§System Model:
   "Substrate `S` ... Opaque to `D`; `D` never talks to `S`" post-deploy).
   The computer model in `docs/ETHOS_ARCHITECTURE.md` is asymmetric by
   design: `assign` attaches an *existing* computer, `provision` creates one
   from a template, `clone` produces a second computer under a different
   agent identity, and a computer's persistent disk/login state is
   explicitly meant to outlive any one agent process restart. Folding this
   into `DeployRequest` would make `deploy` mean two different things behind
   a mode flag — the implicit-branching shape the remote-agent spec avoids
   elsewhere in favor of one small, boring mechanism per concern
   (§Invariants preamble lists Leases/controllers/ownerReferences as
   machinery it deliberately declined).

Naming: `buzz-backend-<id>` is already claimed for agent-compute providers.
The computer-provider contract uses `buzz-computer-<id>`, so the two plugin
families are distinguishable by name alone — a launcher that runs
`buzz-computer-orgo info` and one that runs `buzz-backend-orgo info` are
answering different questions with different schemas, and the prefix makes
that unambiguous before either process is even invoked.

## Consequences

- `docs/computer-provider.md` defines the contract independently, as a
  sibling document to `docs/remote-agents.md`, not a section inside it.
- Two provider families exist going forward: agent-compute providers
  (`buzz-backend-*`, existing, unchanged by this decision) and agent-body
  providers (`buzz-computer-*`, new). An agent may use zero, one, or (via
  `clone`) more than one computer; a computer has no opinion about where its
  owning agent's process runs, and vice versa.
- A fully-remote, fully-embodied agent requires a launcher to be a client of
  both contracts, but the two calls are independent: provisioning a computer
  does not deploy an agent process, and deploying an agent process does not
  provision a computer.
- Cost accepted: two conformance suites instead of one shared suite. The
  alternative (one suite with per-principal optional sections) was rejected
  — see Alternatives — because it reintroduces the ambiguity M1/I3 exist to
  prevent.

## Alternatives considered

- **Extend the remote-agent wire protocol** (`buzz-backend-kubernetes`'s
  `Request`/`Response` pattern) with `Status`/`Screenshot`/`Exec` variants.
  Rejected: violates M1 directly (Decision §1).
- **Give every computer a Buzz agent identity** so it can use I3's
  presence-is-status for free. Rejected: manufactures a Nostr keypair for a
  non-agent principal solely to reuse a status mechanism designed for
  something else, and implicitly grants the computer everything a Buzz
  identity carries (channel membership, mentions, messaging) — directly
  contradicting `docs/ETHOS_ARCHITECTURE.md`'s security model ("Unsafe
  defaults to avoid: ... unrestricted shell for every role").
- **One unified contract with an `agent | computer` discriminator field.**
  Rejected: same objection as Decision §3 — implicit mode branching where
  the existing spec's style is one small mechanism per concern, stated
  explicitly in its own invariants preamble.

## Verification

This ADR carries no runtime behavior; every claim above cites the specific
`docs/remote-agents.md` section (axiom M1, invariant I3, §System Model,
§Invariants preamble) it argues from rather than asserting from taste. The
companion `docs/computer-provider.md` is the deliverable this ADR unblocks;
its acceptance bar is Milestone A's own, stated in `ROADMAP.md`: "Two
provider implementations, including the mock, pass the same lifecycle and
failure-path fixtures."

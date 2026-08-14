# Computer Providers: A Contract Specification

`draft`

## Abstract

This document specifies the contract between an Ethos launcher (desktop,
CLI, or any conforming caller) and a **computer provider** — an executable
named `buzz-computer-<id>` that provisions, controls, and retires a
persistent, ownable **computer**: a browser/shell/desktop execution
environment an agent uses as a body, distinct from the process that runs
the agent's model loop.

It is a sibling to `docs/remote-agents.md`, not an extension of it.
`ADR-0001` (`docs/decisions/ADR-0001-computer-provider-contract-shape.md`)
argues why: the remote-agent protocol's axiom M1 ("no substrate API: no
status query, no exec, no log fetch, no kill") forbids exactly the surface
a computer needs, and its invariant I3 ("presence is the status") has no
referent for a principal with no Nostr keypair. This document reuses that
protocol's invocation mechanics — executable-name discovery, one process
per operation, JSON on stdin/stdout, exit code as the trust bit — and
defines its own lifecycle, ownership, error, and evidence model on top.

This is Milestone A of `ROADMAP.md`: the contract itself, plus the schemas
and conformance-fixture format two independent providers (a mock and a
real one) must satisfy identically. It does not ship a provider. The mock
provider and the Orgo adapter (Milestone B) are follow-on work against this
document.

## Scope and Non-Goals

In scope: discovery and invocation of a `buzz-computer-<id>` binary,
request/response schemas for every lifecycle operation, the capability
negotiation model, the error and retry taxonomy, the evidence/usage/cost
event schema published back into the workspace, and the secret-reference
rule providers and launchers must both honor.

Out of scope, deliberately, matching the posture of `docs/remote-agents.md`:

- **What an agent does with a computer.** Tool selection, task planning,
  and the Super Browser routing policy (Milestone D / issue #5) that
  decides *whether* to use the assigned computer's browser are harness and
  policy layer concerns, not this contract's.
- **Malicious-provider containment.** A provider binary receives
  substrate credentials by design. This contract bounds what a provider
  can make the launcher believe (discovery-only resolution, output caps,
  secret redaction) but cannot make a hostile provider safe. Running a
  provider is a trust decision the UI must surface, not one this document
  can eliminate.
- **Substrate security.** Orgo account isolation, Kubernetes namespace
  scoping, or local-VM sandboxing are provider-specific and stated in each
  provider's own binding document (e.g. a future `docs/computer-provider-orgo.md`),
  not here.
- **Liveness of the substrate.** That a VM boots, that an image pulls —
  empirical, not formal. This contract specifies only how such failures are
  *reported* (§Errors).

## System Model

Four principals:

- **Launcher** `L` — any caller that owns an agent's configuration record
  and invokes computer-provider binaries: the desktop app, `buzz-cli`, a
  Hermes harness process, or a script. Not assumed trusted by the provider;
  assumed trusted by the workspace it acts on behalf of.
- **Provider** `P` — an executable `buzz-computer-<id>`, invoked one process
  per operation: JSON request on stdin, JSON response on stdout, exit code
  carrying one bit (zero = output trustworthy, nonzero = failure regardless
  of stdout body — mirrors `docs/remote-agents.md` §Invocation). Untrusted
  by `L` for everything except the specific operation it is asked to
  perform. All of `P`'s stdout is treated as hostile input (structurally
  validated, size-capped, never `eval`'d, never templated into a shell
  command).
- **Computer** `C` — the substrate resource `P` provisions or attaches to: a
  VM, container, or managed desktop with persistent disk and login state.
  Opaque to `L`; `L` never talks to `C` directly except through `P`'s
  `connect` operation, which yields a human-facing takeover surface, not an
  API.
- **Owner** `O` — the Buzz agent identity (a pubkey) a computer is assigned
  to. Exactly one at a time per computer; reassignment is an explicit
  `assign`/`clone` operation, never implicit.

Unlike the remote-agent protocol, there is no relay-presence status signal
here (I3 has no referent — see ADR-0001), so **status is a provider RPC,
not a relay derivation**: `L` calls `status(computer_id)` and gets a direct
answer. This is the central way this contract differs in shape from
`docs/remote-agents.md`, and it is why M1's "no substrate API" restriction
does not apply to this document — a computer provider's entire job is
being a substrate API, scoped to one computer at a time and mediated
through the same untrusted-output handling as the remote-agent protocol
uses for `deploy`.

## Invocation Model

Reused verbatim from `docs/remote-agents.md` §Invocation, restated for this
contract's namespace:

- A provider is any executable on `L`'s machine or `PATH` named
  `buzz-computer-<id>`. Discovery is zero-registration: `L` looks for
  binaries matching that prefix, the same mechanism `docs/remote-agents.md`
  uses for `buzz-backend-<id>`.
- One process per operation. `L` writes a single JSON request object to the
  child's stdin, closes it, and reads a single JSON response object from
  stdout. There is no persistent session and no `request_id` correlation
  need (mirrors the remote-agent protocol's reasoning: one request, one
  response, nothing to correlate).
- The process exit code is authoritative: zero means the stdout body is
  trustworthy for that operation's schema; nonzero means treat the
  operation as failed regardless of what stdout contains, and surface
  stderr (capped, redacted — §Secret-reference rules) as diagnostic
  context only.
- `PROTOCOL_VERSION` is a `u32`, currently `1`. A provider declares the
  protocol version it speaks in its `info` response; a launcher that
  requires a newer version than the provider declares MUST refuse rather
  than guess at compatibility.

## Capability Negotiation

`info` is pure — no substrate contact — exactly like the remote-agent
protocol's `info`, because a launcher must be able to render a
configuration form or a "not supported" state before any credential or
cluster/account access is known to exist.

```json
{"op": "info"}
```

Response:

```json
{
  "ok": true,
  "name": "orgo",
  "version": "0.1.0",
  "protocol_version": 1,
  "description": "Persistent Orgo-hosted computers for Buzz agents",
  "config_schema": { "...": "provider_config JSON Schema" },
  "capabilities": {
    "provision": true,
    "assign": true,
    "clone": false,
    "exec": true,
    "shell_allowlist_enforced": true,
    "screenshot": true,
    "connect_takeover": true,
    "upload": true,
    "download": true,
    "usage_reporting": true,
    "cost_reporting": true,
    "max_concurrent_computers": 10
  }
}
```

Every capability is a named boolean or bound, never a version string a
launcher must parse to infer support — matching this contract's own house
rule (§Errors) that ambiguity is a spec bug. A launcher MUST NOT call an
operation the provider's `capabilities` marks `false`; a provider MUST
answer such a call with `unsupported_operation` (§Errors) rather than a
silent partial no-op, as a defense against launcher bugs.

`shell_allowlist_enforced: false` is a permitted but flagged capability —
`docs/ETHOS_ARCHITECTURE.md` names "unrestricted shell for every role" as
an unsafe default, so a launcher SHOULD surface this capability value to
the human operator before assigning a computer with unrestricted `exec` to
an unattended agent.

## Operations

Every operation below follows the same envelope shape as `info`: a tagged
request (`{"op": "<name>", ...fields}`) and a flat response
(`{"ok": bool, ...fields}` or `{"ok": false, "error": {...}}`, §Errors).

| Operation | Idempotent | Requires existing `computer_id` |
|---|---|---|
| `info` | yes (pure) | no |
| `provision` | yes, keyed by `request_key` (§Idempotency) | no |
| `assign` | yes | no (takes an external computer reference) |
| `start` | yes | yes |
| `stop` | yes | yes |
| `restart` | no — see §Idempotency | yes |
| `status` | yes (pure read) | yes |
| `screenshot` | yes (pure read) | yes |
| `connect` | yes (pure read — returns a handle, does not mutate) | yes |
| `exec` | no, unless the command itself is idempotent (provider cannot know this — §Idempotency) | yes |
| `upload` | yes, keyed by destination path + content hash | yes |
| `download` | yes (pure read) | yes |
| `clone` | yes, keyed by `request_key` | yes (source) |
| `destroy` | yes | yes |
| `usage` | yes (pure read) | yes |

Request/response bodies:

**`provision`** — create a new computer from a controlled template.

```json
{
  "op": "provision",
  "owner_pubkey": "<64-hex agent pubkey>",
  "request_key": "<launcher-generated idempotency key, opaque>",
  "template": "default",
  "resources": {"cpu": 2, "memory_mb": 4096, "disk_gb": 20},
  "policy": {"shell_allowlist": ["git", "curl", "node"], "network": "default"},
  "provider_config": {"...": "provider-specific, secret-free (§Secret-reference rules)"}
}
```

```json
{"ok": true, "computer_id": "orgo-c-8f2a...", "state": "provisioning"}
```

Two `provision` calls with the same `request_key` MUST return the same
`computer_id` and MUST NOT create a second computer — the idempotency key
exists because `L` cannot always tell whether a prior call's response was
lost after the provider committed the side effect (same reasoning as
`docs/remote-agents.md`'s deploy retry handling).

**`assign`** — attach an already-existing, externally-provisioned computer
to an owner, rather than creating one.

```json
{"op": "assign", "owner_pubkey": "<hex>", "external_ref": "<provider-defined>"}
```

```json
{"ok": true, "computer_id": "orgo-c-8f2a...", "state": "stopped"}
```

**`start` / `stop` / `restart`**

```json
{"op": "start", "computer_id": "orgo-c-8f2a..."}
```

```json
{"ok": true, "computer_id": "orgo-c-8f2a...", "state": "running"}
```

`restart` is `stop` then `start` from the provider's point of view and is
NOT idempotent in the sense the others are: calling it twice in immediate
succession is a valid request for two restarts, not a duplicate of one.
Providers MUST NOT deduplicate `restart` calls; launchers that want
at-most-once restart semantics must implement their own client-side
debounce.

**`status`**

```json
{"op": "status", "computer_id": "orgo-c-8f2a..."}
```

```json
{
  "ok": true,
  "computer_id": "orgo-c-8f2a...",
  "state": "running",
  "owner_pubkey": "<hex>",
  "since": "2026-08-14T18:00:00Z",
  "last_heartbeat": "2026-08-14T18:04:12Z",
  "detail": "healthy"
}
```

`state` is one of the §Lifecycle states. `last_heartbeat` lets a launcher
apply its own staleness bound analogous to `docs/remote-agents.md`'s
`PRESENCE_TTL_SECS`, but the bound is a launcher-side policy choice here,
not a protocol constant — there is no relay involved (§System Model).

**`screenshot`**

```json
{"op": "screenshot", "computer_id": "orgo-c-8f2a..."}
```

```json
{"ok": true, "computer_id": "orgo-c-8f2a...", "media": {"mime": "image/png", "data_base64": "..."}}
```

A launcher publishing this as workspace evidence MUST upload the decoded
bytes through the existing Blossom media path and reference it by hash, not
inline the base64 into a Nostr event (§Evidence schema).

**`connect`** — returns a human-takeover handle, never raw substrate
credentials.

```json
{"op": "connect", "computer_id": "orgo-c-8f2a...", "purpose": "human_takeover"}
```

```json
{"ok": true, "computer_id": "orgo-c-8f2a...", "connect_url": "https://...", "expires_at": "2026-08-14T18:15:00Z"}
```

`connect_url` MUST be short-lived and single-purpose (view/control the one
computer, nothing else the provider account can reach). A provider whose
underlying API only offers long-lived or account-wide URLs does not conform
and MUST report `capabilities.connect_takeover: false` instead of handing
one back.

**`exec`**

```json
{
  "op": "exec",
  "computer_id": "orgo-c-8f2a...",
  "command": "git",
  "args": ["status"],
  "timeout_seconds": 30
}
```

```json
{"ok": true, "computer_id": "orgo-c-8f2a...", "exit_code": 0, "stdout": "...", "stderr": "...", "truncated": false}
```

A provider MUST reject (`policy_denied`, §Errors) any `command` not present
in the computer's configured `shell_allowlist` when
`capabilities.shell_allowlist_enforced` is `true`. Output is capped
(provider-defined, reported via `truncated`) — same untrusted-output
posture as `docs/remote-agents.md` applies to `stdout`/`stderr` here: a
launcher must treat it as display data, never as something to `eval`.

**`upload` / `download`** — file transfer to/from the computer's
filesystem, content-addressed for idempotency on `upload`.

```json
{"op": "upload", "computer_id": "orgo-c-8f2a...", "path": "/home/agent/artifact.pdf", "content_hash": "sha256:...", "data_base64": "..."}
```

```json
{"ok": true, "computer_id": "orgo-c-8f2a...", "path": "/home/agent/artifact.pdf", "content_hash": "sha256:..."}
```

**`clone`** — produce a new computer, seeded from an existing one's disk
state, under a different (or the same) owner.

```json
{"op": "clone", "computer_id": "orgo-c-8f2a...", "request_key": "<idempotency key>", "target_owner_pubkey": "<hex>"}
```

```json
{"ok": true, "computer_id": "orgo-c-9b71...", "source_computer_id": "orgo-c-8f2a...", "state": "provisioning"}
```

**`destroy`**

```json
{"op": "destroy", "computer_id": "orgo-c-8f2a..."}
```

```json
{"ok": true, "computer_id": "orgo-c-8f2a...", "state": "destroyed"}
```

Calling `destroy` on an already-destroyed `computer_id` MUST return
`{"ok": true, "state": "destroyed"}`, not an error — destruction is a
terminal idempotent state, matching `docs/remote-agents.md`'s GC posture of
treating re-collection of an already-gone resource as success, not failure.

**`usage`**

```json
{"op": "usage", "computer_id": "orgo-c-8f2a...", "since": "2026-08-14T00:00:00Z", "until": "2026-08-14T23:59:59Z"}
```

```json
{
  "ok": true,
  "computer_id": "orgo-c-8f2a...",
  "interval": {"since": "2026-08-14T00:00:00Z", "until": "2026-08-14T23:59:59Z"},
  "compute_seconds": 41230,
  "cost": {"amount": "1.24", "currency": "USD"}
}
```

## Lifecycle

```text
              provision/assign
                     │
                     ▼
             ┌───────────────┐
     ┌──────▶│  provisioning │
     │       └───────┬───────┘
     │               │ ready
     │               ▼
     │       ┌───────────────┐   start   ┌─────────┐
     │       │    stopped    │──────────▶│ running │
     │       └───────┬───────┘◀──────────└────┬────┘
     │               │              stop        │
     │               │ destroy                  │ error
     │               ▼                          ▼
     │       ┌───────────────┐          ┌───────────────┐
     └───────│   destroying  │◀─────────│     error     │
             └───────┬───────┘  destroy └───────────────┘
                     │
                     ▼
             ┌───────────────┐
             │   destroyed   │  (terminal, idempotent — see `destroy`)
             └───────────────┘
```

`restart` is `running → stopped → running` performed by the provider as one
operation, not two client-visible transitions. `error` is reachable from
`provisioning`, `running`, or a failed `start`/`stop`, and is recoverable
only via `restart`, `stop`, or `destroy` — a provider MUST NOT silently
self-heal out of `error` between `status` polls without the launcher having
requested one of those three operations, so that "why did this change"
always has an operation to point to.

## Ownership Model

- A computer has exactly one `owner_pubkey` at a time. `provision` and
  `assign` set it; `clone` sets a (possibly different) owner on the new
  computer without touching the source's owner.
- The launcher, not the provider, is the source of truth for which Buzz
  agent a `computer_id` belongs to, published as a workspace event
  (§Evidence schema, `computer.assigned`) — the provider's own bookkeeping
  of `owner_pubkey` is a courtesy field for `status`/audit cross-checks, not
  the authoritative record. This mirrors `docs/remote-agents.md`'s stance
  that persisted state lives with the trusted party (there, `D`; here, the
  workspace) and the untrusted executable's view of that state is
  advisory.
- A provider MUST reject `exec`/`upload`/`download`/`connect` for a
  `computer_id` whose `owner_pubkey` does not match the caller-asserted
  owner in the request, if the request includes one; providers that cannot
  make this check (no owner tracking) MUST report so via `capabilities` and
  push the enforcement obligation onto the launcher instead of claiming
  false safety.

## Idempotency

Operations are idempotent as marked in the §Operations table. The general
rule: any operation that creates a new resource (`provision`, `clone`) or
transfers content keyed by its own hash (`upload`) takes a
launcher-generated idempotency key (`request_key` or `content_hash`) and
MUST return the prior result on a repeated call with the same key, not
create a duplicate. Operations that only change a state machine's current
state (`start`, `stop`, `destroy`) are naturally idempotent because the
target state, not the transition, is what the response reports. `restart`
and `exec` are the two deliberate non-idempotent exceptions (§Operations),
and providers MUST NOT paper over that by inventing implicit
deduplication — an agent that means to run `exec git commit` twice must not
have the second one silently dropped.

## Errors

Every failure response has the shape:

```json
{
  "ok": false,
  "error": {
    "code": "quota_exceeded",
    "message": "human-readable, provider-authored, treated as untrusted display text",
    "category": "permanent",
    "retryable": false
  }
}
```

`category` is one of three, and it — not the specific `code` — is what a
launcher's retry logic must branch on, so that a provider inventing a new
`code` tomorrow never silently breaks a launcher's retry behavior:

- **`transient`** — the same request may succeed later without any change
  (`rate_limited`, `substrate_unavailable`, `timeout_ambiguous`). `retryable`
  is `true`. A launcher SHOULD retry with backoff, using the same
  idempotency key for any operation that has one.
- **`permanent`** — the request will not succeed as sent
  (`invalid_config`, `unauthorized`, `quota_exceeded`, `unsupported_operation`,
  `policy_denied`, `not_found`). `retryable` is `false`. Retrying without
  changing the request is a launcher bug, not a provider fault.
- **`integrity`** — the outcome is genuinely unknown (`timeout_ambiguous`
  belongs here as much as in transient, depending on cause — a provider
  MUST pick one consistently per code, not vary it call to call). A
  launcher MUST reconcile via `status` (or `provision`/`clone`'s
  idempotency key) before deciding whether to retry, exactly as
  `docs/remote-agents.md` requires desktop-side reconciliation after an
  ambiguous `deploy`.

A nonzero exit code with unparseable or missing stdout is always treated as
`{"category": "integrity", "retryable": "reconcile-first"}` regardless of
what (if anything) the process wrote — the exit-code-as-trust-bit rule
(§Invocation) means a launcher cannot trust a nonzero-exit process's claim
about its own error category either.

## Evidence, Usage, and Cost Event Schema

Per this repo's convention (`AGENTS.md` §Key Patterns: "Prefer Nostr events
over new HTTP endpoints"), computer-provider evidence is modeled as Buzz
event kinds, not a side-channel API. This document reserves the range
**50000–50999** for computer-provider events — the next free block after
Media (49000–49999) in `crates/buzz-core/src/kind.rs`'s registry as of this
writing. `47000–47999` ("User groups") is already reserved for unrelated,
unimplemented work and is not available. Registering the actual `u32`
constants in `kind.rs` is deferred to the PR that lands the mock provider
(Milestone A, PR 2) or the Orgo adapter (Milestone B), whichever needs them
first — this document fixes the *shape*, not the final integers, so a
second reservation collision is a rebase problem, not a design one.

Proposed kinds, all regular (stored, relay-fanned-out) events tagged to the
owning agent's channel and `p`-tagged to `owner_pubkey`:

- **`computer.assigned`** (`50001`) — workspace's authoritative
  owner-mapping record (§Ownership model). Content: `{computer_id,
  provider_id, owner_pubkey, template_or_external_ref}`.
- **`computer.lifecycle`** (`50002`) — one event per state transition
  (§Lifecycle). Content: `{computer_id, from_state, to_state, at,
  triggered_by: "agent" | "human" | "policy"}`.
- **`computer.evidence`** (`50003`) — a `screenshot` or `exec` result kept
  for audit. Content references media by hash
  (`{computer_id, kind: "screenshot" | "exec_result", media_ref: "blossom
  hash or exec transcript hash", op_summary}`) — never inline secrets or raw
  base64 (§Secret-reference rules).
- **`computer.usage`** (`50004`) — periodic, from `usage()`. Content:
  `{computer_id, interval: {since, until}, compute_seconds}`.
- **`computer.cost`** (`50005`) — periodic or per-operation, from `usage()`
  or provider-pushed billing callbacks (out of scope for this contract's
  RPC surface, but the event shape is shared). Content: `{computer_id,
  interval, amount, currency}`.

These mirror the shape of the existing `buzz-workflow` event family
(`KIND_WORKFLOW_STEP_STARTED` etc., `crates/buzz-core/src/kind.rs:556`) —
one kind per lifecycle/evidence moment rather than one kind with a
polymorphic `type` field — for the same reason: relay-side filtering by
`kinds` (a hard requirement per this repo's p-gate, `AGENTS.md` §Common
Gotchas 2) needs a distinct integer per queryable moment.

## Secret-Reference Rules

Mirrors `docs/remote-agents.md` invariant I2 ("No secrets in
configuration") exactly, restated for this contract:

- `provider_config` (in `provision`/`assign`) and any persisted,
  UI-rendered settings object MUST NOT carry secret material: flat object,
  scalar values only, and any field whose name word-splits to contain
  `secret|password|token|key|credential` is rejected by the launcher before
  it ever reaches a provider process. A field that legitimately holds a
  path or public identifier and trips the lint MUST be renamed (e.g.
  `identity_file`, not `ssh_key_path`) rather than have the lint weakened —
  same accepted-false-positive trade `docs/remote-agents.md` makes.
- Provider authentication (an Orgo API key, a cloud credential) comes from
  **ambient provider configuration** resolved by the `buzz-computer-<id>`
  process itself at invocation time — an OS keychain entry, a local
  untracked env file, or a secret-manager reference the provider resolves —
  never from a field inside the JSON request/response envelope this
  document specifies. The wire protocol carries operational parameters
  (`computer_id`, `template`, `resources`), not credentials.
- `exec`/`upload`/`download` payloads (command args, file contents) are
  agent-directed data, not secrets by default, but a provider MUST redact
  any output matching its own credential material before writing to
  stdout — a provider that echoes its own Orgo API key back in a `stderr`
  trace on error is non-conforming.
- Screenshots and exec transcripts kept as evidence (§Evidence schema) are
  exactly the kind of place a stray credential (a logged-in browser
  session, a `printenv` in a shell transcript) leaks by accident. Providers
  and launchers publishing `computer.evidence` events SHOULD apply the same
  secret-scan discipline `CONTRIBUTING_ETHOS.md` requires of code
  contributions to the evidence content itself before it is persisted.

## Conformance Fixtures

Milestone A's acceptance evidence (`ROADMAP.md`) is "two provider
implementations, including the mock, pass the same lifecycle and
failure-path fixtures." This document fixes the fixture *format* so the
mock provider and the Orgo adapter (both Milestone B+ work, not this PR)
can be written against a shared, versioned test corpus rather than each
author inventing their own:

```text
tests/fixtures/computer-provider-wire/
  info.json                       # request + expected response shape (not exact values)
  provision-success.json
  provision-idempotent-replay.json  # same request_key twice → identical computer_id
  provision-permanent-error.json    # e.g. invalid_config
  start-stop-restart-cycle.json
  status-unknown-computer.json      # not_found, permanent
  exec-policy-denied.json           # command outside shell_allowlist
  exec-timeout-ambiguous.json       # integrity category
  destroy-already-destroyed.json    # idempotent success, not error
  destroy-then-status.json          # status on a destroyed computer_id
```

Each fixture is a request/response pair (or sequence, for the cycle and
replay cases) asserting on `ok`, `error.category`, and the state-machine
fields — never on provider-specific free text (`error.message`,
`status.detail`) — so a conforming provider is not forced to match another
provider's wording. This is a direct parallel to
`crates/buzz-backend-kubernetes/tests/fixtures/provider-wire/` and
`tests/wire_fixtures.rs` for the remote-agent protocol; the conformance
runner for this contract should follow the same structure when it is
built, so both provider families are exercised the same way in CI.

## Open Questions

Flagged for Milestone B (Orgo adapter), not blocking this contract:

- The exact ambient-config resolution mechanism for provider credentials
  (§Secret-reference rules) — keychain vs. local env file vs. a workspace
  secret-manager integration — depends on what Orgo's actual auth model
  requires and should be decided against that, not speculated here.
- Whether `clone` needs cross-provider portability (Milestone G:
  "Migration between computer providers") or only same-provider cloning for
  a first implementation. This document's `clone` op assumes same-provider;
  cross-provider migration is a distinct, harder operation (source and
  target speak different `buzz-computer-<id>` binaries) that should get its
  own ADR if and when Milestone G is scoped.
- Whether `usage`/`cost` should also support a push model (provider calls
  back into the workspace) instead of launcher-polled `usage()`, once a
  real provider's billing API shape is known.

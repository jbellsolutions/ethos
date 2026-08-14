# Ethos Roadmap

The roadmap is organized by dependencies and evidence, not dates. “Complete” means implemented and verified against the acceptance evidence—not merely designed.

## Status key

- ✅ Available in the inherited Buzz foundation
- 🟡 Specification or implementation in progress
- ⬜ Planned and unclaimed
- 🔒 Blocked by a named dependency

## Foundation

- ✅ Fork retains full Buzz history and Apache-2.0 license
- ✅ `block/buzz` configured as the upstream source
- ✅ Ethos thesis, architecture, getting-started, and contribution documentation
- ✅ Issues and Discussions enabled for public collaboration
- 🟡 Repository documentation checks and collaboration issue set

## Milestone A — Versioned computer-provider contract

**Dependency:** Existing Buzz remote-agent/provider protocol inspection.

- ✅ Architecture decision record comparing extension versus new contract ([ADR 0001](docs/adr/0001-computer-provider-contract.md))
- ✅ Capability schema ([docs/computer-provider.md](docs/computer-provider.md#capability-negotiation))
- ✅ Lifecycle operation schema ([docs/computer-provider.md](docs/computer-provider.md#lifecycle-operations))
- ✅ Error and retry taxonomy ([docs/computer-provider.md](docs/computer-provider.md#error-taxonomy))
- ✅ Evidence, usage, and cost event schema ([docs/computer-provider.md](docs/computer-provider.md#evidence-usage-and-cost-events)) — bridging into Buzz workspace events themselves stays 🔴 aspirational, tracked under Milestone C's approval event bridge
- ✅ Secret-reference rules ([docs/computer-provider.md](docs/computer-provider.md#secret-reference-rule), enforced in code by `validate_no_plaintext_secrets`)
- ✅ Mock provider (`crates/buzz-computer-provider`, binary `buzz-computer-mock`)
- ✅ Provider conformance test suite (`crates/buzz-computer-provider/tests/wire_fixtures.rs`, 13 cases against the built binary)

**Acceptance evidence:** Two provider implementations, including the mock, pass the same lifecycle and failure-path fixtures. The mock passes the full suite; a second implementation (the Orgo adapter, [issue #3](https://github.com/jbellsolutions/ethos/issues/3)) is in progress in parallel and this milestone is not complete until it also passes.

## Milestone B — Orgo computer provider

**Dependency:** Milestone A.

- ⬜ Orgo authentication through secret references
- ⬜ Assign existing computer
- ⬜ Provision from controlled template
- ⬜ Start, stop, restart, status
- ⬜ Screenshot and connection/takeover
- ⬜ Files and constrained shell capabilities
- ⬜ Agent-to-computer ownership mapping
- ⬜ Usage and cost reporting
- ⬜ Idempotency, failure, and teardown tests

**Acceptance evidence:** A test Buzz agent receives a task, starts or resumes its assigned Orgo computer, completes a browser action, returns verifiable evidence, and stops according to policy without exposing credentials.

## Milestone C — Hermes harness package

**Dependency:** Stable ACP launch/configuration mapping.

- ⬜ Reproducible Hermes harness definition
- ⬜ Model/provider configuration references
- ⬜ Skill and memory persistence policy
- ⬜ MCP and computer-provider tool registration
- ⬜ Approval event bridge
- ⬜ Usage reporting into Buzz events
- ⬜ Crash/restart/session-continuation tests

**Acceptance evidence:** A Hermes-backed agent can be created from the Ethos interface, mentioned in a channel, call allowed tools, survive a restart, and return evidence to the originating thread.

## Milestone D — Super Browser policy and execution

**Dependency:** Milestones B and C.

- ⬜ Direct API and deterministic HTTP lanes
- ⬜ Assigned Orgo browser lane
- ⬜ Optional external-browser provider interface
- ⬜ Provider readiness and capability checks
- ⬜ Cost, retry, fallback, and evidence policies
- ⬜ Disposable isolation policy for untrusted sites
- ⬜ Browser task benchmark harness

**Acceptance evidence:** Representative tasks are routed by declared policy, provider selection is recorded, fallbacks are tested, and cost per verified completion is measurable.

## Milestone E — Agent computer product surface

**Dependency:** Milestone B; richer task data from C/D.

- ⬜ Assigned-computer card on agent profile
- ⬜ Status and heartbeat
- ⬜ Screenshot/activity view
- ⬜ Start, stop, restart
- ⬜ Open desktop / human takeover
- ⬜ Current task and evidence timeline
- ⬜ Resource use, cost, and budget
- ⬜ Approval queue and policy summary
- ⬜ Responsive desktop/web behavior

**Acceptance evidence:** A user can inspect and control an agent's computer without provider-console access, and every lifecycle action creates an auditable result.

## Milestone F — Security and operations

**Dependency:** All prior execution milestones.

- ⬜ Per-agent credential isolation
- ⬜ Tool and shell allowlists
- ⬜ External-action approval classes
- ⬜ Budget enforcement and alerts
- ⬜ Orphan reaper and idle shutdown
- ⬜ Backup and disaster-recovery guidance
- ⬜ Secret and dependency scanning
- ⬜ Threat model and operator runbooks

**Acceptance evidence:** Destructive and unauthorized scenarios fail closed; orphaned resources are detected; recovery and credential rotation are exercised.

## Milestone G — Provider diversity

**Dependency:** Stable conformance suite from Milestone A.

- ⬜ Local/self-hosted computer implementation
- ⬜ Kubernetes computer implementation or adaptation
- ⬜ Optional browser-only providers through Super Browser
- ⬜ Migration between computer providers
- ⬜ Export/import of agent configuration and non-secret state

**Acceptance evidence:** An agent can move between two non-mock computer providers without changing its Buzz identity or losing workspace history.

## Contribution rules for roadmap work

1. Open or claim an issue before a large implementation.
2. Define acceptance evidence in the issue.
3. Keep provider-specific code behind the common contract.
4. Do not store credentials in fixtures, events, screenshots, or logs.
5. Update this roadmap only after verification lands.
6. Offer generally useful Buzz fixes upstream.

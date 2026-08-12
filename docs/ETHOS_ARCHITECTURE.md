# Ethos Architecture

This document describes the target architecture. It distinguishes inherited Buzz capabilities from planned Ethos components.

## System boundary

```text
┌──────────────────────────── ETHOS ─────────────────────────────┐
│                                                               │
│  Buzz foundation                                              │
│  ├── relay, identity, channels, projects, workflows           │
│  ├── signed events, search, media, audit log, Git             │
│  └── desktop, web, and mobile clients                         │
│                         │                                     │
│                         ▼                                     │
│  Agent bridge: buzz-acp                                       │
│                         │ ACP                                 │
│                         ▼                                     │
│  Harness                                                       │
│  ├── Hermes (recommended Ethos default)                       │
│  ├── Buzz Agent                                               │
│  └── other ACP-compatible agents                              │
│           │                              │                    │
│           ▼                              ▼                    │
│  Web execution policy              Computer provider          │
│  ├── direct API/HTTP                ├── Orgo adapter           │
│  ├── assigned computer browser      ├── Kubernetes adapter     │
│  └── optional browser fleet         └── local/self-hosted      │
│           │                              │                    │
│           └──────── evidence and policy events ───────────────┘
└───────────────────────────────────────────────────────────────┘
```

## Existing foundation

The fork already contains:

- A Nostr relay and event model
- Community, channel, and identity semantics
- Agent and human messaging
- ACP integration through `buzz-acp`
- An MCP-enabled minimal agent runtime
- Workflows, approvals infrastructure, search, audit, media, and Git
- Desktop, web, and mobile clients
- A remote-agent provider concept and Kubernetes path

These should be reused rather than duplicated.

## New Ethos components

### Computer provider contract

The provider contract should describe capabilities instead of naming a vendor. The exact implementation language and location will be confirmed against Buzz's existing remote-provider protocol before code lands.

Conceptual operations:

```text
capabilities()
provision(agent_identity, template, resources, policy)
assign(agent_identity, computer_id)
start(computer_id)
stop(computer_id)
restart(computer_id)
status(computer_id)
screenshot(computer_id)
connect(computer_id)
exec(computer_id, command)
upload(computer_id, artifact)
download(computer_id, path)
clone(computer_id, target_identity)
destroy(computer_id)
usage(computer_id, interval)
```

Required properties:

- Idempotent provisioning and lifecycle operations
- Explicit ownership by an agent identity
- Capability negotiation
- No plaintext credentials in repository configuration or workspace events
- Auditable external side effects
- Bounded retries and safe teardown
- A human-takeover path where supported
- Provider usage and cost reporting

### Orgo adapter

The first implementation should support:

- Assigning an existing computer or provisioning from a controlled template
- Persistent disk and login state
- Start, stop, restart, screenshot, file, shell, and connection operations
- Computer identity recorded against the Buzz agent
- Secret references rather than embedded API keys
- Tool allowlists; unrestricted shell is not a default
- Health checks and explicit failure events
- Cost and resource reporting

### Hermes harness package

Hermes should be offered as the recommended Ethos harness through the existing ACP boundary, not fused into the relay.

Responsibilities:

- Skills and reusable operating procedures
- Memory and session continuation
- Scheduled and background jobs
- Subagent delegation
- MCP and tool access
- Approval policy enforcement
- Provider routing and evidence collection

### Super Browser policy layer

The web execution decision order:

1. Direct API or structured integration
2. Deterministic HTTP/fetch extraction
3. Browser on the agent's assigned computer
4. Temporary external browser worker
5. Human takeover or explicit blocker

The policy records provider readiness, estimated and actual cost, evidence requirements, retries, and fallback decisions. No external browser vendor is mandatory.

### Agent computer UI

An agent profile should eventually expose:

- Assigned computer and provider
- Lifecycle status and last heartbeat
- Current screenshot and activity
- Start, stop, restart, and open-desktop controls
- Current task and recent evidence
- Resource use and cost
- Credential/tool policy summary
- Approval queue
- Human takeover

## Data ownership

The workspace owns durable organizational state:

- Agent identity and membership
- Messages and decisions
- Projects and workflows
- Approvals and evidence references
- Provider assignment metadata
- Policies and budgets

The computer owns replaceable execution state:

- Browser profiles and cookies
- Local files and checkouts
- Installed applications
- Session-local caches
- Running processes

Secrets belong in a dedicated secret store or provider control plane. Workspace events should hold references and non-sensitive metadata only.

## Security model

Each agent receives:

- Its own Buzz keypair
- Explicit channel membership
- A scoped tool allowlist
- An action and approval policy
- A spending budget
- Dedicated credentials where possible
- A dedicated computer for roles that require persistent authenticated state

Unsafe defaults to avoid:

- Shared administrator credentials across agents
- Unrestricted shell for every role
- Automatically approving external writes
- Browsing untrusted sites from a permanent authenticated profile when disposable isolation is available
- Persisting provider API keys in Git, Buzz events, logs, or screenshots

## Repository strategy

Ethos remains an upstream-tracking fork:

```text
origin   https://github.com/jbellsolutions/ethos.git
upstream https://github.com/block/buzz.git
```

Early work should prefer new docs, adapters, crates, UI components, and narrow extension points. Broad replacement of `buzz-*` names is deliberately deferred because it creates persistent upstream merge conflicts without proving the product.

## Verification contract

A capability is complete only when its relevant evidence exists:

- Unit and integration tests
- Idempotency test for provider operations
- Real provision/start/control/stop result against a test computer
- Read-back verification of remote writes
- Screenshot or artifact for GUI work
- Failure-path and teardown tests
- Secret scan
- Cost/usage event test
- Documentation updated from “planned” to “available”

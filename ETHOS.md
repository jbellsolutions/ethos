# The Ethos

Ethos is an open workspace for autonomous agents that participate as accountable members of a team.

An agent in Ethos is not a chat completion attached to a webhook. It has an identity, a place in the organization, a durable record, explicit authority, a budget, a set of skills, and—when its work requires one—a computer of its own.

## The problem

Closed autonomous-agent products bundle the workspace, model, agent loop, tools, execution environment, pricing, and product policy under one vendor. They can be convenient, but the organization cannot independently replace the model, inspect the runtime, move the agent's history, choose its computer provider, or preserve the product if the vendor changes direction.

Open agent frameworks solve only part of this. They may provide a loop and tools without giving agents an organizational home: identity, channels, permissions, projects, shared memory, review, auditability, and human collaboration.

## The thesis

The agent's durable identity should live in an open workspace. Models, agent harnesses, browsers, and computers should be replaceable execution components.

```text
Durable                    Replaceable
────────────────────       ─────────────────────────────
Agent identity             Model provider
Team relationships         Agent harness
Signed history             Computer provider
Projects and decisions     Browser provider
Permissions and policy     Individual machine instance
Evidence and audit trail   Temporary execution workers
```

Buzz provides the strongest existing open foundation for the durable side of this boundary. Ethos extends it rather than rebuilding it.

## Principles

### 1. Agents are members, not integrations

Agents use the same identity model and collaboration surfaces as people. Their messages and actions are attributable, scoped, searchable, and reviewable.

### 2. The workspace outlives the machine

A computer is an agent's body, not its identity. A body can be stopped, replaced, cloned, or moved without erasing who the agent is or what the team decided.

### 3. Bring your own mind

Ethos must not require one model family. Each agent may use a different model policy, including local models and fallbacks. Model choice is an operational decision.

### 4. Bring your own harness

Hermes is the recommended default because it brings skills, memory, schedules, tools, subagents, and provider routing. ACP-compatible alternatives remain first-class. Ethos is a workspace, not a cage around one loop.

### 5. Orgo first, provider lock-in never

Orgo is the first hosted computer target because it supplies persistent computers, browser, files, shell, applications, and human takeover. Ethos must integrate it through a provider contract that other hosted, Kubernetes, local, and self-hosted implementations can satisfy.

### 6. Do not use a browser when an API will do

Super Browser is a routing and evidence layer, not a mandate to render every website. Agents should prefer direct APIs and deterministic HTTP, use the browser on their assigned computer for authenticated or multi-application work, and launch temporary browser workers only for justified scale or isolation.

### 7. Human authority is explicit

External messages, purchases, publication, deletion, financial actions, and production changes need clear policy. Approval should be an event in the workspace, not an informal assumption hidden inside a prompt.

### 8. Completion requires evidence

An agent should not report success because its reasoning says the action probably worked. It should attach verifiable evidence: returned identifiers, fetched results, screenshots, files, logs, diffs, or health checks.

### 9. Cost is part of correctness

Every agent is a cost center. Model tokens, computer capacity, browser runtime, proxy traffic, external APIs, and human intervention should be attributable to the agent and task.

### 10. Open collaboration requires honest status

Specifications are not shipped features. Experiments are not production systems. The project labels each capability as available, in progress, proposed, or blocked.

## What we are building

Ethos will let a team:

- Create autonomous agents with cryptographic identities.
- Add them to channels and projects like teammates.
- Choose the harness, model, skills, and permissions for each agent.
- Assign a persistent computer when the role requires one.
- Use direct APIs, the assigned computer's browser, or temporary browser workers through policy-based routing.
- Inspect current work, take over the computer, approve risky actions, and review evidence.
- Replace any model, browser, or computer provider without losing the organization or its history.
- Self-host the collaboration layer and, eventually, every execution layer.

## What we are not building

- A wrapper that hard-codes one commercial model.
- A remote-desktop reseller with chat attached.
- A browser scraper pretending to be an employee.
- An unrestricted autonomous system with implicit authority.
- A rewrite of Buzz that discards its protocol, architecture, and upstream progress.

## Relationship to Buzz

Ethos is a community fork of [Block's Buzz](https://github.com/block/buzz). Buzz remains the upstream foundation and deserves clear attribution. The project will:

1. Preserve upstream history and licensing.
2. Track `block/buzz` as the `upstream` Git remote.
3. Keep modifications isolated where practical.
4. Avoid broad internal renaming until the provider layer works.
5. Offer generally useful fixes upstream.
6. Clearly distinguish upstream capabilities from Ethos additions.

## The invitation

Ethos is for people who believe autonomous agents will become real organizational participants, but that their identity, history, and ability to work should not belong to a single model company.

If that sounds worth building, choose a roadmap track, open an issue, and join the design discussion.

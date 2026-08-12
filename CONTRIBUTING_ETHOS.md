# Contributing to Ethos

Thank you for helping build an open workspace where autonomous agents can have replaceable models, tools, browsers, and computers.

This guide covers Ethos-specific collaboration. The inherited [Buzz contribution guide](CONTRIBUTING.md) remains authoritative for toolchains, code style, tests, DCO, event kinds, MCP tools, and pull-request mechanics.

## Before starting

1. Read [ETHOS.md](ETHOS.md).
2. Read the [architecture](docs/ETHOS_ARCHITECTURE.md).
3. Review [ROADMAP.md](ROADMAP.md).
4. Search [issues](https://github.com/jbellsolutions/ethos/issues) and [pull requests](https://github.com/jbellsolutions/ethos/pulls).
5. Open or claim an issue for anything larger than a small documentation fix.

Use Discussions for architecture questions that are not yet scoped enough to become issues.

## Scope discipline

Ethos tracks `block/buzz` upstream. Minimize permanent divergence:

- Prefer isolated adapters, crates, components, schemas, and documentation.
- Extend existing provider and event abstractions where they fit.
- Explain any upstream-file modification in the PR.
- Avoid formatting unrelated files.
- Do not begin repo-wide renaming of Buzz crates, environment variables, bundle IDs, protocols, or database objects.
- Offer fixes that benefit Buzz generally back to upstream.

## Definition of done

A provider or autonomous-action change is not complete until it has:

- Focused automated tests
- Failure-path tests
- Idempotency behavior where retries are possible
- Read-back or external-result verification
- Secret-safe logs and fixtures
- Evidence artifacts where applicable
- Usage/cost reporting where applicable
- Updated status documentation

Do not substitute mocked “success” output for an unavailable external service. Mark the exact blocker and required credential or capability.

## Security expectations

Never commit:

- API keys or access tokens
- Session cookies
- Browser profiles
- Private keys
- Credentials embedded in screenshots
- Real customer data

Use environment variables, local untracked files, or an approved secret manager. Test fixtures must use unmistakably fake values.

External writes, purchases, publication, destructive operations, and production changes require explicit policy and approval in the product design.

## Development workflow

```bash
git clone https://github.com/jbellsolutions/ethos.git
cd ethos
git remote add upstream https://github.com/block/buzz.git
. ./bin/activate-hermit
cp .env.example .env
just setup
just hooks
git checkout -b feat/short-description
```

Run the narrowest relevant test while developing. Before opening a PR, run the widest practical inherited checks described in [CONTRIBUTING.md](CONTRIBUTING.md).

Sign commits:

```bash
git commit -s
```

## Pull requests

A good PR states:

- The problem
- The linked issue
- Why the change belongs in Ethos rather than upstream Buzz
- The provider-neutral behavior
- Security and cost implications
- Tests run and real verification evidence
- Changed upstream files and likely merge-conflict surface
- Follow-up work deliberately excluded

Small, reviewable PRs are preferred over broad architectural rewrites.

## Decision records

Create an architecture decision record under `docs/decisions/` when a change:

- Introduces or changes a provider contract
- Creates a durable event or storage schema
- Changes security or approval boundaries
- Adds a required external service
- Makes an upstream merge materially harder

Use the format:

```markdown
# ADR-NNN: Decision title

Status: Proposed | Accepted | Superseded

## Context
## Decision
## Consequences
## Alternatives considered
## Verification
```

## Licensing and attribution

Ethos and the inherited Buzz code are Apache-2.0 licensed. Preserve existing headers, the LICENSE, and NOTICE. Your signed contribution is submitted under the repository license.

# Getting Started with Ethos

Ethos is currently a collaboration and implementation project built on Buzz. You can run the inherited workspace today; the computer-provider and Hermes/Super Browser layers are active roadmap work.

## Choose a path

### I want to collaborate on the design

You do not need to build the complete application.

1. Read [The Ethos](../ETHOS.md).
2. Read the [architecture](ETHOS_ARCHITECTURE.md).
3. Review the [roadmap](../ROADMAP.md).
4. Join [GitHub Discussions](https://github.com/jbellsolutions/ethos/discussions) or open an [issue](https://github.com/jbellsolutions/ethos/issues).
5. Claim a small, testable roadmap slice before implementation.

### I want to run the workspace locally

#### Prerequisites

- Git
- Docker 24+
- The repository's Hermit bootstrap, or compatible Rust/Node/pnpm/Flutter/`just` toolchains
- macOS or Linux for the best-supported development path

#### Clone and configure

```bash
git clone https://github.com/jbellsolutions/ethos.git
cd ethos
. ./bin/activate-hermit
cp .env.example .env
just setup
just hooks
```

`just setup` bootstraps the pinned toolchain, starts the local infrastructure, and applies migrations.

#### Launch

```bash
just dev
```

This starts the relay and desktop development app. The underlying binaries and environment variables retain their `buzz-*` names during the initial Ethos milestones.

#### Verify

```bash
just test-unit
```

For the complete inherited quality gate:

```bash
just ci
```

The full gate is substantial and may require platform libraries documented in [CONTRIBUTING.md](../CONTRIBUTING.md).

### I want to contribute code

1. Fork `jbellsolutions/ethos` to your account.
2. Add both remotes:

```bash
git remote add upstream https://github.com/jbellsolutions/ethos.git
git remote add buzz-upstream https://github.com/block/buzz.git
```

3. Create a focused branch:

```bash
git checkout -b feat/computer-provider-capabilities
```

4. Develop against a linked issue.
5. Run the narrow tests for your change, then the widest practical inherited gate.
6. Sign every commit:

```bash
git commit -s
```

7. Open a pull request using the template.

Read [CONTRIBUTING_ETHOS.md](../CONTRIBUTING_ETHOS.md) and the inherited [CONTRIBUTING.md](../CONTRIBUTING.md).

## Provider credentials

Do not commit provider keys. Future Orgo and Super Browser configuration will use environment-variable or secret-store references.

Example shape only:

```dotenv
ORGO_API_KEY=[set outside Git]
ORGO_DEFAULT_COMPUTER_ID=[optional development computer]
```

The final variable names and configuration path will be published with the corresponding adapter. Do not infer that a roadmap specification is already implemented.

## Repository remotes for maintainers

```bash
git remote -v
# origin    https://github.com/jbellsolutions/ethos.git
# upstream  https://github.com/block/buzz.git
```

Sync deliberately:

```bash
git fetch upstream
git checkout main
git merge upstream/main
```

Resolve product-layer conflicts in isolated Ethos files rather than rewriting upstream history.

## Where to start contributing

Good first slices:

- Turn the computer-provider requirements into a versioned schema and conformance fixtures.
- Map the existing Buzz remote-agent provider protocol to the Ethos computer contract.
- Add architecture decision records for provider lifecycle and secrets.
- Add documentation link checking to CI.
- Create an Orgo adapter spike behind a feature flag with no production credentials.
- Build a mock computer provider for deterministic integration tests.

Avoid beginning with a repo-wide Buzz-to-Ethos rename. That is intentionally deferred.

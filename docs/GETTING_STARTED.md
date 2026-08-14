# Getting Started with Ethos

Ethos is a collaboration and implementation project built on Buzz. You can run
the inherited workspace today, and the first provider-neutral computer layer is
available as the `ethos-computer` crate with an Orgo adapter and Hermes MCP
bridge. Desktop assignment and human-takeover UI remain the next integration
slice.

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
ORGO_WORKSPACE_ID=[your Orgo workspace UUID]
ORGO_COMPUTER_ID=[assigned computer]
ORGO_API_BASE_URL=https://www.orgo.ai/api
ETHOS_COMPUTER_ALLOW_EXEC=false
```

The MCP bridge uses `ORGO_COMPUTER_ID` for the one assigned computer it may
see. It exposes status, lifecycle, and screenshot tools by default. Shell
execution is deny-by-default and requires `ETHOS_COMPUTER_ALLOW_EXEC=true` in
the process environment after the agent policy grants that capability. Never
paste provider keys into Buzz messages or commit them to Git.

### Hermes MCP bridge

Build the bridge and register it as a stdio MCP server in Hermes:

```bash
cargo build -p ethos-computer --bin ethos-computer-mcp
```

```yaml
mcp_servers:
  ethos_computer:
    command: "/absolute/path/to/target/debug/ethos-computer-mcp"
    env:
      ORGO_API_KEY: "${ORGO_API_KEY}"
      ORGO_COMPUTER_ID: "${ORGO_COMPUTER_ID}"
      ETHOS_COMPUTER_ALLOW_EXEC: "false"
```

The provider API key stays in the process environment. The bridge never
returns it or Orgo's ephemeral human-connection token to the agent.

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
- Extend the shipped mock computer provider into conformance fixtures for every
  provider lifecycle and evidence operation.

Avoid beginning with a repo-wide Buzz-to-Ethos rename. That is intentionally deferred.

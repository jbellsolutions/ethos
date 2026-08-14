# Ethos Computer Provider

This crate defines the first provider-neutral computer contract for Ethos and
ships two implementations:

- `OrgoProvider` maps provisioning, lifecycle, screenshot, shell, connection,
  and deletion to Orgo's REST API.
- `MockComputerProvider` gives deterministic lifecycle and evidence behavior for
  tests without a cloud account.

The crate keeps durable computer metadata separate from connection tokens.
Orgo's VNC/WebSocket token is ephemeral and rotates on restart; callers must
not place it in workspace events or persistent agent records.

## Local smoke configuration

```bash
export ORGO_API_KEY='set-outside-git'
export ORGO_API_BASE_URL='https://www.orgo.ai/api' # optional
cargo test -p ethos-computer
```

The adapter does not log or serialize the API key. Real provisioning should be
performed only after an explicit provider/workspace policy grants the agent a
computer and budget.


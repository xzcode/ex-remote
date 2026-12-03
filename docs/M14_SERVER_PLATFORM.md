# M14 — Server Platform / 服务端平台

## Scope and implemented boundaries

M14 adds a separate local-only administration plane (Python 3.11+, SQLite, static responsive Web UI), not a public user login system and not a new remote control protocol. Existing Rust signaling remains responsible for TLS, device challenge, allowlist registration, routing, per-session local consent and encrypted negotiation. The platform neither sees media nor grants access. It can be hosted on a dedicated Linux management server and accessed through SSH port forwarding only.

| Package | Implementation |
|---|---|
| M14.1 | Private optional signaling snapshot, actual online connection/device counts, pending/approved routes and socket capacity |
| M14.2 | Operator accounts (admin and owner-scoped viewer), password hashing, bounded sessions, account disable, audit |
| M14.3 | Device public identity registration, owner and stable shard assignment, revision-checked changes, scoped allowlist export |
| M14.4 | Multiple registered signaling nodes, separate rotating report tokens, fresh/stale health, actual per-node counts, unknown enrollment reporting |
| M14.5 | Independent horizontal signaling shards; keep both endpoints of a session on the same enrolled node, export allowlist and review each restart |
| M14.6 | Linux Compose profiles and isolated acceptance workflow; deployment, actual cross-region capacity/availability and physical endpoints pending |

The node report credential is not a human credential. The management password is not a device credential. No password login is added to the WSS protocol. Account disable revokes management sessions only, not signaling device registrations. A desired device change is staged, not applied; an already registered device can continue until an operator applies reviewed changes and restarts the node. The management database is not live distributed routing state. Nodes may independently serve disjoint device populations; cross-node routing, shared presence, automatic placement/migration/failover, public customer accounts and HA management databases are future work, not claimed.

## Local operator installation

Run on an authorized Linux host, with Python 3.11+, a dedicated non-root service account and private directories (0700).

```sh
install -d -m 0700 "$HOME/.local/share/ex-remote-platform"
python3 servers/platform/platform_server.py --db "$HOME/.local/share/ex-remote-platform/platform.sqlite3" init admin
python3 servers/platform/platform_server.py --db "$HOME/.local/share/ex-remote-platform/platform.sqlite3" serve
```

Use a unique strong administrator password entered interactively, never as a command argument. Open http://127.0.0.1:47823 locally or forward the same port through an authenticated SSH tunnel, e.g. `ssh -N -L 47823:127.0.0.1:47823 operator@management-host`. Do not expose the management HTTP listener to a LAN/public proxy. Exact Host/Origin, bearer authentication, PBKDF2-HMAC-SHA256 (600,000 iterations), token hashes, memory-only browser credentials, bounded sessions and no CORS are defense in depth; SSH provides transport security remotely. This is an operator tool, not a security-audited Internet-facing service. Back up the private SQLite database while stopped; protect its password hashes, node IDs and audit entries. No default account or password.

## Nodes and enrollment

1. In the dashboard add a node with a unique label, region, exact WSS URL and its independently provisioned 64-hex server ID. Save the one-time token in a private 0600 file readable only by the node agent; rotate it if lost.
2. Add operator accounts and devices using their independently verified public keys and matching SHA-256 IDs. Assign each device to exactly one node. Viewer accounts see only their own device rows; the dashboard shows shared aggregate node status. Admins may stage a different assignment with a fresh revision.
3. Export the node's nonempty desired allowlist and compare its SHA-256 and intended changes with the existing file using the existing Rust operator tools. Transfer securely, choose the new reviewed file and preflight/restart the node. Never replace active config silently, and stop an emptied node rather than disabling enrollment.
4. Give both endpoints the exact same reviewed WSS node endpoint and server ID. Direct ICE or TURN still uses existing local approval and authentication. A different node does not have the host presence state. To move a device, first remove its old registration with a planned stop/restart, then enroll on the new node; no live route migration.
5. Configure `REMOTE_EX_METRICS_FILE` on each signaling process to an existing private directory plus the fixed filename `signaling-metrics.json`. The process writes a fresh atomic mode-0600 snapshot every five seconds; no public metrics HTTP route is added.
6. On each remote node maintain an authenticated SSH tunnel forwarding local port 47823 to the management host's loopback port 47823. The agent refuses public URLs/proxies and follows no redirects.

```sh
python3 servers/platform/node_agent.py --node tokyo --token-file /private/node-token --snapshot /private/metrics/signaling-metrics.json
```

The agent refuses stale snapshots (>15 seconds); the dashboard marks a node stale after 30 seconds without a report. Stale metrics are not aggregated as zero/current load. The node token can report only for its own node. Online IDs not assigned and enabled in that node's desired inventory are not retained as device rows. Counts are observations, not proof of media connectivity or reserved capacity.

## Docker Compose (Linux only)

Use explicit private bind directories and token files, owned by UID/GID 10001:10001 (directory mode 0700; token mode 0600). Host networking is used only for loopback management/agent communication; existing signaling host port binding and TLS/enrollment requirements remain unchanged.

```sh
export REMOTE_EX_PLATFORM_DIR=/absolute/private/platform
docker compose -f deploy/compose.platform.yml build
docker compose -f deploy/compose.platform.yml run --rm platform init admin
docker compose -f deploy/compose.platform.yml up -d platform
```

On each node, after configuring the dashboard entry, creating the token file and reviewing TLS/allowlist/TURN configuration as described in deploy/README.md:

```sh
export REMOTE_EX_CONFIG_DIR=/absolute/private/config
export REMOTE_EX_CONFIG_ENV=/absolute/private/signaling.env
export REMOTE_EX_METRICS_DIR=/absolute/private/metrics
export REMOTE_EX_NODE_NAME=tokyo
export REMOTE_EX_NODE_TOKEN_FILE=/absolute/private/node-token
docker compose -f deploy/compose.yml -f deploy/compose.node.yml build
docker compose -f deploy/compose.yml -f deploy/compose.node.yml run --rm --no-deps rendezvous --check-config
docker compose -f deploy/compose.yml -f deploy/compose.node.yml up -d
```

Do not publish the management port. For nodes on remote Linux hosts set up the SSH tunnel before starting the agent. Operator-managed relay pools remain separate coturn installations. No real public server, remote deployment, autoscaling or OS input test is initiated by this milestone.

## Acceptance

```sh
python3 servers/platform/test_platform.py -v
node --check servers/platform/app.js
cargo test -p remote-ex-rendezvous
```

The dedicated server-platform CI builds both non-root images and exercises real HTTP authorization, database persistence, independent node reports, stale snapshots, scoped tokens, owner isolation, revision conflicts, nonempty export and actual native telemetry. CI is an automated acceptance gate, not an audited production deployment.

Dashboard refreshes automatically every five seconds while visible and not editing a device; the one-time token has an explicit Hide action. The native signaling test uses two actual independent WebSocket services, checks live registered IDs, pending/approved routes, close and socket removal, and verifies that the other node cannot request a device from the first node. This establishes isolation, not cross-node federation. alpha.3 was published before M14 integration and does not include the new platform.

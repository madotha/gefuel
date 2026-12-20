# Gefuel

A self-hosted, phone-first app for logging fuel stops and keeping an eye on what a car really costs: fuel prices,
consumption and other car expenses.

> 🚧 **Work in progress:** Gefuel is in its early development stage. There is nothing to install yet.

## Concept

What Gefuel is meant to become, and why, is written down in [concept/](concept/README.md).

## Development

The only prerequisite is Docker with Compose; Rust and Node.js run in containers.

```
./dev help    # lists all commands (up, down, logs, cargo, npm, psql, fmt)
```

The first `./dev` run creates `.env` from `.env.example`.

## License

The code is licensed under the [GNU Affero General Public License v3.0 or later](LICENSE). If you run a modified
version for others over a network, you must offer them its source code. The name "Gefuel" and its logo are not
covered by the license; see [NOTICE](NOTICE).

# diet/drive

The drive lane's shipped inputs.

- **To drive a session, start with [`BEGIN.md`](BEGIN.md)**: one start path from a clean checkout to a recorded session (#287).
- [`own-server.toml`](own-server.toml) is the regimen built into `diet-drive`, which `serve` runs on any model server when none is named, and [`heads/own-server.md`](heads/own-server.md) is the system prompt built in beside it.
- [`floor.toml`](floor.toml) is the floor regimen, and [`heads/floor.md`](heads/floor.md) is the worked example head. [`heads/t1.md`](heads/t1.md) is T1's (#1050, `docs/trajectories/t1.md`).
- [`dev-loop.toml`](dev-loop.toml) is the canned regimen. It names the canned substrate, which runs only on this crate's own canned server.
- `fixtures/` holds the logs the surface replays; `a-capped-turn.jsonl` is one capped turn (#290).

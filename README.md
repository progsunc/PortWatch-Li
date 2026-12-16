# PortWatch

PortWatch is a local-only, offline performance-port database and analysis tool. It ingests
MangoHud per-frame logs and BuildWatch JSON reports, stores the original bytes and parsed
metrics, computes a transparent composite score with confidence and comparability checks, and
serves a small web UI plus CSV/JSON exports and SQLite backups.

There is no authentication, telemetry, CDN asset, or outbound network call. Everything runs on
one machine against a local SQLite database.

## Requirements

- Rust toolchain (edition 2024; release build via Cargo).
- Node.js and pnpm for building the frontend (only needed when building assets).
- SQLite is embedded through `sqlx`/SQLite; no separate database server is required.

## Build

Build the frontend first, then the server. The server embeds `web/build` into the binary at
compile time, so no Node/pnpm or network access is needed during `cargo build`.

```sh
cd web
pnpm install        # only when node_modules is not present
pnpm build

cd ../server
cargo build --release
```

The release binary is `server/target/release/portwatch-server`. If `web/build` is absent the
server still compiles and serves a small placeholder page at `/`; the API remains available.

To use a frontend build from disk instead of the embedded table, set `WEB_DIR` explicitly.

## Run

```sh
cd server
cargo run --release
# or: ./target/release/portwatch-server
```

By default it listens on `127.0.0.1:8080`, creates/migrates `portwatch.db` in the current
working directory, and serves embedded frontend assets. Configuration is read from environment
variables (a `.env.example` is included in `server/`).

| Variable | Default | Meaning |
| --- | --- | --- |
| `BIND` | `127.0.0.1:8080` | Socket address to listen on. Non-loopback addresses are refused unless explicitly allowed. |
| `DATABASE_URL` | `sqlite://portwatch.db` | SQLite database URL. Created and migrated on startup. |
| `WATCH_DIR` | unset | Optional folder polled for new logs to import automatically. |
| `POLL_SECONDS` | `10` | Watcher polling interval in seconds (positive integer). |
| `MAX_UPLOAD_MB` | `256` | Maximum raw upload size in MiB (positive integer). |
| `WEB_DIR` | unset (embedded assets) | If set, serve the frontend from this directory on disk instead of the embedded build. |
| `BACKUP_DIR` | `./backups` | Directory for manual backups. Created if missing. |
| `ALLOW_NON_LOOPBACK` | `0` | Set to `1` to allow binding to a non-loopback address. |

## Data flow

1. **Ingest.** A log is uploaded via `POST /api/imports?filename=...`, dropped into `WATCH_DIR`,
   or imported through the UI/API. The exact raw bytes are stored once in `log_blobs` with a
   SHA-256 hash, byte size, and original filename; duplicate content is detected by hash.
2. **Parse.** MangoHud per-frame CSV (`fps` + `frametime`, optional CPU/GPU/temp/clock columns)
   and BuildWatch JSON reports are recognized automatically. Parsed rows are staged as an
   import with status `awaiting_details` (stored as `staged` internally) until the user supplies
   game/port/build metadata. Parser metadata pre-fills the completion form.
3. **Complete.** `POST /api/imports/{id}/complete` creates or reuses the game, port, build,
   build revision, run, run revision, and computed metrics/score. Revisions are append-only:
   later snapshots add rows instead of overwriting history.
4. **Analyze.** Per-frame runs keep a full-resolution `pw-series-v1` series blob for charts and
   series CSV export. BuildWatch runs are aggregate-only (reported metrics, no per-frame rows).
5. **Browse.** The SvelteKit UI provides dashboard rankings, game/port/build/run pages,
   comparison, notes (append-only Markdown rendered server-side), search, exports, and backups.
   Rankings group builds per port by representative run method and exact present score-leaf set;
   measured builds are ranked together, while BuildWatch-reported-only builds are displayed in a
   separate section and never above measured builds.
6. **Search.** `GET /api/search?q=` searches note titles/bodies, game/port/build names, tester
   notes, and run scenes using SQLite `LIKE` with escaped wildcards (`%`, `_`, `\`). Queries
   require at least 2 characters and return at most 50 typed results with snippets and links.
7. **Notes.** Notes are added via `POST /api/builds/{id}/notes` and are append-only (schema
   triggers reject update/delete; there is no edit/delete UI). Note Markdown is rendered
   server-side with `pulldown-cmark`: raw HTML is escaped, only `http`, `https`, `mailto`, and
   relative links are allowed, other schemes (including `javascript:` and `data:`) are dropped,
   and images are not rendered (`<img>` is never emitted; alt text is shown, linked only if the
   destination is safe). API responses return both `body_markdown` and `body_html`.

## Scoring and confidence

The public method document is available at `GET /api/method` and rendered on `/method`; it is
generated from the same constants as the engine.

- **Components (nominal weight 100):** Performance 40 (Average FPS 20, 1% low 12, 0.1% low 8),
  Frame pacing 25 (p99/p50 tail ratio 15, stutter rate 10), Stability 20 (manual crashes, hangs,
  artifact events), Graphics fidelity 15 (manual 1–5 rating).
- **Missing evidence:** absent leaves are omitted and remaining weights are renormalised; no
  value is guessed. Every present leaf records whether it was `log_measured`,
  `buildwatch_reported`, or `rated_by_me`.
- **Metric method separation:** measured values and BuildWatch-reported values are tagged
  separately and never subtracted from each other to produce a delta.
- **Confidence:** combines present nominal weight and per-frame row count. High requires at
  least 1,000 frames and ≥90% present weight. Medium requires ≥100 frames with ≥65% weight, or
  fewer than 100 frames / aggregate-only runs with ≥90% weight. Otherwise Low. Confidence also
  reports the measured-only weight share.
- **Verified builds:** a build is verified only when it has a High-confidence per-frame run and
  every blocking comparability field is present.

## Comparability

Two runs are comparable when all **blocking** fields match and are present: game, GPU,
resolution, graphics preset, upscaler, frame generation, ray tracing, scene, and target FPS.
Missing blocking values are treated as unknown, not equal. **Warning-only** fields (CPU, driver,
Mesa, kernel, runtime/Proton/Wine) may differ; they produce warnings but do not block
comparability. Comparisons are exposed at `GET /api/compare` and `/compare`.

## Backup and restore

Backups are manual and online:

- `POST /api/backup` runs SQLite `VACUUM INTO` into `BACKUP_DIR` with a UTC filename
  `portwatch-YYYYMMDD-HHMMSS.db`, then opens the snapshot read-only and runs
  `PRAGMA integrity_check`. Existing files are never overwritten; there is no automatic rotation
  or deletion.
- `GET /api/backups` lists backup `name`, `size`, and `created` timestamp. Responses never
  include absolute server paths.
- `GET /api/backups/{name}` downloads a snapshot. Names must match
  `portwatch-YYYYMMDD-HHMMSS.db` exactly; path separators and traversal are rejected.
- The `/backup` page provides create/list/download controls.

There is **no restore endpoint**. To restore manually:

1. Stop the PortWatch server.
2. Save a copy of the current database file if needed, then replace it with the downloaded
   backup file.
3. Remove any stale `-wal` and `-shm` sidecar files next to the database file.
4. Start PortWatch and verify the dashboard and a raw log download.

Backups include every table and raw log blob stored in SQLite.

## WATCH_DIR

When `WATCH_DIR` is set, PortWatch polls that folder every `POLL_SECONDS` seconds. New files are
imported as staged records using the same parser pipeline as uploads; files already seen are
not re-imported. Complete each staged import with game/port/build metadata. The watcher is
optional; leaving `WATCH_DIR` unset disables it.

## Exports and downloads

- `GET /api/export/builds.csv` — one row per build.
- `GET /api/export/runs.csv` — one row per run with IDs, game/port/build identity, key metadata,
  every metric value and its method, composite score, confidence, and verified flag.
- `GET /api/export/runs.json` — all runs with revision history, analysis, metrics, and scores.
- `GET /api/export/run/{id}.json` — one run.
- `GET /api/runs/{id}/series.csv` — full-resolution per-frame CSV with `time_s`, `frametime_ms`,
  and every stored decoded column. Aggregate-only runs return an explanatory JSON 404.
- `GET /api/runs/{id}/log` — original raw log bytes with a sanitized filename in
  `Content-Disposition`; the downloaded SHA-256 equals the stored hash.

CSV text cells use proper quoting and are neutralised against spreadsheet formula injection:
any text cell beginning with `=`, `+`, `-`, `@`, tab, or carriage return is prefixed with `'`.
Numeric cells are written unquoted and are not prefixed. Exports and downloads never include
absolute server paths.

## Security notes

- Default bind is loopback only; binding elsewhere requires `ALLOW_NON_LOOPBACK=1`. There is no
  authentication, so do not expose the server to untrusted networks.
- No outbound network calls, CDNs, or telemetry: the frontend is self-contained and embedded in
  the binary; all fonts/assets are local.
- Static serving rejects path traversal and encoded traversal attempts, serves unknown
  extension-less routes from the SPA index, returns non-200 for missing asset-like paths, and
  always returns JSON 404 for unknown `/api/*` routes.
- Note HTML is rendered server-side with all raw HTML escaped and unsafe link schemes dropped.
  The UI uses Svelte's `{@html}` only for the server-rendered note `body_html` field.
- Raw log downloads use `application/octet-stream`, `X-Content-Type-Options: nosniff`, and a
  sanitized ASCII filename.
- Backup downloads use a strict `portwatch-YYYYMMDD-HHMMSS.db` name pattern and `nosniff`.
- SQLite queries use bound parameters; search escapes `LIKE` wildcards.

## Limitations

- No user accounts, authentication, authorization, or multi-user access control.
- No automatic backup rotation or pruning; manage old backups manually.
- No restore API or UI action; restore is a manual file operation while stopped.
- BuildWatch reports are aggregate-only: no per-frame series is available for charts or
  `series.csv`.
- MangoHud summary-only logs are not implemented; only per-frame logs and BuildWatch JSON are
  parsed.
- Search is SQLite `LIKE` over selected text fields, not full-text/FTS ranking; it is capped at
  50 results and requires queries of at least 2 characters.
- Notes are append-only and cannot be edited or deleted by design.
- Charts/exports operate on stored data; PortWatch is not a live capture tool.

## systemd user unit (example text only)

This is provided as text for reference; PortWatch does not install or manage systemd units.
Adjust paths and environment values for your machine.

```ini
[Unit]
Description=PortWatch local performance port database
After=network.target

[Service]
Type=simple
WorkingDirectory=%h/portwatch/server
Environment=BIND=127.0.0.1:8080
Environment=DATABASE_URL=sqlite://%h/portwatch/server/portwatch.db
Environment=BACKUP_DIR=%h/portwatch/server/backups
# Environment=WATCH_DIR=%h/portwatch/logs
Environment=POLL_SECONDS=10
Environment=MAX_UPLOAD_MB=256
ExecStart=%h/portwatch/server/target/release/portwatch-server
Restart=on-failure

[Install]
WantedBy=default.target
```

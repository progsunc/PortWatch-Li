# Phase 1 fixtures

These files are byte-for-byte copies of the user-supplied sample logs. They are
test inputs only; nothing in this directory is seeded into an application
database.

| Fixture | Source | SHA-256 | Role |
|---|---|---|---|
| `mangohud_sample.csv` | `/home/sunny/mangohud_sample.csv` | `8564788605b8f23f8e823d97431f8e3d7c1373ff2a0e40ab6d09c53ca48e34c4` | MangoHud per-frame log (17,235 frame rows) |
| `victory_2026-12-11_15-07-05.csv` | `/home/sunny/victory_2026-12-11_15-07-05.csv` | `35a88ded2f1ddf21e333705efdaf6b97be3961e3a1d0cf605270f49666e17e1b` | Second MangoHud per-frame log (24,822 frame rows), confirmed by the user not to be a summary |
| `buildwatch_benchmark.json` | `/home/sunny/buildwatch_benchmark.json` | `05a4aaf3254d9a4783fdb7ad96e41262f58692c9c01fb5e7e4668c36bf3f2458` | BuildWatch aggregate benchmark JSON |

No MangoHud `_summary.csv` sample was supplied. The summary parser is therefore
a stub (`mangohud_summary`, error code `not_implemented`); its format has not
been guessed.

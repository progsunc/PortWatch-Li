-- PortWatch initial schema.
--
-- This migration is the complete schema for the application. Later phases must
-- not alter it. Content that can be edited is represented as an identity row
-- plus append-only revision rows; triggers reject UPDATE and DELETE on those
-- rows.

-- ---------------------------------------------------------------------------
-- Catalogue: game -> port -> build
-- ---------------------------------------------------------------------------

CREATE TABLE games (
    id            INTEGER PRIMARY KEY,
    slug          TEXT    NOT NULL UNIQUE CHECK (length(trim(slug)) > 0),
    title         TEXT    NOT NULL CHECK (length(trim(title)) > 0),
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms >= 0)
);

CREATE TABLE ports (
    id            INTEGER PRIMARY KEY,
    game_id       INTEGER NOT NULL REFERENCES games(id) ON DELETE RESTRICT,
    slug          TEXT    NOT NULL CHECK (length(trim(slug)) > 0),
    name          TEXT    NOT NULL CHECK (length(trim(name)) > 0),
    repo_url      TEXT             CHECK (repo_url IS NULL OR length(trim(repo_url)) > 0),
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms >= 0),
    UNIQUE (game_id, slug)
);

CREATE INDEX idx_ports_game ON ports (game_id);

-- A build's identity. Version/commit/date live in build_revisions so every
-- snapshot is retained, including corrections.
CREATE TABLE builds (
    id            INTEGER PRIMARY KEY,
    port_id       INTEGER NOT NULL REFERENCES ports(id) ON DELETE RESTRICT,
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms >= 0)
);

CREATE INDEX idx_builds_port ON builds (port_id, id);

CREATE TABLE build_revisions (
    id            INTEGER PRIMARY KEY,
    build_id      INTEGER NOT NULL REFERENCES builds(id) ON DELETE RESTRICT,
    revision_no   INTEGER NOT NULL CHECK (revision_no >= 1),
    version       TEXT    NOT NULL CHECK (length(trim(version)) > 0),
    commit_ref    TEXT             CHECK (commit_ref IS NULL OR length(trim(commit_ref)) > 0),
    built_on      TEXT             CHECK (
                      built_on IS NULL OR (
                          length(built_on) = 10 AND
                          built_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'
                      )
                  ),
    reason        TEXT    NOT NULL CHECK (length(trim(reason)) > 0),
    source        TEXT    NOT NULL CHECK (source IN ('web', 'upload', 'watcher', 'system')),
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms >= 0),
    UNIQUE (build_id, revision_no)
);

CREATE TRIGGER build_revisions_sequential
BEFORE INSERT ON build_revisions
WHEN NEW.revision_no != COALESCE(
    (SELECT MAX(revision_no) + 1 FROM build_revisions WHERE build_id = NEW.build_id),
    1
)
BEGIN
    SELECT RAISE(ABORT, 'build revision numbers must be sequential starting at 1');
END;

CREATE TRIGGER build_revisions_no_update
BEFORE UPDATE ON build_revisions
BEGIN
    SELECT RAISE(ABORT, 'build_revisions is append-only');
END;

CREATE TRIGGER build_revisions_no_delete
BEFORE DELETE ON build_revisions
BEGIN
    SELECT RAISE(ABORT, 'build_revisions is append-only');
END;

-- ---------------------------------------------------------------------------
-- Raw log files and runs
-- ---------------------------------------------------------------------------

-- Raw uploaded bytes, stored unmodified. The SHA-256 is content identity and
-- makes duplicate imports detectable. Backups of the SQLite database therefore
-- include every raw log.
CREATE TABLE log_blobs (
    id                INTEGER PRIMARY KEY,
    sha256            TEXT    NOT NULL UNIQUE CHECK (
                          length(sha256) = 64 AND
                          sha256 NOT GLOB '*[^0-9a-f]*'
                      ),
    byte_size         INTEGER NOT NULL CHECK (byte_size >= 0),
    bytes             BLOB    NOT NULL,
    original_filename TEXT    NOT NULL CHECK (length(trim(original_filename)) > 0),
    received_at_ms    INTEGER NOT NULL CHECK (received_at_ms >= 0),
    CHECK (length(bytes) = byte_size)
);

CREATE TABLE runs (
    id            INTEGER PRIMARY KEY,
    build_id      INTEGER NOT NULL REFERENCES builds(id) ON DELETE RESTRICT,
    log_blob_id   INTEGER NOT NULL UNIQUE REFERENCES log_blobs(id) ON DELETE RESTRICT,
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms >= 0)
);

CREATE INDEX idx_runs_build ON runs (build_id, id);

-- Full run metadata and manual ratings. A run revision is self-contained: an
-- edit copies the previous values and changes what is needed. Stability is
-- either wholly unrated (all three counts NULL) or wholly rated.
CREATE TABLE run_revisions (
    id                INTEGER PRIMARY KEY,
    run_id            INTEGER NOT NULL REFERENCES runs(id) ON DELETE RESTRICT,
    revision_no       INTEGER NOT NULL CHECK (revision_no >= 1),
    gpu               TEXT             CHECK (gpu IS NULL OR length(trim(gpu)) > 0),
    cpu               TEXT             CHECK (cpu IS NULL OR length(trim(cpu)) > 0),
    driver            TEXT             CHECK (driver IS NULL OR length(trim(driver)) > 0),
    mesa              TEXT             CHECK (mesa IS NULL OR length(trim(mesa)) > 0),
    kernel            TEXT             CHECK (kernel IS NULL OR length(trim(kernel)) > 0),
    runtime           TEXT             CHECK (runtime IS NULL OR length(trim(runtime)) > 0),
    resolution_width  INTEGER          CHECK (resolution_width IS NULL OR resolution_width > 0),
    resolution_height INTEGER          CHECK (resolution_height IS NULL OR resolution_height > 0),
    graphics_preset   TEXT             CHECK (graphics_preset IS NULL OR length(trim(graphics_preset)) > 0),
    upscaler          TEXT             CHECK (upscaler IS NULL OR length(trim(upscaler)) > 0),
    frame_generation  TEXT             CHECK (frame_generation IS NULL OR length(trim(frame_generation)) > 0),
    ray_tracing       TEXT             CHECK (ray_tracing IS NULL OR length(trim(ray_tracing)) > 0),
    scene             TEXT             CHECK (scene IS NULL OR length(trim(scene)) > 0),
    tester_notes      TEXT    NOT NULL DEFAULT '',
    target_fps        REAL             CHECK (target_fps IS NULL OR target_fps > 0),
    crashes           INTEGER          CHECK (crashes IS NULL OR crashes >= 0),
    hangs             INTEGER          CHECK (hangs IS NULL OR hangs >= 0),
    artifact_events   INTEGER          CHECK (artifact_events IS NULL OR artifact_events >= 0),
    fidelity_rating   INTEGER          CHECK (fidelity_rating IS NULL OR fidelity_rating BETWEEN 1 AND 5),
    reason            TEXT    NOT NULL CHECK (length(trim(reason)) > 0),
    source            TEXT    NOT NULL CHECK (source IN ('web', 'upload', 'watcher', 'system')),
    created_at_ms     INTEGER NOT NULL CHECK (created_at_ms >= 0),
    UNIQUE (run_id, revision_no),
    CHECK (
        (crashes IS NULL AND hangs IS NULL AND artifact_events IS NULL) OR
        (crashes IS NOT NULL AND hangs IS NOT NULL AND artifact_events IS NOT NULL)
    ),
    CHECK ((resolution_width IS NULL) = (resolution_height IS NULL))
);

CREATE TRIGGER run_revisions_sequential
BEFORE INSERT ON run_revisions
WHEN NEW.revision_no != COALESCE(
    (SELECT MAX(revision_no) + 1 FROM run_revisions WHERE run_id = NEW.run_id),
    1
)
BEGIN
    SELECT RAISE(ABORT, 'run revision numbers must be sequential starting at 1');
END;

CREATE TRIGGER run_revisions_no_update
BEFORE UPDATE ON run_revisions
BEGIN
    SELECT RAISE(ABORT, 'run_revisions is append-only');
END;

CREATE TRIGGER run_revisions_no_delete
BEFORE DELETE ON run_revisions
BEGIN
    SELECT RAISE(ABORT, 'run_revisions is append-only');
END;

-- Parsed log data independent of editable run metadata. `frame_count` is the
-- number of per-frame rows and is NULL for aggregate-only logs (BuildWatch).
CREATE TABLE run_log_data (
    id                   INTEGER PRIMARY KEY,
    run_id               INTEGER NOT NULL UNIQUE REFERENCES runs(id) ON DELETE RESTRICT,
    log_blob_id          INTEGER NOT NULL UNIQUE REFERENCES log_blobs(id) ON DELETE RESTRICT,
    parser               TEXT    NOT NULL CHECK (parser IN ('mangohud_frames', 'mangohud_summary', 'buildwatch')),
    parser_version       TEXT    NOT NULL CHECK (length(trim(parser_version)) > 0),
    frame_count          INTEGER          CHECK (frame_count IS NULL OR frame_count > 0),
    parsed_metadata_json TEXT    NOT NULL,
    series_encoding      TEXT             CHECK (series_encoding IS NULL OR series_encoding = 'pw-series-v1'),
    series_blob          BLOB,
    parsed_at_ms         INTEGER NOT NULL CHECK (parsed_at_ms >= 0),
    CHECK ((series_blob IS NULL) = (series_encoding IS NULL)),
    CHECK (
        parser != 'mangohud_frames' OR (
            frame_count IS NOT NULL AND series_blob IS NOT NULL AND series_encoding = 'pw-series-v1'
        )
    ),
    CHECK (parser != 'buildwatch' OR (frame_count IS NULL AND series_blob IS NULL))
);

CREATE TRIGGER run_log_data_matches_run
BEFORE INSERT ON run_log_data
WHEN (SELECT log_blob_id FROM runs WHERE id = NEW.run_id) != NEW.log_blob_id
BEGIN
    SELECT RAISE(ABORT, 'run log data must reference the run''s own log blob');
END;

CREATE TRIGGER run_log_data_no_update
BEFORE UPDATE ON run_log_data
BEGIN
    SELECT RAISE(ABORT, 'run_log_data is append-only');
END;

CREATE TRIGGER run_log_data_no_delete
BEFORE DELETE ON run_log_data
BEGIN
    SELECT RAISE(ABORT, 'run_log_data is append-only');
END;

-- One immutable analysis per run revision. Metrics and scoring are recomputed
-- for a new revision (for example after adding ratings) rather than updated.
CREATE TABLE run_analyses (
    id                  INTEGER PRIMARY KEY,
    run_id              INTEGER NOT NULL REFERENCES runs(id) ON DELETE RESTRICT,
    run_revision_id     INTEGER NOT NULL UNIQUE REFERENCES run_revisions(id) ON DELETE RESTRICT,
    log_data_id         INTEGER NOT NULL REFERENCES run_log_data(id) ON DELETE RESTRICT,
    metrics_version     TEXT    NOT NULL CHECK (length(trim(metrics_version)) > 0),
    score_version       TEXT    NOT NULL CHECK (length(trim(score_version)) > 0),
    metrics_json        TEXT    NOT NULL,
    composite_score     REAL             CHECK (composite_score IS NULL OR composite_score BETWEEN 0 AND 100),
    confidence          TEXT    NOT NULL CHECK (confidence IN ('high', 'medium', 'low')),
    present_weight      REAL    NOT NULL CHECK (present_weight BETWEEN 0 AND 100),
    measured_only_weight REAL   NOT NULL CHECK (measured_only_weight BETWEEN 0 AND 100),
    computed_at_ms      INTEGER NOT NULL CHECK (computed_at_ms >= 0)
);

CREATE TRIGGER run_analyses_matches_run
BEFORE INSERT ON run_analyses
WHEN (SELECT run_id FROM run_revisions WHERE id = NEW.run_revision_id) != NEW.run_id
  OR (SELECT run_id FROM run_log_data WHERE id = NEW.log_data_id) != NEW.run_id
BEGIN
    SELECT RAISE(ABORT, 'analysis revision and log data must belong to the same run');
END;

CREATE TRIGGER run_analyses_no_update
BEFORE UPDATE ON run_analyses
BEGIN
    SELECT RAISE(ABORT, 'run_analyses is append-only');
END;

CREATE TRIGGER run_analyses_no_delete
BEFORE DELETE ON run_analyses
BEGIN
    SELECT RAISE(ABORT, 'run_analyses is append-only');
END;

CREATE INDEX idx_run_analyses_run ON run_analyses (run_id, id);
CREATE INDEX idx_run_analyses_score ON run_analyses (composite_score);

-- ---------------------------------------------------------------------------
-- Documentation notes
-- ---------------------------------------------------------------------------

CREATE TABLE notes (
    id            INTEGER PRIMARY KEY,
    port_id       INTEGER NOT NULL REFERENCES ports(id) ON DELETE RESTRICT,
    build_id      INTEGER          REFERENCES builds(id) ON DELETE RESTRICT,
    title         TEXT    NOT NULL CHECK (length(trim(title)) > 0),
    body_markdown TEXT    NOT NULL DEFAULT '',
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms >= 0),
    source        TEXT    NOT NULL CHECK (source IN ('web', 'upload', 'watcher', 'system'))
);

CREATE INDEX idx_notes_port ON notes (port_id, created_at_ms);
CREATE INDEX idx_notes_build ON notes (build_id, created_at_ms);

CREATE TRIGGER notes_build_belongs_to_port
BEFORE INSERT ON notes
WHEN NEW.build_id IS NOT NULL
 AND (SELECT port_id FROM builds WHERE id = NEW.build_id) != NEW.port_id
BEGIN
    SELECT RAISE(ABORT, 'note build must belong to the note port');
END;

CREATE TRIGGER notes_no_update
BEFORE UPDATE ON notes
BEGIN
    SELECT RAISE(ABORT, 'notes is append-only');
END;

CREATE TRIGGER notes_no_delete
BEFORE DELETE ON notes
BEGIN
    SELECT RAISE(ABORT, 'notes is append-only');
END;

-- ---------------------------------------------------------------------------
-- Activity feed
-- ---------------------------------------------------------------------------

CREATE TABLE activity (
    id             INTEGER PRIMARY KEY,
    occurred_at_ms INTEGER NOT NULL CHECK (occurred_at_ms >= 0),
    kind           TEXT    NOT NULL CHECK (length(trim(kind)) > 0),
    entity_type    TEXT    NOT NULL CHECK (length(trim(entity_type)) > 0),
    entity_id      INTEGER,
    summary        TEXT    NOT NULL CHECK (length(trim(summary)) > 0),
    source         TEXT    NOT NULL CHECK (source IN ('web', 'upload', 'watcher', 'system')),
    reason         TEXT,
    detail_json    TEXT
);

CREATE INDEX idx_activity_occurred ON activity (occurred_at_ms DESC, id DESC);

CREATE TRIGGER activity_no_update
BEFORE UPDATE ON activity
BEGIN
    SELECT RAISE(ABORT, 'activity is append-only');
END;

CREATE TRIGGER activity_no_delete
BEFORE DELETE ON activity
BEGIN
    SELECT RAISE(ABORT, 'activity is append-only');
END;

-- ---------------------------------------------------------------------------
-- Import log and watched-folder staging
-- ---------------------------------------------------------------------------

-- Every upload or watched-file detection produces a row. Uploads are resolved
-- immediately. Watched files that parse cleanly are `staged` (raw bytes already
-- preserved in log_blobs) until the user supplies build/run details; then the
-- same row becomes `imported`. Rejected files never create run data.
CREATE TABLE imports (
    id                INTEGER PRIMARY KEY,
    origin            TEXT    NOT NULL CHECK (origin IN ('upload', 'watcher')),
    original_filename TEXT    NOT NULL CHECK (length(trim(original_filename)) > 0),
    source_path       TEXT,
    sha256            TEXT             CHECK (sha256 IS NULL OR length(sha256) = 64),
    byte_size         INTEGER          CHECK (byte_size IS NULL OR byte_size >= 0),
    modified_at_ms    INTEGER          CHECK (modified_at_ms IS NULL OR modified_at_ms >= 0),
    blob_id           INTEGER          REFERENCES log_blobs(id) ON DELETE RESTRICT,
    status            TEXT    NOT NULL CHECK (status IN ('staged', 'imported', 'rejected', 'duplicate')),
    detected_format   TEXT,
    parser            TEXT             CHECK (parser IS NULL OR parser IN ('mangohud_frames', 'mangohud_summary', 'buildwatch')),
    parser_version    TEXT,
    error_json        TEXT,
    run_id            INTEGER          REFERENCES runs(id) ON DELETE RESTRICT,
    created_at_ms     INTEGER NOT NULL CHECK (created_at_ms >= 0),
    completed_at_ms   INTEGER          CHECK (completed_at_ms IS NULL OR completed_at_ms >= 0),
    CHECK (status != 'rejected' OR error_json IS NOT NULL),
    CHECK (status != 'imported' OR run_id IS NOT NULL)
);

CREATE INDEX idx_imports_created ON imports (created_at_ms DESC, id DESC);
CREATE INDEX idx_imports_status ON imports (status, created_at_ms DESC);

CREATE TRIGGER imports_only_staged_may_change
BEFORE UPDATE ON imports
WHEN OLD.status != 'staged'
BEGIN
    SELECT RAISE(ABORT, 'only staged imports may be updated');
END;

CREATE TRIGGER imports_no_delete
BEFORE DELETE ON imports
BEGIN
    SELECT RAISE(ABORT, 'imports is append-only');
END;

-- Last observed state of each path in the watched folder, used to avoid
-- re-importing unchanged files and to remember rejected content.
CREATE TABLE watched_files (
    path           TEXT    PRIMARY KEY CHECK (length(trim(path)) > 0),
    size_bytes     INTEGER NOT NULL CHECK (size_bytes >= 0),
    modified_at_ms INTEGER NOT NULL CHECK (modified_at_ms >= 0),
    sha256         TEXT             CHECK (sha256 IS NULL OR length(sha256) = 64),
    import_id      INTEGER          REFERENCES imports(id) ON DELETE RESTRICT,
    observed_at_ms INTEGER NOT NULL CHECK (observed_at_ms >= 0)
);

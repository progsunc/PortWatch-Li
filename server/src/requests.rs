//! Request body shapes and semantic validation for the Phase 2 API.

use serde::{Deserialize, Deserializer};

use crate::error::{ApiError, field_issue};
use crate::parsers::ParseIssue;
use crate::util::VALID_SOURCES;

fn deserialize_double_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    #[derive(Deserialize)]
    struct Wrapper<T>(Option<T>);
    let wrapper = Wrapper::deserialize(deserializer)?;
    Ok(Some(wrapper.0))
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CreateGameBody {
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CreatePortBody {
    #[serde(default)]
    pub game_id: Option<i64>,
    #[serde(default)]
    pub game_slug: Option<String>,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, alias = "repo_url")]
    pub repo_url: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SnapshotBody {
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default, alias = "commit_ref")]
    pub commit: Option<String>,
    #[serde(default, alias = "built_on")]
    pub date: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NoteBody {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default, alias = "body")]
    pub body_markdown: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct GameRefInput {
    #[serde(default)]
    pub id: Option<i64>,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PortRefInput {
    #[serde(default)]
    pub id: Option<i64>,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub repo_url: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct BuildInput {
    #[serde(default)]
    pub id: Option<i64>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default, alias = "commit_ref")]
    pub commit: Option<String>,
    #[serde(default, alias = "built_on")]
    pub date: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ResolutionInput {
    Text(String),
    Dimensions { width: u32, height: u32 },
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RatingsInput {
    #[serde(default)]
    pub crashes: Option<u32>,
    #[serde(default)]
    pub hangs: Option<u32>,
    #[serde(default, alias = "artifacts")]
    pub artifact_events: Option<u32>,
    #[serde(default, alias = "fidelity_rating")]
    pub fidelity: Option<u8>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RatingsPatch {
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub crashes: Option<Option<u32>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub hangs: Option<Option<u32>>,
    #[serde(
        default,
        alias = "artifacts",
        deserialize_with = "deserialize_double_option"
    )]
    pub artifact_events: Option<Option<u32>>,
    #[serde(
        default,
        alias = "fidelity_rating",
        deserialize_with = "deserialize_double_option"
    )]
    pub fidelity: Option<Option<u8>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RunInput {
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub gpu: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub cpu: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub driver: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub mesa: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub kernel: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub runtime: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub resolution: Option<Option<ResolutionInput>>,
    #[serde(
        default,
        alias = "preset",
        deserialize_with = "deserialize_double_option"
    )]
    pub graphics_preset: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub upscaler: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub frame_generation: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub ray_tracing: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub scene: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub target_fps: Option<Option<f64>>,
    #[serde(default)]
    pub tester_notes: Option<String>,
    #[serde(default)]
    pub ratings: Option<RatingsInput>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CompleteImportBody {
    #[serde(default)]
    pub game: Option<GameRefInput>,
    #[serde(default)]
    pub port: Option<PortRefInput>,
    #[serde(default)]
    pub build: Option<BuildInput>,
    #[serde(default)]
    pub run: Option<RunInput>,
    #[serde(default)]
    pub ratings: Option<RatingsInput>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RevisionBody {
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub run: Option<RunInput>,
    #[serde(default)]
    pub ratings: Option<RatingsPatch>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanGameRef {
    pub id: Option<i64>,
    pub slug: Option<String>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanPortRef {
    pub id: Option<i64>,
    pub slug: Option<String>,
    pub name: Option<String>,
    pub repo_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanBuildInput {
    pub id: Option<i64>,
    pub version: Option<String>,
    pub commit: Option<String>,
    pub date: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunMeta {
    pub gpu: Option<String>,
    pub cpu: Option<String>,
    pub driver: Option<String>,
    pub mesa: Option<String>,
    pub kernel: Option<String>,
    pub runtime: Option<String>,
    pub resolution_width: Option<u32>,
    pub resolution_height: Option<u32>,
    pub graphics_preset: Option<String>,
    pub upscaler: Option<String>,
    pub frame_generation: Option<String>,
    pub ray_tracing: Option<String>,
    pub scene: Option<String>,
    pub target_fps: Option<f64>,
    pub tester_notes: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RatingsValues {
    pub crashes: Option<u32>,
    pub hangs: Option<u32>,
    pub artifact_events: Option<u32>,
    pub fidelity: Option<u8>,
}

#[derive(Debug, Clone)]
pub struct ValidatedComplete {
    pub game: CleanGameRef,
    pub port: CleanPortRef,
    pub build: CleanBuildInput,
    pub run: RunInput,
    pub ratings: RatingsValues,
    pub reason: String,
    pub source: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ValidatedRevision {
    pub reason: String,
    pub source: Option<String>,
    pub run: RunInput,
    pub ratings: Option<RatingsPatch>,
}

pub fn clean_optional_text(value: &Option<String>) -> Option<String> {
    value
        .as_ref()
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

pub fn parse_json_body<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Result<T, ApiError> {
    serde_json::from_slice(bytes).map_err(|error| {
        let mut issue = ParseIssue::new("invalid_json", error.to_string());
        if let Ok(line) = u32::try_from(error.line())
            && line > 0
        {
            issue = issue.at_line(line);
        }
        if let Ok(column) = u32::try_from(error.column())
            && column > 0
        {
            issue = issue.at_column(column);
        }
        ApiError::validation(vec![issue])
    })
}

pub fn validate_create_game(body: CreateGameBody) -> Result<(String, String), ApiError> {
    let mut issues = Vec::new();
    let slug = clean_optional_text(&body.slug);
    let title = clean_optional_text(&body.title);
    if slug.is_none() {
        issues.push(field_issue("/slug", "required", "slug is required"));
    }
    if title.is_none() {
        issues.push(field_issue("/title", "required", "title is required"));
    }
    if !issues.is_empty() {
        return Err(ApiError::validation(issues));
    }
    Ok((slug.unwrap(), title.unwrap()))
}

type PortValidation = (Option<i64>, Option<String>, String, String, Option<String>);

pub fn validate_create_port(body: CreatePortBody) -> Result<PortValidation, ApiError> {
    let mut issues = Vec::new();
    let game_id = body.game_id;
    if let Some(id) = game_id
        && id <= 0
    {
        issues.push(field_issue(
            "/game_id",
            "invalid_value",
            "game_id must be positive",
        ));
    }
    let game_slug = clean_optional_text(&body.game_slug);
    if game_id.is_none() && game_slug.is_none() {
        issues.push(field_issue(
            "/game_id",
            "required",
            "provide game_id or game_slug",
        ));
    }
    let slug = clean_optional_text(&body.slug);
    let name = clean_optional_text(&body.name);
    let repo_url = clean_optional_text(&body.repo_url);
    if slug.is_none() {
        issues.push(field_issue("/slug", "required", "slug is required"));
    }
    if name.is_none() {
        issues.push(field_issue("/name", "required", "name is required"));
    }
    if !issues.is_empty() {
        return Err(ApiError::validation(issues));
    }
    Ok((game_id, game_slug, slug.unwrap(), name.unwrap(), repo_url))
}

type SnapshotValidation = (String, String, Option<String>, Option<String>, String);

pub fn validate_snapshot(body: SnapshotBody) -> Result<SnapshotValidation, ApiError> {
    let mut issues = Vec::new();
    let reason = clean_optional_text(&body.reason);
    if reason.is_none() {
        issues.push(field_issue(
            "/reason",
            "required",
            "a reason is required for a build snapshot",
        ));
    }
    let version = clean_optional_text(&body.version);
    if version.is_none() {
        issues.push(field_issue(
            "/version",
            "required",
            "version is required for a build snapshot",
        ));
    }
    let commit = clean_optional_text(&body.commit);
    let date = clean_optional_text(&body.date);
    if let Some(date) = &date
        && !crate::util::valid_date(date)
    {
        issues.push(field_issue(
            "/date",
            "invalid_value",
            "date must be a valid YYYY-MM-DD date",
        ));
    }
    let source = clean_optional_text(&body.source).unwrap_or_else(|| "web".to_string());
    if !VALID_SOURCES.contains(&source.as_str()) {
        issues.push(field_issue(
            "/source",
            "invalid_value",
            "source must be one of web, upload, watcher, system",
        ));
    }
    if !issues.is_empty() {
        return Err(ApiError::validation(issues));
    }
    Ok((reason.unwrap(), version.unwrap(), commit, date, source))
}

pub fn validate_note(body: NoteBody) -> Result<(String, String, String), ApiError> {
    let mut issues = Vec::new();
    let title = clean_optional_text(&body.title);
    if title.is_none() {
        issues.push(field_issue("/title", "required", "title is required"));
    }
    let body_markdown = body
        .body_markdown
        .clone()
        .map(|text| text.trim().to_string())
        .unwrap_or_default();
    let source = clean_optional_text(&body.source).unwrap_or_else(|| "web".to_string());
    if !VALID_SOURCES.contains(&source.as_str()) {
        issues.push(field_issue(
            "/source",
            "invalid_value",
            "source must be one of web, upload, watcher, system",
        ));
    }
    if !issues.is_empty() {
        return Err(ApiError::validation(issues));
    }
    Ok((title.unwrap(), body_markdown, source))
}

fn validate_reason_source(
    reason: &Option<String>,
    source: &Option<String>,
    issues: &mut Vec<ParseIssue>,
) -> (Option<String>, Option<String>) {
    let reason = clean_optional_text(reason);
    if reason.is_none() {
        issues.push(field_issue("/reason", "required", "a reason is required"));
    }
    let source = clean_optional_text(source);
    if let Some(value) = &source
        && !VALID_SOURCES.contains(&value.as_str())
    {
        issues.push(field_issue(
            "/source",
            "invalid_value",
            "source must be one of web, upload, watcher, system",
        ));
    }
    (reason, source)
}

pub fn validate_complete(body: CompleteImportBody) -> Result<ValidatedComplete, ApiError> {
    let mut issues = Vec::new();
    let (reason, source) = validate_reason_source(&body.reason, &body.source, &mut issues);

    let game = match &body.game {
        None => {
            issues.push(field_issue("/game", "required", "game is required"));
            None
        }
        Some(game) => {
            if let Some(id) = game.id
                && id <= 0
            {
                issues.push(field_issue(
                    "/game/id",
                    "invalid_value",
                    "game id must be positive",
                ));
            }
            let slug = clean_optional_text(&game.slug);
            let title = clean_optional_text(&game.title);
            if game.id.is_none() {
                if slug.is_none() {
                    issues.push(field_issue(
                        "/game/slug",
                        "required",
                        "game.slug is required when game.id is not given",
                    ));
                }
                if title.is_none() {
                    issues.push(field_issue(
                        "/game/title",
                        "required",
                        "game.title is required when game.id is not given",
                    ));
                }
            }
            Some(CleanGameRef {
                id: game.id,
                slug,
                title,
            })
        }
    };

    let port = match &body.port {
        None => {
            issues.push(field_issue("/port", "required", "port is required"));
            None
        }
        Some(port) => {
            if let Some(id) = port.id
                && id <= 0
            {
                issues.push(field_issue(
                    "/port/id",
                    "invalid_value",
                    "port id must be positive",
                ));
            }
            let slug = clean_optional_text(&port.slug);
            let name = clean_optional_text(&port.name);
            if port.id.is_none() {
                if slug.is_none() {
                    issues.push(field_issue(
                        "/port/slug",
                        "required",
                        "port.slug is required when port.id is not given",
                    ));
                }
                if name.is_none() {
                    issues.push(field_issue(
                        "/port/name",
                        "required",
                        "port.name is required when port.id is not given",
                    ));
                }
            }
            Some(CleanPortRef {
                id: port.id,
                slug,
                name,
                repo_url: clean_optional_text(&port.repo_url),
            })
        }
    };

    let build = match &body.build {
        None => {
            issues.push(field_issue("/build", "required", "build is required"));
            None
        }
        Some(build) => {
            if let Some(id) = build.id
                && id <= 0
            {
                issues.push(field_issue(
                    "/build/id",
                    "invalid_value",
                    "build id must be positive",
                ));
            }
            let version = clean_optional_text(&build.version);
            if build.id.is_none() && version.is_none() {
                issues.push(field_issue(
                    "/build/version",
                    "required",
                    "build.version is required for a new build",
                ));
            }
            let commit = clean_optional_text(&build.commit);
            let date = clean_optional_text(&build.date);
            if let Some(date) = &date
                && !crate::util::valid_date(date)
            {
                issues.push(field_issue(
                    "/build/date",
                    "invalid_value",
                    "date must be a valid YYYY-MM-DD date",
                ));
            }
            Some(CleanBuildInput {
                id: build.id,
                version,
                commit,
                date,
            })
        }
    };

    let run_input = body.run.clone().unwrap_or_default();
    validate_run_input(&run_input, &mut issues);

    let ratings_input = body
        .ratings
        .clone()
        .or_else(|| run_input.ratings.clone())
        .unwrap_or_default();
    let ratings = RatingsValues {
        crashes: ratings_input.crashes,
        hangs: ratings_input.hangs,
        artifact_events: ratings_input.artifact_events,
        fidelity: ratings_input.fidelity,
    };
    validate_ratings_values(&ratings, &mut issues);

    if !issues.is_empty() {
        return Err(ApiError::validation(issues));
    }

    Ok(ValidatedComplete {
        game: game.unwrap(),
        port: port.unwrap(),
        build: build.unwrap(),
        run: run_input,
        ratings,
        reason: reason.unwrap(),
        source,
    })
}

pub fn validate_run_input(run: &RunInput, issues: &mut Vec<ParseIssue>) {
    for (path, field) in [
        ("/run/gpu", &run.gpu),
        ("/run/cpu", &run.cpu),
        ("/run/driver", &run.driver),
        ("/run/mesa", &run.mesa),
        ("/run/kernel", &run.kernel),
        ("/run/runtime", &run.runtime),
        ("/run/graphics_preset", &run.graphics_preset),
        ("/run/upscaler", &run.upscaler),
        ("/run/frame_generation", &run.frame_generation),
        ("/run/ray_tracing", &run.ray_tracing),
        ("/run/scene", &run.scene),
    ] {
        if let Some(Some(value)) = field
            && value.trim().len() > 10_000
        {
            issues.push(field_issue(
                path,
                "invalid_value",
                "value is unreasonably long",
            ));
        }
    }
    if let Some(Some(ResolutionInput::Dimensions { width, height })) = &run.resolution
        && (*width == 0 || *height == 0)
    {
        issues.push(field_issue(
            "/run/resolution",
            "invalid_value",
            "resolution width and height must be greater than 0",
        ));
    }
    if let Some(Some(ResolutionInput::Text(text))) = &run.resolution
        && !text.trim().is_empty()
        && crate::parsers::buildwatch::parse_resolution(text).is_none()
    {
        issues.push(field_issue(
            "/run/resolution",
            "invalid_value",
            "resolution must look like '1920x1080' or be {width, height}",
        ));
    }
    if let Some(Some(target)) = run.target_fps
        && (!target.is_finite() || target <= 0.0)
    {
        issues.push(field_issue(
            "/run/target_fps",
            "invalid_value",
            "target_fps must be a finite number greater than 0",
        ));
    }
}

pub fn validate_ratings_values(ratings: &RatingsValues, issues: &mut Vec<ParseIssue>) {
    let stability = (ratings.crashes, ratings.hangs, ratings.artifact_events);
    match stability {
        (None, None, None) => {}
        (Some(_), Some(_), Some(_)) => {}
        _ => {
            for (present, path) in [
                (ratings.crashes.is_some(), "/ratings/crashes"),
                (ratings.hangs.is_some(), "/ratings/hangs"),
                (
                    ratings.artifact_events.is_some(),
                    "/ratings/artifact_events",
                ),
            ] {
                if !present {
                    issues.push(field_issue(
                        path,
                        "required",
                        "crashes, hangs and artifact_events must all be recorded together",
                    ));
                }
            }
        }
    }
    if let Some(fidelity) = ratings.fidelity
        && !(1..=5).contains(&fidelity)
    {
        issues.push(field_issue(
            "/ratings/fidelity",
            "invalid_value",
            "fidelity must be an integer from 1 to 5",
        ));
    }
}

pub fn validate_revision(body: RevisionBody) -> Result<ValidatedRevision, ApiError> {
    let mut issues = Vec::new();
    let (reason, source) = validate_reason_source(&body.reason, &body.source, &mut issues);
    let run = body.run.clone().unwrap_or_default();
    validate_run_input(&run, &mut issues);
    if let Some(ratings) = &body.ratings
        && let Some(Some(value)) = ratings.fidelity
        && !(1..=5).contains(&value)
    {
        issues.push(field_issue(
            "/ratings/fidelity",
            "invalid_value",
            "fidelity must be an integer from 1 to 5",
        ));
    }
    if !issues.is_empty() {
        return Err(ApiError::validation(issues));
    }
    Ok(ValidatedRevision {
        reason: reason.unwrap(),
        source,
        run,
        ratings: body.ratings,
    })
}

pub fn parse_positive_id(text: &str, name: &str) -> Result<i64, ApiError> {
    let id: i64 = text.parse().map_err(|_| {
        ApiError::validation(vec![field_issue(
            name,
            "invalid_value",
            format!("{name} must be a positive integer"),
        )])
    })?;
    if id <= 0 {
        return Err(ApiError::validation(vec![field_issue(
            name,
            "invalid_value",
            format!("{name} must be a positive integer"),
        )]));
    }
    Ok(id)
}

const RUN_FIELD_KEYS: [&str; 14] = [
    "gpu",
    "cpu",
    "driver",
    "mesa",
    "kernel",
    "runtime",
    "resolution",
    "graphics_preset",
    "preset",
    "upscaler",
    "frame_generation",
    "ray_tracing",
    "scene",
    "target_fps",
];

fn lift_top_level_run_fields(mut value: serde_json::Value) -> Result<serde_json::Value, ApiError> {
    let Some(object) = value.as_object_mut() else {
        return Ok(value);
    };
    if object.contains_key("run") {
        return Ok(value);
    }
    let mut lifted = serde_json::Map::new();
    for key in RUN_FIELD_KEYS {
        if let Some(field) = object.remove(key) {
            let target_key = if key == "preset" {
                "graphics_preset"
            } else {
                key
            };
            lifted.insert(target_key.to_string(), field);
        }
    }
    if let Some(notes) = object.remove("tester_notes") {
        lifted.insert("tester_notes".to_string(), notes);
    }
    if !lifted.is_empty() {
        object.insert("run".to_string(), serde_json::Value::Object(lifted));
    }
    Ok(value)
}

fn parse_transformed<T: for<'de> Deserialize<'de>>(
    bytes: &[u8],
    lift: bool,
) -> Result<T, ApiError> {
    let mut value: serde_json::Value = parse_json_body(bytes)?;
    if lift {
        value = lift_top_level_run_fields(value)?;
    }
    serde_json::from_value(value).map_err(|error| {
        ApiError::validation(vec![ParseIssue::new("invalid_field", error.to_string())])
    })
}

pub fn parse_complete_body(bytes: &[u8]) -> Result<CompleteImportBody, ApiError> {
    parse_transformed(bytes, true)
}

pub fn parse_revision_body(bytes: &[u8]) -> Result<RevisionBody, ApiError> {
    parse_transformed(bytes, true)
}

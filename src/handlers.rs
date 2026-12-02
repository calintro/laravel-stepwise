//! The console's routes: its page, its API, and the actions that change a run.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::sync::Arc;

use laravel::container::Inject;
use laravel::http::{Json, Request, Response, StatusCode};
use laravel::routing::Params;
use laravel::session::Session;
use laravel::time::{SignedDuration, Timestamp};
use laravel_workflow::workflow::{RunId, Status};
use serde_json::json;

use crate::config::StepwiseConfig;
use crate::dto::{
    ActionResponse, ApiErrorResponse, CancelRequest, MetaResponse, PruneRequest, PruneResponse,
    RecoverResponse, ResumeRequest, RunDetailDto, RunSummaryDto, RunsListResponse, StatsResponse,
};
use crate::redaction::Redactor;
use crate::repository::{
    CancelOutcome, ListedRun, ResumeOutcome, RetryOutcome, RunFilter, WorkflowRepository,
    WorkflowStats,
};
use crate::security::StepwiseGate;

/// The age a prune deletes runs older than when the request names none.
const DEFAULT_PRUNE_HOURS: u32 = 24;
/// The smallest age a prune may name.
const MIN_PRUNE_HOURS: u32 = 1;
/// The largest age a prune may name, ten years.
const MAX_PRUNE_HOURS: u32 = 87_600;

/// Everything the console's handlers share: its settings, its gate, its redactor, and its runs.
pub struct StepwiseRuntime {
    /// The console's settings.
    pub config: Arc<StepwiseConfig>,
    /// Who may read the console and who may change a run.
    pub gate: StepwiseGate,
    /// What the console hides.
    pub redactor: Redactor,
    /// Where the console reads and changes runs.
    pub repo: Arc<dyn WorkflowRepository>,
}

impl StepwiseRuntime {
    /// Builds the runtime the handlers resolve.
    #[must_use]
    pub fn new(
        config: Arc<StepwiseConfig>,
        gate: StepwiseGate,
        redactor: Redactor,
        repo: Arc<dyn WorkflowRepository>,
    ) -> Self {
        Self {
            config,
            gate,
            redactor,
            repo,
        }
    }
}

impl fmt::Debug for StepwiseRuntime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StepwiseRuntime")
            .field("config", &self.config)
            .field("gate", &self.gate)
            .field("redactor", &self.redactor)
            .finish_non_exhaustive()
    }
}

/// The console's page, which its bundle takes over once it loads.
pub async fn index(
    runtime: Inject<StepwiseRuntime>,
    session: Session,
    request: Request,
) -> laravel::axum::response::Html<String> {
    let can_mutate = runtime.gate.can_mutate(&request).await;
    let config = &runtime.config;
    let script = serde_json::to_string(&json!({
        "basePath": config.path,
        "apiBase": format!("{}/api", config.path),
        "environment": runtime.gate.environment().as_str(),
        "readOnly": config.read_only,
        "canMutate": can_mutate,
        "csrfToken": session.token(),
        "defaultLimit": config.default_limit,
        "maxLimit": config.max_limit,
        "resumeTemplates": config.resume_templates,
        "version": env!("CARGO_PKG_VERSION"),
    }))
    .unwrap_or_else(|_| "{}".to_owned());

    laravel::axum::response::Html(page(
        &laravel::url::vendor_asset("stepwise", "style.css"),
        &laravel::url::vendor_asset("stepwise", "app.js"),
        &escape_html(&session.token()),
        &escape_script_json(&script),
    ))
}

/// What the console tells its frontend about itself.
pub async fn meta(runtime: Inject<StepwiseRuntime>, request: Request) -> Json<MetaResponse> {
    let can_mutate = runtime.gate.can_mutate(&request).await;
    let config = &runtime.config;

    Json(MetaResponse {
        base_path: config.path.clone(),
        api_base: format!("{}/api", config.path),
        environment: runtime.gate.environment().as_str().to_owned(),
        read_only: config.read_only,
        can_mutate,
        default_limit: config.default_limit,
        max_limit: config.max_limit,
        resume_templates: config.resume_templates.clone(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
    })
}

/// How many runs the store holds in each status.
pub async fn stats(runtime: Inject<StepwiseRuntime>) -> laravel::Result<Json<StatsResponse>> {
    let stats: WorkflowStats = runtime.repo.stats(runtime.config.stats_limit).await?;

    Ok(Json(StatsResponse {
        pending: stats.pending,
        running: stats.running,
        waiting: stats.waiting,
        completed: stats.completed,
        failed: stats.failed,
        cancelled: stats.cancelled,
        overdue: stats.overdue,
        total: stats.total,
        truncated: stats.truncated,
        sampled_limit_per_status: stats.sampled_limit_per_status,
    }))
}

/// The runs that match the request's filters.
pub async fn list_runs(
    runtime: Inject<StepwiseRuntime>,
    request: Request,
) -> laravel::Result<Response> {
    let query = match parse_query(request.uri().query().unwrap_or_default()) {
        Ok(query) => query,
        Err(message) => return Ok(error(StatusCode::BAD_REQUEST, "invalid_query", &message)),
    };

    let limit = runtime
        .config
        .clamp_limit(query.limit.unwrap_or(runtime.config.default_limit));
    let filter = RunFilter {
        status: query.status,
        workflow: query.workflow.clone(),
        attributes: query.attributes.clone(),
        limit,
    };

    let overdue_ids = runtime.repo.overdue_ids().await?;

    let (runs, has_more) = if query.overdue {
        let mut records: Vec<_> = runtime
            .repo
            .overdue_runs()
            .await?
            .into_iter()
            .filter(|run| filter.matches(run))
            .collect();

        records.sort_by_key(|run| std::cmp::Reverse(run.created_at));

        let has_more = records.len() > limit;
        records.truncate(limit);

        let runs: Vec<RunSummaryDto> = records
            .iter()
            .map(|run| RunSummaryDto::from_record(run, true, &runtime.redactor))
            .collect();

        (runs, has_more)
    } else {
        let mut listed = runtime
            .repo
            .list(RunFilter {
                limit: limit.saturating_add(1),
                ..filter
            })
            .await?;
        let has_more = listed.len() > limit;
        listed.truncate(limit);

        let runs: Vec<RunSummaryDto> = listed
            .iter()
            .map(|run| summary(run, &runtime, &overdue_ids))
            .collect();

        (runs, has_more)
    };

    let workflows = workflows_of(&runs);

    Ok(Response::new(Json(RunsListResponse {
        runs,
        limit,
        has_more,
        workflows,
    })))
}

/// One run with its journal.
pub async fn show_run(
    runtime: Inject<StepwiseRuntime>,
    Params(id): Params<String>,
) -> laravel::Result<Response> {
    let Some(id) = parse_id(&id) else {
        return Ok(error(
            StatusCode::BAD_REQUEST,
            "invalid_id",
            "That isn't a run ID.",
        ));
    };

    let Some(details) = runtime.repo.find(id).await? else {
        return Ok(not_found());
    };

    let is_overdue = if details.run.status.has_ended() {
        false
    } else {
        runtime.repo.overdue_ids().await?.contains(&id)
    };
    let detail = RunDetailDto::from_parts(
        &details.run,
        &details.entries,
        details.waiting_tokens,
        is_overdue,
        &runtime.redactor,
    );

    Ok(Response::new(Json(detail)))
}

/// Continue a failed run from the step that failed.
pub async fn retry_run(
    runtime: Inject<StepwiseRuntime>,
    Params(id): Params<String>,
) -> laravel::Result<Response> {
    let Some(id) = parse_id(&id) else {
        return Ok(error(
            StatusCode::BAD_REQUEST,
            "invalid_id",
            "That isn't a run ID.",
        ));
    };

    match runtime.repo.retry(id).await? {
        RetryOutcome::Retried { id } => Ok(action(
            id,
            "retry",
            "queued",
            "The run continues from the step that failed.",
        )),
        RetryOutcome::NotFound => Ok(not_found()),
        RetryOutcome::NotRetryable => Ok(error(
            StatusCode::CONFLICT,
            "not_retryable",
            "Only a run that failed and kept its data can be retried.",
        )),
    }
}

/// Cancel a run that hasn't ended.
pub async fn cancel_run(
    runtime: Inject<StepwiseRuntime>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let Some(id) = parse_id(&id) else {
        return Ok(error(
            StatusCode::BAD_REQUEST,
            "invalid_id",
            "That isn't a run ID.",
        ));
    };

    let reason = match body(&request) {
        None => None,
        Some(content) => match serde_json::from_str::<CancelRequest>(&content) {
            Ok(body) => body
                .reason
                .map(|reason| reason.trim().to_owned())
                .filter(|reason| !reason.is_empty()),
            Err(parse_error) => {
                return Ok(error(
                    StatusCode::BAD_REQUEST,
                    "invalid_body",
                    &format!("The cancel request isn't JSON: {parse_error}"),
                ));
            }
        },
    };

    match runtime.repo.cancel(id, reason).await? {
        CancelOutcome::Cancelled { id } => {
            Ok(action(id, "cancel", "cancelled", "The run is cancelled."))
        }
        CancelOutcome::NotFound => Ok(not_found()),
        CancelOutcome::AlreadyEnded => Ok(error(
            StatusCode::CONFLICT,
            "already_ended",
            "The run has already completed, failed, or been cancelled.",
        )),
    }
}

/// Give a value to a run that waits for a token.
pub async fn resume_run(
    runtime: Inject<StepwiseRuntime>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let Some(id) = parse_id(&id) else {
        return Ok(error(
            StatusCode::BAD_REQUEST,
            "invalid_id",
            "That isn't a run ID.",
        ));
    };

    let Some(content) = body(&request) else {
        return Ok(error(
            StatusCode::BAD_REQUEST,
            "invalid_body",
            "A resume needs a JSON body with `token` and `value`.",
        ));
    };

    let body: ResumeRequest = match serde_json::from_str(&content) {
        Ok(body) => body,
        Err(parse_error) => {
            return Ok(error(
                StatusCode::BAD_REQUEST,
                "invalid_body",
                &format!("The resume request isn't JSON: {parse_error}"),
            ));
        }
    };

    let token = body.token.trim().to_owned();

    if token.is_empty() {
        return Ok(error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_token",
            "A resume needs a token.",
        ));
    }

    match runtime.repo.resume(id, token, body.value).await? {
        ResumeOutcome::Resumed { id } => Ok(action(
            id,
            "resume",
            "delivered",
            "The value reached the run.",
        )),
        ResumeOutcome::NotFound => Ok(not_found()),
        ResumeOutcome::AlreadyEnded => Ok(error(
            StatusCode::CONFLICT,
            "already_ended",
            "The run has already completed, failed, or been cancelled.",
        )),
        ResumeOutcome::TokenNotOwnedByRun => Ok(error(
            StatusCode::CONFLICT,
            "token_not_owned",
            "The run doesn't wait for that token.",
        )),
    }
}

/// Wake every run that was due before now and hasn't advanced.
pub async fn recover_overdue(runtime: Inject<StepwiseRuntime>) -> laravel::Result<Response> {
    let woken = runtime.repo.recover_overdue().await?;
    let message = match woken {
        0 => "No overdue workflow runs found.".to_owned(),
        1 => "1 workflow run woken.".to_owned(),
        woken => format!("{woken} workflow runs woken."),
    };

    Ok(Response::new((
        StatusCode::OK,
        Json(RecoverResponse {
            ok: true,
            action: "recover".to_owned(),
            woken,
            message,
        }),
    )))
}

/// Delete the runs that finished more than the request's hours ago.
pub async fn prune_runs(
    runtime: Inject<StepwiseRuntime>,
    request: Request,
) -> laravel::Result<Response> {
    let hours = match body(&request) {
        None => DEFAULT_PRUNE_HOURS,
        Some(content) => match serde_json::from_str::<PruneRequest>(&content) {
            Ok(body) => body.hours.unwrap_or(DEFAULT_PRUNE_HOURS),
            Err(parse_error) => {
                return Ok(error(
                    StatusCode::BAD_REQUEST,
                    "invalid_body",
                    &format!("The prune request isn't JSON: {parse_error}"),
                ));
            }
        },
    };

    if !(MIN_PRUNE_HOURS..=MAX_PRUNE_HOURS).contains(&hours) {
        return Ok(error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_hours",
            &format!(
                "A prune deletes runs that finished between {MIN_PRUNE_HOURS} and \
                 {MAX_PRUNE_HOURS} hours ago."
            ),
        ));
    }

    let before = laravel::now()
        .timestamp()
        .checked_sub(SignedDuration::from_hours(i64::from(hours)))
        .unwrap_or(Timestamp::MIN);
    let deleted = runtime.repo.prune(before).await?;
    let message = match deleted {
        0 => "No finished workflow runs found.".to_owned(),
        1 => "1 workflow run deleted.".to_owned(),
        deleted => format!("{deleted} workflow runs deleted."),
    };

    Ok(Response::new((
        StatusCode::OK,
        Json(PruneResponse {
            ok: true,
            action: "prune".to_owned(),
            deleted,
            hours,
            before,
            message,
        }),
    )))
}

/// The filters a listing reads from its query string.
#[derive(Debug, Default)]
struct Query {
    status: Option<Status>,
    workflow: Option<String>,
    attributes: BTreeMap<String, String>,
    overdue: bool,
    limit: Option<usize>,
}

/// Reads the query string, refusing the values the API documents as invalid.
fn parse_query(raw: &str) -> Result<Query, String> {
    let mut query = Query::default();

    for (key, value) in form_urlencoded::parse(raw.as_bytes()) {
        let value = value.trim();

        match key.as_ref() {
            "status" => {
                query.status = Some(
                    Status::from_name(value)
                        .ok_or_else(|| format!("`{value}` isn't a run status."))?,
                );
            }
            "workflow" => {
                if !value.is_empty() {
                    query.workflow = Some(value.to_owned());
                }
            }
            "attribute" => {
                let Some((name, attribute)) = value.split_once('=') else {
                    return Err("An attribute filter takes `name=value`.".to_owned());
                };
                let name = name.trim();

                if name.is_empty() {
                    return Err("An attribute filter needs an attribute name.".to_owned());
                }

                query
                    .attributes
                    .insert(name.to_owned(), attribute.to_owned());
            }
            "overdue" => {
                query.overdue = matches!(
                    value.to_ascii_lowercase().as_str(),
                    "true" | "1" | "yes" | "on"
                );
            }
            "limit" => {
                query.limit = Some(
                    value
                        .parse()
                        .map_err(|_| format!("`{value}` isn't a limit."))?,
                );
            }
            _ => {}
        }
    }

    Ok(query)
}

/// Summarizes one run, saying whether it's overdue.
fn summary(
    run: &ListedRun,
    runtime: &StepwiseRuntime,
    overdue_ids: &HashSet<RunId>,
) -> RunSummaryDto {
    RunSummaryDto::from_listed(run, overdue_ids.contains(&run.id), &runtime.redactor)
}

/// The names of the workflows a listing matched, in order and without repeats.
fn workflows_of(runs: &[RunSummaryDto]) -> Vec<String> {
    let mut workflows: Vec<String> = Vec::new();

    for run in runs {
        if !workflows.iter().any(|known| known == &run.workflow) {
            workflows.push(run.workflow.clone());
        }
    }

    workflows
}

/// Parses a run's ID from the path.
fn parse_id(id: &str) -> Option<RunId> {
    id.parse().ok()
}

/// The body of a request, when it has one that isn't blank.
fn body(request: &Request) -> Option<String> {
    let content = String::from_utf8_lossy(request.content()?).into_owned();

    if content.trim().is_empty() {
        None
    } else {
        Some(content)
    }
}

/// Answers with the action's result.
fn action(id: RunId, action: &str, status: &str, message: &str) -> Response {
    Response::new(Json(ActionResponse {
        ok: true,
        id: id.to_string(),
        action: action.to_owned(),
        status: status.to_owned(),
        message: Some(message.to_owned()),
    }))
}

/// Answers with the API's error shape.
fn error(status: StatusCode, code: &str, message: &str) -> Response {
    Response::new((
        status,
        Json(ApiErrorResponse {
            error: message.to_owned(),
            code: code.to_owned(),
        }),
    ))
}

/// Answers a `404` for a run the store doesn't have.
fn not_found() -> Response {
    error(
        StatusCode::NOT_FOUND,
        "not_found",
        "No workflow run has that ID.",
    )
}

/// The console's HTML shell.
fn page(style: &str, script: &str, csrf_token: &str, state: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="csrf-token" content="{csrf_token}">
<title>Stepwise</title>
<link rel="icon" type="image/svg+xml" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none'%3E%3Crect x='1' y='1' width='22' height='22' rx='5' fill='%2309090b'/%3E%3Crect x='4' y='5.5' width='10' height='3' rx='1' fill='%23fafafa'/%3E%3Crect x='7' y='10.5' width='10' height='3' rx='1' fill='%23fafafa' fill-opacity='0.72'/%3E%3Crect x='10' y='15.5' width='10' height='3' rx='1' fill='%23fafafa' fill-opacity='0.42'/%3E%3C/svg%3E">
<script>(function(){{try{{var t=localStorage.getItem('stepwise-theme');var d=t?t==='dark':window.matchMedia('(prefers-color-scheme: dark)').matches;if(d)document.documentElement.classList.add('dark');}}catch(e){{}}}})();</script>
<link rel="stylesheet" href="{style}">
</head>
<body>
<div id="stepwise-root"></div>
<script>window.__STEPWISE__ = {state};</script>
<script type="module" src="{script}"></script>
</body>
</html>"#
    )
}

/// Escapes the characters that would end an attribute or start markup.
fn escape_html(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());

    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }

    escaped
}

/// Escapes JSON for a `<script>` block, so a value can't close the element or break a line.
fn escape_script_json(json: &str) -> String {
    let mut escaped = String::with_capacity(json.len());

    for character in json.chars() {
        match character {
            '<' => escaped.push_str("\\u003c"),
            '>' => escaped.push_str("\\u003e"),
            '&' => escaped.push_str("\\u0026"),
            '\u{2028}' => escaped.push_str("\\u2028"),
            '\u{2029}' => escaped.push_str("\\u2029"),
            other => escaped.push(other),
        }
    }

    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_documented_query() {
        let query = parse_query(
            "status=waiting&workflow=Checkout&attribute=tenant%3Dacme&attribute=env%3Dprod&overdue=true&limit=25",
        )
        .expect("a valid query");

        assert_eq!(query.status, Some(Status::Waiting));
        assert_eq!(query.workflow.as_deref(), Some("Checkout"));
        assert_eq!(
            query.attributes.get("tenant").map(String::as_str),
            Some("acme")
        );
        assert_eq!(
            query.attributes.get("env").map(String::as_str),
            Some("prod")
        );
        assert!(query.overdue);
        assert_eq!(query.limit, Some(25));
    }

    #[test]
    fn refuses_invalid_queries() {
        assert!(parse_query("status=nope").is_err());
        assert!(parse_query("attribute=nope").is_err());
        assert!(parse_query("attribute=%3Dvalue").is_err());
        assert!(parse_query("limit=abc").is_err());
        assert!(parse_query("limit=-1").is_err());
    }

    #[test]
    fn escapes_script_json() {
        assert_eq!(
            escape_script_json(r#"{"a":"</script>"}"#),
            r#"{"a":"\u003c/script\u003e"}"#
        );
        assert_eq!(escape_script_json(r#"{"a":"&"}"#), r#"{"a":"\u0026"}"#);
    }

    #[test]
    fn escapes_markup() {
        assert_eq!(escape_html("\"<b>&'"), "&quot;&lt;b&gt;&amp;&#39;");
    }

    #[test]
    fn keeps_the_unique_workflow_names() {
        let runs = vec![
            summary_for("Checkout"),
            summary_for("Checkout"),
            summary_for("OnboardUser"),
        ];

        assert_eq!(workflows_of(&runs), vec!["Checkout", "OnboardUser"]);
    }

    fn summary_for(workflow: &str) -> RunSummaryDto {
        RunSummaryDto {
            id: "0198c3a0-7d6e-7c41-9a55-2f1f6f2f7a10".to_owned(),
            workflow: workflow.to_owned(),
            status: "waiting".to_owned(),
            attributes: BTreeMap::new(),
            wake_at: None,
            created_at: "2024-01-01T00:00:00Z".parse().expect("a timestamp"),
            finished_at: None,
            duration_ms: None,
            is_overdue: false,
        }
    }
}

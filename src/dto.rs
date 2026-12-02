//! The shapes the console answers with, redacted as they're built.

use std::collections::BTreeMap;

use laravel::time::Timestamp;
use laravel_workflow::workflow::store::{Entry, EntryStatus, Kind, RunRecord};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::ResumeTemplate;
use crate::redaction::Redactor;
use crate::repository::ListedRun;

/// A run, as the console lists it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunSummaryDto {
    /// The run's ID.
    pub id: String,
    /// The workflow's registered name.
    pub workflow: String,
    /// The run's status, such as `waiting`.
    pub status: String,
    /// The run's labels, with sensitive values hidden.
    pub attributes: BTreeMap<String, String>,
    /// When the run next has something to do.
    pub wake_at: Option<Timestamp>,
    /// When the run started.
    pub created_at: Timestamp,
    /// When the run completed, failed, or was cancelled.
    pub finished_at: Option<Timestamp>,
    /// How long the run has taken, in milliseconds, once it ended.
    pub duration_ms: Option<i64>,
    /// Whether the run was due before now and hasn't advanced.
    pub is_overdue: bool,
}

/// One line of a run's journal, as the console shows it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntryDto {
    /// The entry's position in the journal, from zero.
    pub index: usize,
    /// `step`, `sleep`, `wait`, or `inbox`.
    pub kind: String,
    /// The step's name, the wait's token, or the inbox's token and value number.
    pub name: String,
    /// The token a wait or inbox entry reads, when the entry names one.
    pub token: Option<String>,
    /// `pending`, `completed`, or `failed`.
    pub status: String,
    /// How many times the step was tried.
    pub tries: u32,
    /// What the step returned or what resumed the wait, with secrets hidden.
    pub output: Option<Value>,
    /// What the step's last try failed with, with secrets hidden.
    pub error: Option<String>,
    /// When the sleep ends, the wait times out, or the step is tried again.
    pub wake_at: Option<Timestamp>,
    /// When the run first reached the entry.
    pub started_at: Timestamp,
    /// When the entry completed or failed.
    pub finished_at: Option<Timestamp>,
    /// How long the entry took, in milliseconds, once it ended.
    pub duration_ms: Option<i64>,
    /// Whether the entry was due before now and hasn't finished.
    pub timed_out: bool,
}

/// One run, with its journal, as the console shows it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunDetailDto {
    /// The run's ID.
    pub id: String,
    /// The workflow's registered name.
    pub workflow: String,
    /// The run's status.
    pub status: String,
    /// The queue connection the run's jobs use.
    pub connection: String,
    /// The queue the run's jobs join.
    pub queue: String,
    /// The workflow struct the run started with, with secrets hidden.
    pub input: Value,
    /// The context values the run started with, with secrets hidden.
    pub context: Value,
    /// What the workflow returned, with secrets hidden.
    pub output: Option<Value>,
    /// The error the run failed with, or the reason it was cancelled, with secrets hidden.
    pub error: Option<String>,
    /// The run's labels, with sensitive values hidden.
    pub attributes: BTreeMap<String, String>,
    /// When the run next has something to do.
    pub wake_at: Option<Timestamp>,
    /// When the run started.
    pub created_at: Timestamp,
    /// When the run completed, failed, or was cancelled.
    pub finished_at: Option<Timestamp>,
    /// How long the run took, in milliseconds, once it ended.
    pub duration_ms: Option<i64>,
    /// Whether the store deleted the run's data when it finished.
    pub purged: bool,
    /// Whether the run was due before now and hasn't advanced.
    pub is_overdue: bool,
    /// The tokens the run waits for.
    pub waiting_tokens: Vec<String>,
    /// The run's journal, in the order the run reached its entries.
    pub entries: Vec<EntryDto>,
}

/// What a listing answers with.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunsListResponse {
    /// The runs the listing matched, newest first.
    pub runs: Vec<RunSummaryDto>,
    /// The limit the listing applied.
    pub limit: usize,
    /// Whether more runs matched than the limit returns.
    pub has_more: bool,
    /// The names of the workflows the listing matched.
    pub workflows: Vec<String>,
}

/// How many runs the store holds in each status.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StatsResponse {
    /// Runs that haven't advanced yet.
    pub pending: usize,
    /// Runs a worker is advancing.
    pub running: usize,
    /// Runs that sleep, wait for a token, or wait to try a step again.
    pub waiting: usize,
    /// Runs whose workflow returned.
    pub completed: usize,
    /// Runs whose workflow failed.
    pub failed: usize,
    /// Runs that were cancelled.
    pub cancelled: usize,
    /// Runs that were due before now and haven't advanced.
    pub overdue: usize,
    /// Every run the store holds, from the samples these counts come from.
    pub total: usize,
    /// Whether a sample stopped at its limit, so a count is a floor rather than a total.
    pub truncated: bool,
    /// How many runs of each status the counts sampled.
    pub sampled_limit_per_status: usize,
}

/// What a mutation answers with.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionResponse {
    /// Whether the action happened.
    pub ok: bool,
    /// The run the action applied to.
    pub id: String,
    /// The action's name: `retry`, `cancel`, or `resume`.
    pub action: String,
    /// The run's status after the action.
    pub status: String,
    /// What the action did, in a sentence.
    pub message: Option<String>,
}

/// What the console tells its frontend about itself.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetaResponse {
    /// The path the console answers on, such as `/workflows`.
    pub base_path: String,
    /// The path the console's API answers on, such as `/workflows/api`.
    pub api_base: String,
    /// The environment the application runs in.
    pub environment: String,
    /// Whether the console refuses every mutation.
    pub read_only: bool,
    /// Whether the request may retry, cancel, or resume a run.
    pub can_mutate: bool,
    /// How many runs a listing returns when the request names no limit.
    pub default_limit: usize,
    /// The largest limit a request may ask for.
    pub max_limit: usize,
    /// The values the console offers when an operator resumes a waiting run.
    pub resume_templates: Vec<ResumeTemplate>,
    /// The console's version.
    pub version: String,
}

/// An error the API answers with.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiErrorResponse {
    /// What went wrong, in a sentence.
    pub error: String,
    /// A stable code, such as `not_found` or `read_only`.
    pub code: String,
}

/// The body of a cancel request.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CancelRequest {
    /// Why the run is cancelled, which the run's error shows.
    pub reason: Option<String>,
}

/// The body of a resume request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResumeRequest {
    /// The token the run waits for.
    pub token: String,
    /// The value to give the run.
    pub value: Value,
}

/// What waking the overdue runs answered with.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoverResponse {
    /// Whether the wake-up ran.
    pub ok: bool,
    /// The action's name, `recover`.
    pub action: String,
    /// How many overdue runs woke.
    pub woken: usize,
    /// What the wake-up did, in a sentence.
    pub message: String,
}

/// The body of a prune request.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PruneRequest {
    /// Delete the runs that finished more than this many hours ago, defaulting to 24.
    pub hours: Option<u32>,
}

/// What pruning the finished runs answered with.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PruneResponse {
    /// Whether the prune ran.
    pub ok: bool,
    /// The action's name, `prune`.
    pub action: String,
    /// How many runs the prune deleted.
    pub deleted: u64,
    /// The age the prune applied, in hours.
    pub hours: u32,
    /// The moment the prune kept every run finished at or after.
    pub before: Timestamp,
    /// What the prune did, in a sentence.
    pub message: String,
}

impl RunSummaryDto {
    /// Summarizes a run that `workflow:list` returned.
    #[must_use]
    pub fn from_listed(run: &ListedRun, is_overdue: bool, redactor: &Redactor) -> Self {
        Self {
            id: run.id.to_string(),
            workflow: run.workflow.clone(),
            status: run.status.as_str().to_owned(),
            attributes: redactor.redact_attributes(&run.attributes),
            wake_at: run.wake_at,
            created_at: run.created_at,
            finished_at: run.finished_at,
            duration_ms: duration(run.created_at, run.finished_at),
            is_overdue,
        }
    }

    /// Summarizes a run the store returned, such as an overdue one.
    #[must_use]
    pub fn from_record(run: &RunRecord, is_overdue: bool, redactor: &Redactor) -> Self {
        Self {
            id: run.id.to_string(),
            workflow: run.workflow.clone(),
            status: run.status.as_str().to_owned(),
            attributes: redactor.redact_attributes(&run.attributes),
            wake_at: run.wake_at,
            created_at: run.created_at,
            finished_at: run.finished_at,
            duration_ms: duration(run.created_at, run.finished_at),
            is_overdue,
        }
    }
}

impl EntryDto {
    /// Shows one journal entry of a run, with its secrets hidden.
    #[must_use]
    pub fn from_entry(index: usize, entry: &Entry, redactor: &Redactor) -> Self {
        let timed_out = matches!(entry.kind, Kind::Wait | Kind::Inbox)
            && entry.status == EntryStatus::Completed
            && entry.output.is_none();

        Self {
            index,
            kind: entry.kind.as_str().to_owned(),
            name: entry.name.clone(),
            token: token_of(entry),
            status: entry.status.as_str().to_owned(),
            tries: entry.tries,
            output: entry
                .output
                .as_deref()
                .map(|output| redactor.redact_json_str(output)),
            error: entry
                .error
                .as_deref()
                .map(|error| redactor.redact_text(error)),
            wake_at: entry.wake_at,
            started_at: entry.started_at,
            finished_at: entry.finished_at,
            duration_ms: duration(entry.started_at, entry.finished_at),
            timed_out,
        }
    }
}

impl RunDetailDto {
    /// Shows one run with its journal, with its secrets hidden.
    #[must_use]
    pub fn from_parts(
        run: &RunRecord,
        entries: &[Entry],
        waiting_tokens: Vec<String>,
        is_overdue: bool,
        redactor: &Redactor,
    ) -> Self {
        Self {
            id: run.id.to_string(),
            workflow: run.workflow.clone(),
            status: run.status.as_str().to_owned(),
            connection: run.connection.clone(),
            queue: run.queue.clone(),
            input: redactor.redact_json_str(&run.input),
            context: redactor.redact_json_str(&run.context),
            output: run
                .output
                .as_deref()
                .map(|output| redactor.redact_json_str(output)),
            error: run
                .error
                .as_deref()
                .map(|error| redactor.redact_text(error)),
            attributes: redactor.redact_attributes(&run.attributes),
            wake_at: run.wake_at,
            created_at: run.created_at,
            finished_at: run.finished_at,
            duration_ms: duration(run.created_at, run.finished_at),
            purged: run.purge && run.status.has_ended(),
            is_overdue,
            waiting_tokens,
            entries: entries
                .iter()
                .enumerate()
                .map(|(index, entry)| EntryDto::from_entry(index, entry, redactor))
                .collect(),
        }
    }
}

/// The token a wait or inbox entry reads, when the entry names one.
fn token_of(entry: &Entry) -> Option<String> {
    match entry.kind {
        Kind::Wait => Some(entry.name.clone()),
        Kind::Inbox => entry
            .name
            .rsplit_once(" #")
            .map(|(token, _)| token.to_owned())
            .or_else(|| Some(entry.name.clone())),
        _ => None,
    }
}

/// How long a stretch of the run took, in milliseconds, once it ended.
fn duration(started_at: Timestamp, finished_at: Option<Timestamp>) -> Option<i64> {
    finished_at.map(|finished_at| finished_at.as_millisecond() - started_at.as_millisecond())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::redaction::RedactionConfig;
    use laravel_workflow::workflow::Status;

    #[test]
    fn durations_are_measured_once_the_run_ends() {
        let start: Timestamp = "2024-01-01T00:00:00Z".parse().expect("a timestamp");

        assert_eq!(duration(start, None), None);
        assert_eq!(
            duration(
                start,
                Some(
                    start
                        .checked_add(std::time::Duration::from_millis(1500))
                        .expect("a later time")
                )
            ),
            Some(1500)
        );
    }

    #[test]
    fn summaries_hide_sensitive_attributes() {
        let redactor = Redactor::new(RedactionConfig::default());
        let run = ListedRun {
            id: "0198c3a0-7d6e-7c41-9a55-2f1f6f2f7a10"
                .parse()
                .expect("a run id"),
            workflow: "Checkout".to_owned(),
            status: Status::Waiting,
            attributes: BTreeMap::from([
                ("tenant".to_owned(), "acme".to_owned()),
                ("api_key".to_owned(), "sk-live".to_owned()),
            ]),
            wake_at: None,
            created_at: "2024-01-01T00:00:00Z".parse().expect("a timestamp"),
            finished_at: None,
        };

        let summary = RunSummaryDto::from_listed(&run, true, &redactor);

        assert_eq!(summary.status, "waiting");
        assert_eq!(summary.attributes["tenant"], "acme");
        assert_eq!(summary.attributes["api_key"], "[REDACTED]");
        assert!(summary.is_overdue);
        assert_eq!(summary.duration_ms, None);
    }
}

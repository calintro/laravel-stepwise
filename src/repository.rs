//! Where the console reads runs from, and how it changes them.

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::sync::{Arc, OnceLock};

use futures_util::future::BoxFuture;
use laravel::time::Timestamp;
use laravel_console::console::{Commands, CommandsInternals as _, Console, ConsoleInternals as _};
use laravel_workflow::workflow::store::{Entry, EntryStatus, Kind, RunRecord};
use laravel_workflow::workflow::{ErasedStore, Manager, RunId, Status};
use serde::{Deserialize, Deserializer};

/// Which runs a listing returns.
#[derive(Debug, Clone, Default)]
pub struct RunFilter {
    /// Only runs in this status.
    pub status: Option<Status>,
    /// Only runs of this workflow.
    pub workflow: Option<String>,
    /// Only runs with every one of these attributes.
    pub attributes: BTreeMap<String, String>,
    /// At most this many runs.
    pub limit: usize,
}

impl RunFilter {
    /// Whether `run` passes the status, workflow, and attribute filters.
    #[must_use]
    pub fn matches(&self, run: &RunRecord) -> bool {
        self.status.is_none_or(|status| run.status == status)
            && self
                .workflow
                .as_ref()
                .is_none_or(|workflow| run.workflow == *workflow)
            && self
                .attributes
                .iter()
                .all(|(name, value)| run.attributes.get(name) == Some(value))
    }
}

/// A run as `workflow:list --json` reports it.
#[derive(Debug, Clone, Deserialize)]
pub struct ListedRun {
    /// The run's ID.
    pub id: RunId,
    /// The workflow's registered name.
    pub workflow: String,
    /// The run's status, as `workflow:list --json` prints its name.
    #[serde(deserialize_with = "deserialize_status")]
    pub status: Status,
    /// The run's labels.
    pub attributes: BTreeMap<String, String>,
    /// When the run next has something to do.
    pub wake_at: Option<Timestamp>,
    /// When the run started.
    pub created_at: Timestamp,
    /// When the run completed, failed, or was cancelled.
    pub finished_at: Option<Timestamp>,
}

/// Reads the status name that `workflow:list --json` prints, such as `waiting`.
fn deserialize_status<'de, D>(deserializer: D) -> Result<Status, D::Error>
where
    D: Deserializer<'de>,
{
    let name = String::deserialize(deserializer)?;

    Status::from_name(&name)
        .ok_or_else(|| serde::de::Error::custom(format!("`{name}` isn't a run status")))
}

/// One run with its journal and the tokens it waits for.
#[derive(Debug, Clone)]
pub struct RunDetails {
    /// The run as the store keeps it.
    pub run: RunRecord,
    /// The run's journal, in the order the run reached its entries.
    pub entries: Vec<Entry>,
    /// The tokens the run waits for.
    pub waiting_tokens: Vec<String>,
}

/// How many runs the store holds in each status.
#[derive(Debug, Clone, Default)]
pub struct WorkflowStats {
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
    /// Every run the samples counted.
    pub total: usize,
    /// Whether a sample stopped at its limit.
    pub truncated: bool,
    /// How many runs of each status the counts sampled.
    pub sampled_limit_per_status: usize,
}

/// What a retry did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryOutcome {
    /// The run is queued to continue from the step that failed.
    Retried {
        /// The run that was retried.
        id: RunId,
    },
    /// No run has the ID.
    NotFound,
    /// The run hasn't failed, or the store deleted its data when it finished.
    NotRetryable,
}

/// What a cancel did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelOutcome {
    /// The run is cancelled.
    Cancelled {
        /// The run that was cancelled.
        id: RunId,
    },
    /// No run has the ID.
    NotFound,
    /// The run had already completed, failed, or been cancelled.
    AlreadyEnded,
}

/// What a resume did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResumeOutcome {
    /// The value reached the run.
    Resumed {
        /// The run that took the value.
        id: RunId,
    },
    /// No run has the ID.
    NotFound,
    /// The run had already completed, failed, or been cancelled.
    AlreadyEnded,
    /// The run doesn't wait for the token.
    TokenNotOwnedByRun,
}

/// Reads and changes workflow runs, so the console can run against a store of its own in a test.
pub trait WorkflowRepository: Send + Sync + 'static {
    /// The runs that match `filter`, newest first.
    fn list(&self, filter: RunFilter) -> BoxFuture<'_, laravel::Result<Vec<ListedRun>>>;

    /// The IDs of the runs that were due before now and haven't advanced.
    fn overdue_ids(&self) -> BoxFuture<'_, laravel::Result<HashSet<RunId>>>;

    /// The runs that were due before now and haven't advanced.
    fn overdue_runs(&self) -> BoxFuture<'_, laravel::Result<Vec<RunRecord>>>;

    /// One run with its journal, or `None` when no run has the ID.
    fn find(&self, id: RunId) -> BoxFuture<'_, laravel::Result<Option<RunDetails>>>;

    /// How many runs the store holds in each status, sampling at most `limit_per_status` of each.
    fn stats(&self, limit_per_status: usize) -> BoxFuture<'_, laravel::Result<WorkflowStats>>;

    /// Continue a failed run from the step that failed.
    fn retry(&self, id: RunId) -> BoxFuture<'_, laravel::Result<RetryOutcome>>;

    /// Cancel a run that hasn't ended, with an optional reason.
    fn cancel(
        &self,
        id: RunId,
        reason: Option<String>,
    ) -> BoxFuture<'_, laravel::Result<CancelOutcome>>;

    /// Give a value to the run that waits for `token`.
    fn resume(
        &self,
        id: RunId,
        token: String,
        value: serde_json::Value,
    ) -> BoxFuture<'_, laravel::Result<ResumeOutcome>>;

    /// Wake every run that was due before now and hasn't advanced, and answer how many woke.
    fn recover_overdue(&self) -> BoxFuture<'_, laravel::Result<usize>>;

    /// Delete the runs that finished before `before`, and answer how many were deleted.
    fn prune(&self, before: Timestamp) -> BoxFuture<'_, laravel::Result<u64>>;
}

/// The runs of the application's own workflow store.
#[derive(Debug, Clone, Copy, Default)]
pub struct LaravelWorkflowRepository;

impl LaravelWorkflowRepository {
    /// Reads the application's workflow store.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl WorkflowRepository for LaravelWorkflowRepository {
    fn list(&self, filter: RunFilter) -> BoxFuture<'_, laravel::Result<Vec<ListedRun>>> {
        Box::pin(async move {
            let mut arguments = vec!["workflow:list".to_owned(), "--json".to_owned()];

            if let Some(status) = filter.status {
                arguments.push(format!("--status={}", status.as_str()));
            }
            if let Some(workflow) = &filter.workflow {
                arguments.push(format!("--name={workflow}"));
            }
            for (name, value) in &filter.attributes {
                arguments.push(format!("--attribute={name}={value}"));
            }
            arguments.push(format!("--limit={}", filter.limit.max(1)));

            let (code, stdout, stderr) = run_command(arguments).await?;

            if code != 0 {
                return Err(laravel::Error::msg(format!(
                    "`workflow:list` failed: {}",
                    stderr.trim()
                )));
            }

            let listed: Vec<ListedRun> = serde_json::from_str(stdout.trim()).map_err(|error| {
                laravel::Error::msg(format!(
                    "`workflow:list --json` printed something else: {error}"
                ))
            })?;

            Ok(listed)
        })
    }

    fn overdue_ids(&self) -> BoxFuture<'_, laravel::Result<HashSet<RunId>>> {
        Box::pin(async move {
            let store = store().await?;
            let overdue = store.overdue(now()).await?;

            Ok(overdue.into_iter().map(|run| run.id).collect())
        })
    }

    fn overdue_runs(&self) -> BoxFuture<'_, laravel::Result<Vec<RunRecord>>> {
        Box::pin(async move {
            let store = store().await?;

            store.overdue(now()).await
        })
    }

    fn find(&self, id: RunId) -> BoxFuture<'_, laravel::Result<Option<RunDetails>>> {
        Box::pin(async move {
            let store = store().await?;
            let Some(run) = store.find(id).await? else {
                return Ok(None);
            };
            let entries = store.entries(id).await?;
            let waiting_tokens = waiting_tokens(&entries);

            Ok(Some(RunDetails {
                run,
                entries,
                waiting_tokens,
            }))
        })
    }

    fn stats(&self, limit_per_status: usize) -> BoxFuture<'_, laravel::Result<WorkflowStats>> {
        Box::pin(async move {
            let limit = limit_per_status.max(1);
            let mut stats = WorkflowStats {
                sampled_limit_per_status: limit,
                ..WorkflowStats::default()
            };

            for status in [
                Status::Pending,
                Status::Running,
                Status::Waiting,
                Status::Completed,
                Status::Failed,
                Status::Cancelled,
            ] {
                let filter = RunFilter {
                    status: Some(status),
                    limit: limit.saturating_add(1),
                    ..RunFilter::default()
                };
                let runs = self.list(filter).await?;
                let hit_limit = runs.len() > limit;
                let count = runs.len().min(limit);

                stats.truncated |= hit_limit;
                stats.total += count;

                match status {
                    Status::Pending => stats.pending = count,
                    Status::Running => stats.running = count,
                    Status::Waiting => stats.waiting = count,
                    Status::Completed => stats.completed = count,
                    Status::Failed => stats.failed = count,
                    Status::Cancelled => stats.cancelled = count,
                    _ => {}
                }
            }

            stats.overdue = self.overdue_ids().await?.len();

            Ok(stats)
        })
    }

    fn retry(&self, id: RunId) -> BoxFuture<'_, laravel::Result<RetryOutcome>> {
        Box::pin(async move {
            let store = store().await?;

            let Some(run) = store.find(id).await? else {
                return Ok(RetryOutcome::NotFound);
            };

            if run.status != Status::Failed || run.purge {
                return Ok(RetryOutcome::NotRetryable);
            }

            // `workflow:retry` retries the run and queues its next advance together, the two
            // steps that must not be split, so the console runs it rather than the store.
            let (code, _stdout, stderr) =
                run_command(vec!["workflow:retry".to_owned(), id.to_string()]).await?;

            if code != 0 {
                return Err(laravel::Error::msg(format!(
                    "`workflow:retry` failed: {}",
                    stderr.trim()
                )));
            }

            Ok(RetryOutcome::Retried { id })
        })
    }

    fn cancel(
        &self,
        id: RunId,
        reason: Option<String>,
    ) -> BoxFuture<'_, laravel::Result<CancelOutcome>> {
        Box::pin(async move {
            let store = store().await?;

            let Some(run) = store.find(id).await? else {
                return Ok(CancelOutcome::NotFound);
            };

            if run.status.has_ended() {
                return Ok(CancelOutcome::AlreadyEnded);
            }

            let mut cancel = laravel::workflow::cancel(id);

            if let Some(reason) = reason.filter(|reason| !reason.is_empty()) {
                cancel = cancel.reason(reason);
            }

            if !cancel.await? {
                return Ok(CancelOutcome::AlreadyEnded);
            }

            Ok(CancelOutcome::Cancelled { id })
        })
    }

    fn resume(
        &self,
        id: RunId,
        token: String,
        value: serde_json::Value,
    ) -> BoxFuture<'_, laravel::Result<ResumeOutcome>> {
        Box::pin(async move {
            let store = store().await?;

            let Some(run) = store.find(id).await? else {
                return Ok(ResumeOutcome::NotFound);
            };

            if run.status.has_ended() {
                return Ok(ResumeOutcome::AlreadyEnded);
            }

            if !owns_token(&*store, id, &token).await? {
                return Ok(ResumeOutcome::TokenNotOwnedByRun);
            }

            // `workflow::resume` takes the value and queues the run's next advance together.
            match laravel::workflow::resume(token, value).await? {
                laravel::workflow::Resumed::NotFound => Ok(ResumeOutcome::TokenNotOwnedByRun),
                _ => Ok(ResumeOutcome::Resumed { id }),
            }
        })
    }

    fn recover_overdue(&self) -> BoxFuture<'_, laravel::Result<usize>> {
        Box::pin(async move {
            let overdue = store().await?.overdue(now()).await?.len();

            if overdue == 0 {
                return Ok(0);
            }

            // `workflow:recover` queues an advance of every overdue run, the step the console
            // must not take over, so it runs the command rather than the store.
            let (code, _stdout, stderr) = run_command(vec!["workflow:recover".to_owned()]).await?;

            if code != 0 {
                return Err(laravel::Error::msg(format!(
                    "`workflow:recover` failed: {}",
                    stderr.trim()
                )));
            }

            Ok(woken_in(&stderr).unwrap_or(overdue))
        })
    }

    fn prune(&self, before: Timestamp) -> BoxFuture<'_, laravel::Result<u64>> {
        Box::pin(async move { store().await?.prune(before).await })
    }
}

/// The number `workflow:recover` reports it woke, such as the `3` in `3 workflow runs woken.`.
fn woken_in(output: &str) -> Option<usize> {
    if output.contains("No overdue workflow runs found") {
        return Some(0);
    }

    output
        .split_whitespace()
        .find_map(|word| word.parse::<usize>().ok())
}

/// Whether `run` holds `token`, waiting for it now or about to wait for it.
async fn owns_token(store: &dyn ErasedStore, id: RunId, token: &str) -> laravel::Result<bool> {
    match store.waiting(token).await? {
        Some(owner) => Ok(owner == id),
        None => Ok(waiting_tokens(&store.entries(id).await?)
            .iter()
            .any(|waiting| waiting == token)),
    }
}

/// The tokens the run's journal waits for, from its pending waits and inboxes.
fn waiting_tokens(entries: &[Entry]) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();

    for entry in entries {
        if entry.status != EntryStatus::Pending {
            continue;
        }

        let token = match entry.kind {
            Kind::Wait => Some(entry.name.as_str()),
            Kind::Inbox => entry.name.rsplit_once(" #").map(|(token, _)| token),
            _ => None,
        };

        if let Some(token) = token
            && !tokens.iter().any(|known| known == token)
        {
            tokens.push(token.to_owned());
        }
    }

    tokens
}

/// The application's workflow store.
async fn store() -> laravel::Result<Arc<dyn ErasedStore>> {
    laravel::resolve::<Manager>().await?.store()
}

/// The application's current time.
fn now() -> Timestamp {
    laravel::now().timestamp()
}

/// The application's commands, registered once for every listing and retry.
fn commands() -> &'static Commands {
    static COMMANDS: OnceLock<Commands> = OnceLock::new();

    COMMANDS.get_or_init(|| {
        let mut commands = Commands::default();

        laravel_workflow::workflow::commands::register(&mut commands);

        commands
    })
}

/// Runs one command with a console that captures its output, and returns its exit code and
/// streams.
async fn run_command(arguments: Vec<String>) -> laravel::Result<(u8, String, String)> {
    let argv = arguments.into_iter().map(OsString::from).collect();
    let mut console = Console::captured();
    let code = commands()
        .run(OsString::from("app"), argv, &mut console)
        .await?;
    let (stdout, stderr) = console.into_output();

    Ok((code, stdout, stderr))
}

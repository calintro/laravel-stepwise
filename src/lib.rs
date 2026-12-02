//! Stepwise — the operational console for Laravel Rust Durable Workflows.
//!
//! Register [`StepwiseServiceProvider`] and the application serves a page at `/workflows`, its
//! JSON API beside it, and its assets under `/vendor/stepwise`. The console reads runs from the
//! application's own workflow store, so it needs no database, no queue, and no frontend build
//! step of its own.
//!
//! ```no_run
//! use laravel::Application;
//! use laravel_stepwise::StepwiseServiceProvider;
//!
//! fn main() {
//!     Application::configure()
//!         .with_providers(|providers| {
//!             providers.add(StepwiseServiceProvider::new());
//!         })
//!         .run();
//! }
//! ```
//!
//! # Who may look
//!
//! Without a gate, only a local or testing application allows the console at all, so deploying it
//! to production fails closed. Give it a gate there:
//!
//! ```
//! use laravel_stepwise::StepwiseServiceProvider;
//!
//! let provider = StepwiseServiceProvider::new()
//!     .authorize(|request| request.header("x-ops-key") == Some("s3cret"))
//!     .authorize_mutations(|request| request.header("x-ops-key") == Some("s3cret"))
//!     .read_only(false);
//! # let _ = provider;
//! ```
//!
//! # What it hides
//!
//! Every value the console answers with passes through a [`Redactor`], which hides the values of
//! keys such as `password` and `api_key`, and scrubs bearer tokens, URL passwords, and
//! `key=value` secrets out of error text. Add your own keys with
//! [`StepwiseServiceProvider::redact_keys`].
//!
//! # What it changes
//!
//! A run can be retried from the step that failed, cancelled with a reason, or resumed with a
//! value for the token it waits for. Each action is a `POST` to the run's API path, gated by
//! [`StepwiseServiceProvider::authorize_mutations`] and refused when the console is read-only.

mod config;
mod dto;
mod handlers;
mod provider;
mod redaction;
mod repository;
mod security;

pub use crate::config::{
    DEFAULT_PATH, ResumeTemplate, StepwiseConfig, StepwiseOverrides, normalize_path,
};
pub use crate::dto::{
    ActionResponse, ApiErrorResponse, CancelRequest, EntryDto, MetaResponse, PruneRequest,
    PruneResponse, RecoverResponse, ResumeRequest, RunDetailDto, RunSummaryDto, RunsListResponse,
    StatsResponse,
};
pub use crate::handlers::StepwiseRuntime;
pub use crate::provider::{AccessGate, StepwiseServiceProvider};
pub use crate::redaction::{DEFAULT_SENSITIVE_KEYS, RedactionConfig, Redactor};
pub use crate::repository::{
    CancelOutcome, LaravelWorkflowRepository, ListedRun, ResumeOutcome, RetryOutcome, RunDetails,
    RunFilter, WorkflowRepository, WorkflowStats,
};
pub use crate::security::{AuthorizeAccess, AuthorizeMutation, StepwiseGate};

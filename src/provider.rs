//! The service provider that adds the console to an application.

use std::fmt;
use std::sync::Arc;

use futures_util::future::BoxFuture;
use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::Request;

use crate::config::{GateFn, ResumeTemplate, StepwiseConfig, StepwiseOverrides};
use crate::handlers::{self, StepwiseRuntime};
use crate::redaction::{RedactionConfig, Redactor};
use crate::repository::{LaravelWorkflowRepository, WorkflowRepository};
use crate::security::{AuthorizeAccess, AuthorizeMutation, StepwiseGate};

/// A gate that needs to look something up before it answers.
///
/// Use it with [`StepwiseServiceProvider::authorize_async`] when the decision awaits, such as
/// fetching the signed-in user. For a decision you already have, pass a plain closure to
/// [`authorize`](StepwiseServiceProvider::authorize) instead.
pub trait AccessGate: Send + Sync + 'static {
    /// Whether the request may use the console.
    fn allows<'a>(self: Arc<Self>, request: &'a Request) -> BoxFuture<'a, bool>;
}

/// Adds the console's page, API, assets, and middleware to an application.
///
/// ```
/// use laravel_stepwise::StepwiseServiceProvider;
///
/// laravel::Application::configure()
///     .with_providers(|providers| {
///         providers.add(
///             StepwiseServiceProvider::new()
///                 .path("/ops/workflows")
///                 .authorize(|request| request.header("x-ops-key") == Some("s3cret")),
///         );
///     });
/// ```
#[derive(Default)]
pub struct StepwiseServiceProvider {
    overrides: StepwiseOverrides,
    repository: Option<Arc<dyn WorkflowRepository>>,
}

impl fmt::Debug for StepwiseServiceProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StepwiseServiceProvider")
            .field("overrides", &self.overrides)
            .field("repository", &self.repository.is_some())
            .finish()
    }
}

impl StepwiseServiceProvider {
    /// A provider that reads its settings from the environment.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register the console's routes and assets, or register nothing when `enabled` is false.
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.overrides.enabled = Some(enabled);
        self
    }

    /// Serve the console under `path`, such as `/ops/workflows`.
    #[must_use]
    pub fn path(mut self, path: impl Into<String>) -> Self {
        self.overrides.path = Some(path.into());
        self
    }

    /// Refuse every mutation, so the console only reads.
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.overrides.read_only = Some(read_only);
        self
    }

    /// Return this many runs when a listing names no limit.
    #[must_use]
    pub fn default_limit(mut self, limit: usize) -> Self {
        self.overrides.default_limit = Some(limit);
        self
    }

    /// Let a listing ask for at most this many runs.
    #[must_use]
    pub fn max_limit(mut self, limit: usize) -> Self {
        self.overrides.max_limit = Some(limit);
        self
    }

    /// Sample this many runs of each status when counting them.
    #[must_use]
    pub fn stats_limit(mut self, limit: usize) -> Self {
        self.overrides.stats_limit = Some(limit);
        self
    }

    /// Let a request through only when `gate` allows it.
    ///
    /// Without a gate, only a local or testing application allows the console at all.
    #[must_use]
    pub fn authorize<F>(mut self, gate: F) -> Self
    where
        F: Fn(&Request) -> bool + Send + Sync + 'static,
    {
        self.overrides.authorize = Some(Arc::new(move |request: &Request| {
            let allowed = gate(request);

            Box::pin(async move { allowed })
        }));
        self
    }

    /// Let a request through only when `gate` allows it, awaiting the answer.
    #[must_use]
    pub fn authorize_async<G>(mut self, gate: G) -> Self
    where
        G: AccessGate,
    {
        self.overrides.authorize = Some(gate_fn(Arc::new(gate)));
        self
    }

    /// Let a request retry, cancel, or resume a run only when `gate` allows it.
    #[must_use]
    pub fn authorize_mutations<F>(mut self, gate: F) -> Self
    where
        F: Fn(&Request) -> bool + Send + Sync + 'static,
    {
        self.overrides.authorize_mutations = Some(Arc::new(move |request: &Request| {
            let allowed = gate(request);

            Box::pin(async move { allowed })
        }));
        self
    }

    /// Let a request change a run only when `gate` allows it, awaiting the answer.
    #[must_use]
    pub fn authorize_mutations_async<G>(mut self, gate: G) -> Self
    where
        G: AccessGate,
    {
        self.overrides.authorize_mutations = Some(gate_fn(Arc::new(gate)));
        self
    }

    /// Add the keys the console hides to the ones it hides by default.
    #[must_use]
    pub fn redact_keys<I, S>(mut self, keys: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.overrides
            .redact_keys
            .extend(keys.into_iter().map(Into::into));
        self
    }

    /// Replace what the console hides, rather than adding to it.
    #[must_use]
    pub fn redaction(mut self, config: RedactionConfig) -> Self {
        self.overrides.redaction = Some(config);
        self
    }

    /// Offer `value` when an operator resumes a run that waits for `pattern`.
    ///
    /// The pattern names a token, and `*` matches one whole dotted segment, so
    /// `"expenses.*.decision"` offers the value for `expenses.77.decision` and
    /// `expenses.78.decision` alike. Registering the same pattern twice replaces the first value.
    ///
    /// ```
    /// use laravel_stepwise::StepwiseServiceProvider;
    /// use serde_json::json;
    ///
    /// let provider = StepwiseServiceProvider::new().resume_template(
    ///     "expenses.*.decision",
    ///     json!({ "approved": true, "reviewer": "ops@acme.io" }),
    /// );
    /// # let _ = provider;
    /// ```
    #[must_use]
    pub fn resume_template(mut self, pattern: impl Into<String>, value: serde_json::Value) -> Self {
        self.overrides.resume_templates.push(ResumeTemplate {
            pattern: pattern.into(),
            value,
        });
        self
    }

    /// Read and change runs through `repository`, such as a store of the test's own.
    #[must_use]
    pub fn with_repository(mut self, repository: Arc<dyn WorkflowRepository>) -> Self {
        self.repository = Some(repository);
        self
    }
}

/// Turns an [`AccessGate`] into the gate the runtime reads.
fn gate_fn<G: AccessGate>(gate: Arc<G>) -> GateFn {
    Arc::new(move |request: &Request| <G as AccessGate>::allows(Arc::clone(&gate), request))
}

impl ServiceProvider for StepwiseServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let mut section = StepwiseConfig::from_env(env);

        section.merge_overrides(&self.overrides);
        config.set(section);
    }

    fn register(&self, app: &mut Registrar) {
        let config = Arc::new(app.config().section::<StepwiseConfig>().clone());

        if !config.enabled {
            return;
        }

        let environment = app.config().app.env.clone();
        let gate = StepwiseGate::new(Arc::clone(&config), environment);
        let redactor = Redactor::new(config.redaction.clone());
        let repository = self
            .repository
            .clone()
            .unwrap_or_else(|| Arc::new(LaravelWorkflowRepository::new()));

        app.instance(StepwiseRuntime::new(
            Arc::clone(&config),
            gate.clone(),
            redactor,
            repository,
        ));
        app.routing().assets("stepwise", laravel::embed!("dist"));

        let path = config.path.clone();

        app.routing().web(move |route| {
            route
                .prefix(&path)
                .middleware(AuthorizeAccess::new(gate.clone()))
                .group(|route| {
                    route.get("/", handlers::index);
                    route.get("/runs/{id}", handlers::index);
                    route.get("/api/meta", handlers::meta);
                    route.get("/api/stats", handlers::stats);
                    route.get("/api/runs", handlers::list_runs);
                    route.get("/api/runs/{id}", handlers::show_run);

                    route
                        .post("/api/runs/{id}/retry", handlers::retry_run)
                        .middleware(AuthorizeMutation::new(gate.clone()));
                    route
                        .post("/api/runs/{id}/cancel", handlers::cancel_run)
                        .middleware(AuthorizeMutation::new(gate.clone()));
                    route
                        .post("/api/runs/{id}/resume", handlers::resume_run)
                        .middleware(AuthorizeMutation::new(gate.clone()));
                    route
                        .post("/api/overdue/recover", handlers::recover_overdue)
                        .middleware(AuthorizeMutation::new(gate.clone()));
                    route
                        .post("/api/prune", handlers::prune_runs)
                        .middleware(AuthorizeMutation::new(gate.clone()));
                });
        });
    }
}

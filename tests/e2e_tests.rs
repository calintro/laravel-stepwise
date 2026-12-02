//! Stepwise's integration surface beyond the default console: custom paths, async gates, custom
//! redaction keys, purged runs, environment configuration, and an injected repository.

use std::collections::HashSet;
use std::sync::Arc;

use futures_util::future::BoxFuture;
use laravel::Application;
use laravel::http::Request;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::workflow::store::RunRecord;
use laravel::workflow::{Run, RunId, workflow};
use laravel_stepwise::{
    AccessGate, CancelOutcome, ListedRun, ResumeOutcome, RetryOutcome, RunDetails, RunFilter,
    StepwiseServiceProvider, WorkflowRepository, WorkflowStats,
};
use serde_json::{Value, json};

/// A run that completes, so the console can list and show it.
#[derive(laravel::queue::Queueable)]
struct CompletedRun {
    tenant: String,
}

#[workflow(name = "e2e.CompletedRun")]
impl CompletedRun {
    async fn handle(self, run: &Run) -> laravel::Result<Value> {
        run.step("finish", async { Ok::<_, laravel::Error>(true) })
            .await?;

        Ok(json!({ "status": "done" }))
    }
}

/// A run that waits for a decision, so the console can resume it.
#[derive(laravel::queue::Queueable)]
struct AwaitingDecision {
    order_id: i64,
}

#[workflow(name = "e2e.AwaitingDecision")]
impl AwaitingDecision {
    async fn handle(self, run: &Run) -> laravel::Result<Value> {
        let decision: Value = run
            .wait_for(format!("orders.{}.decision", self.order_id))
            .await?;

        Ok(decision)
    }
}

/// A run with values under both a custom redaction key and a default one.
#[derive(laravel::queue::Queueable)]
struct LedgerRun {
    tenant: String,
    iban: String,
    tax_id: String,
    password: String,
}

#[workflow(name = "e2e.LedgerRun")]
impl LedgerRun {
    async fn handle(self, run: &Run) -> laravel::Result<Value> {
        let iban = self.iban.clone();
        let tax_id = self.tax_id.clone();

        run.step("file_return", async move {
            Ok::<_, laravel::Error>(json!({
                "iban": iban,
                "tax_id": tax_id,
                "password": "hunter2",
            }))
        })
        .await?;

        Ok(json!({
            "iban": self.iban,
            "tax_id": self.tax_id,
            "password": self.password,
        }))
    }
}

/// A run that fails, so a purged failed run can be inspected.
#[derive(laravel::queue::Queueable)]
struct PurgedFailure {
    tenant: String,
}

#[workflow(name = "e2e.PurgedFailure")]
impl PurgedFailure {
    async fn handle(self, run: &Run) -> laravel::Result<()> {
        run.step("settle", async {
            Ok::<_, laravel::Error>(json!({ "settled": true }))
        })
        .await?;

        Err(laravel::Error::msg("the bank rejected the statement"))
    }
}

/// A run that completes, so a purged completed run can be inspected.
#[derive(laravel::queue::Queueable)]
struct PurgedSuccess {
    tenant: String,
}

#[workflow(name = "e2e.PurgedSuccess")]
impl PurgedSuccess {
    async fn handle(self, run: &Run) -> laravel::Result<Value> {
        run.step("archive", async { Ok::<_, laravel::Error>(true) })
            .await?;

        Ok(json!({ "archived": true }))
    }
}

/// The application a test sends requests to.
fn app(provider: StepwiseServiceProvider) -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(provider);
        })
        .create()
}

/// The application a test sends requests to, in `environment`.
fn app_with_env(provider: StepwiseServiceProvider, environment: &str) -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("APP_ENV", environment)
        .with_providers(|providers| {
            providers.add(provider);
        })
        .create()
}

/// Starts a completed run, and returns its ID.
async fn completed(app: &Application, tenant: &str) -> String {
    app.scope(async || {
        CompletedRun {
            tenant: tenant.to_owned(),
        }
        .start()
        .attribute("tenant", tenant)
        .await
    })
    .await
    .expect("the run starts")
    .to_string()
}

/// Starts a run that waits for a decision, and returns its ID and token.
async fn waiting(app: &Application, order_id: i64) -> (String, String) {
    let flow = AwaitingDecision { order_id };
    let token = format!("orders.{order_id}.decision");
    let id = app
        .scope(async || flow.start().attribute("tenant", "acme").await)
        .await
        .expect("the run starts");

    (id.to_string(), token)
}

#[tokio::test]
async fn serves_under_a_custom_path() {
    let app = app(StepwiseServiceProvider::new().path("/ops/workflows"));
    let id = completed(&app, "acme").await;

    let page = app.get("/ops/workflows").await;
    page.assert_ok()
        .assert_see("window.__STEPWISE__")
        .assert_see("/vendor/stepwise/app.js")
        .assert_see(r#""basePath":"/ops/workflows""#)
        .assert_see(r#""apiBase":"/ops/workflows/api""#);

    app.get(format!("/ops/workflows/runs/{id}"))
        .await
        .assert_ok()
        .assert_see("window.__STEPWISE__");

    let meta = app.get("/ops/workflows/api/meta").await;
    meta.assert_ok();
    let body = meta.json();
    assert_eq!(body["base_path"], json!("/ops/workflows"));
    assert_eq!(body["api_base"], json!("/ops/workflows/api"));

    let runs = app.get("/ops/workflows/api/runs").await;
    runs.assert_ok();
    assert_eq!(runs.json()["runs"].as_array().expect("runs").len(), 1);

    app.get("/workflows").await.assert_not_found();
    app.get("/workflows/api/runs").await.assert_not_found();
    app.get("/workflows/api/meta").await.assert_not_found();
    app.get("/vendor/stepwise/app.js").await.assert_ok();
}

/// A gate that allows a request when it carries `header: value`.
struct HeaderGate {
    header: &'static str,
    value: &'static str,
}

impl AccessGate for HeaderGate {
    fn allows<'a>(self: Arc<Self>, request: &'a Request) -> BoxFuture<'a, bool> {
        let allowed = request.header(self.header) == Some(self.value);

        Box::pin(async move { allowed })
    }
}

#[tokio::test]
async fn async_gates_guard_reads_and_mutations() {
    let provider = StepwiseServiceProvider::new()
        .authorize_async(HeaderGate {
            header: "x-ops-read",
            value: "allow",
        })
        .authorize_mutations_async(HeaderGate {
            header: "x-ops-write",
            value: "allow",
        });
    let app = app_with_env(provider, "production");
    let (id, token) = waiting(&app, 501).await;

    app.get("/workflows").await.assert_forbidden();
    app.get("/workflows/api/runs").await.assert_forbidden();

    app.get("/workflows")
        .header("x-ops-read", "allow")
        .await
        .assert_ok()
        .assert_see("window.__STEPWISE__");
    app.get("/workflows/api/runs")
        .header("x-ops-read", "allow")
        .await
        .assert_ok();

    let read_only_key = app
        .post(format!("/workflows/api/runs/{id}/resume"))
        .header("x-ops-read", "allow")
        .json(json!({ "token": token, "value": { "approved": true } }))
        .await;
    read_only_key.assert_forbidden();
    assert_eq!(read_only_key.json()["code"], json!("forbidden"));

    let both_keys = app
        .post(format!("/workflows/api/runs/{id}/resume"))
        .header("x-ops-read", "allow")
        .header("x-ops-write", "allow")
        .json(json!({ "token": token, "value": { "approved": true } }))
        .await;
    both_keys.assert_ok();
    assert_eq!(both_keys.json()["action"], json!("resume"));

    let shown = app
        .get(format!("/workflows/api/runs/{id}"))
        .header("x-ops-read", "allow")
        .await;
    shown.assert_ok();
    assert_eq!(shown.json()["status"], json!("completed"));
}

#[tokio::test]
async fn custom_redaction_keys_add_to_the_defaults() {
    let app = app(StepwiseServiceProvider::new().redact_keys(["iban", "tax_id"]));

    let iban = "DE89370400440532013000";
    let id = app
        .scope(async || {
            LedgerRun {
                tenant: "acme".to_owned(),
                iban: iban.to_owned(),
                tax_id: "DE-12-345-678".to_owned(),
                password: "hunter2".to_owned(),
            }
            .start()
            .attribute("tenant", "acme")
            .attribute("iban", iban)
            .await
        })
        .await
        .expect("the run starts")
        .to_string();

    let shown = app.get(format!("/workflows/api/runs/{id}")).await;
    shown.assert_ok();
    let text = shown.text();
    assert!(!text.contains(iban), "a custom key leaked a value");
    assert!(
        !text.contains("DE-12-345-678"),
        "a custom key leaked a value"
    );
    assert!(!text.contains("hunter2"), "a default key leaked a value");

    let body = shown.json();
    assert_eq!(body["input"]["tenant"], json!("acme"));
    assert_eq!(body["input"]["iban"], json!("[REDACTED]"));
    assert_eq!(body["input"]["tax_id"], json!("[REDACTED]"));
    assert_eq!(body["input"]["password"], json!("[REDACTED]"));

    assert_eq!(body["output"]["iban"], json!("[REDACTED]"));
    assert_eq!(body["output"]["tax_id"], json!("[REDACTED]"));
    assert_eq!(body["output"]["password"], json!("[REDACTED]"));

    assert_eq!(body["attributes"]["tenant"], json!("acme"));
    assert_eq!(body["attributes"]["iban"], json!("[REDACTED]"));

    let entries = body["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["output"]["iban"], json!("[REDACTED]"));
    assert_eq!(entries[0]["output"]["tax_id"], json!("[REDACTED]"));
    assert_eq!(entries[0]["output"]["password"], json!("[REDACTED]"));
}

#[tokio::test]
async fn purged_runs_lose_their_data_and_cannot_be_retried() {
    let app = app(StepwiseServiceProvider::new());

    let failed = app
        .scope(async || {
            PurgedFailure {
                tenant: "acme".to_owned(),
            }
            .start()
            .attribute("tenant", "acme")
            .purge_when_finished()
            .await
        })
        .await
        .expect("the run starts")
        .to_string();

    let shown = app.get(format!("/workflows/api/runs/{failed}")).await;
    shown.assert_ok();
    let body = shown.json();
    assert_eq!(body["status"], json!("failed"));
    assert_eq!(body["purged"], json!(true));
    assert_eq!(body["input"], Value::Null);
    assert_eq!(body["context"], json!({}));
    assert_eq!(body["output"], Value::Null);
    assert_eq!(body["error"], Value::Null);
    assert_eq!(body["attributes"]["tenant"], json!("acme"));
    for entry in body["entries"].as_array().expect("entries") {
        assert_eq!(entry["output"], Value::Null);
        assert_eq!(entry["error"], Value::Null);
    }

    let retried = app
        .post(format!("/workflows/api/runs/{failed}/retry"))
        .await;
    retried.assert_conflict();
    assert_eq!(retried.json()["code"], json!("not_retryable"));

    let done = app
        .scope(async || {
            PurgedSuccess {
                tenant: "globex".to_owned(),
            }
            .start()
            .attribute("tenant", "globex")
            .purge_when_finished()
            .await
        })
        .await
        .expect("the run starts")
        .to_string();

    let shown = app.get(format!("/workflows/api/runs/{done}")).await;
    shown.assert_ok();
    let body = shown.json();
    assert_eq!(body["status"], json!("completed"));
    assert_eq!(body["purged"], json!(true));
    assert_eq!(body["input"], Value::Null);
    assert_eq!(body["output"], Value::Null);
    assert_eq!(body["entries"][0]["output"], Value::Null);
}

#[tokio::test]
async fn reads_its_settings_from_the_environment() {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("STEPWISE_PATH", "/ops/runs"),
            ("STEPWISE_READ_ONLY", "true"),
            ("STEPWISE_DEFAULT_LIMIT", "10"),
            ("STEPWISE_MAX_LIMIT", "25"),
        ])
        .with_providers(|providers| {
            providers.add(StepwiseServiceProvider::new());
        })
        .create();
    let (id, token) = waiting(&app, 601).await;

    let meta = app.get("/ops/runs/api/meta").await;
    meta.assert_ok();
    let body = meta.json();
    assert_eq!(body["base_path"], json!("/ops/runs"));
    assert_eq!(body["api_base"], json!("/ops/runs/api"));
    assert_eq!(body["default_limit"], json!(10));
    assert_eq!(body["max_limit"], json!(25));
    assert_eq!(body["read_only"], json!(true));
    assert_eq!(body["can_mutate"], json!(false));

    let runs = app.get("/ops/runs/api/runs").await;
    runs.assert_ok();
    assert_eq!(runs.json()["limit"], json!(10));

    app.get("/workflows").await.assert_not_found();
    app.get("/workflows/api/runs").await.assert_not_found();

    let cancelled = app
        .post(format!("/ops/runs/api/runs/{id}/cancel"))
        .json(json!({ "reason": "manual stop" }))
        .await;
    cancelled.assert_forbidden();
    assert_eq!(cancelled.json()["code"], json!("read_only"));

    let resumed = app
        .post(format!("/ops/runs/api/runs/{id}/resume"))
        .json(json!({ "token": token, "value": { "approved": true } }))
        .await;
    resumed.assert_forbidden();
    assert_eq!(resumed.json()["code"], json!("read_only"));
}

/// A repository with no runs, standing in for a store the application keeps elsewhere.
struct EmptyRepository;

impl WorkflowRepository for EmptyRepository {
    fn list(&self, _filter: RunFilter) -> BoxFuture<'_, laravel::Result<Vec<ListedRun>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn overdue_ids(&self) -> BoxFuture<'_, laravel::Result<HashSet<RunId>>> {
        Box::pin(async { Ok(HashSet::new()) })
    }

    fn overdue_runs(&self) -> BoxFuture<'_, laravel::Result<Vec<RunRecord>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn find(&self, _id: RunId) -> BoxFuture<'_, laravel::Result<Option<RunDetails>>> {
        Box::pin(async { Ok(None) })
    }

    fn stats(&self, limit_per_status: usize) -> BoxFuture<'_, laravel::Result<WorkflowStats>> {
        Box::pin(async move {
            Ok(WorkflowStats {
                sampled_limit_per_status: limit_per_status.max(1),
                ..WorkflowStats::default()
            })
        })
    }

    fn retry(&self, _id: RunId) -> BoxFuture<'_, laravel::Result<RetryOutcome>> {
        Box::pin(async { Ok(RetryOutcome::NotFound) })
    }

    fn cancel(
        &self,
        _id: RunId,
        _reason: Option<String>,
    ) -> BoxFuture<'_, laravel::Result<CancelOutcome>> {
        Box::pin(async { Ok(CancelOutcome::NotFound) })
    }

    fn resume(
        &self,
        _id: RunId,
        _token: String,
        _value: Value,
    ) -> BoxFuture<'_, laravel::Result<ResumeOutcome>> {
        Box::pin(async { Ok(ResumeOutcome::NotFound) })
    }

    fn recover_overdue(&self) -> BoxFuture<'_, laravel::Result<usize>> {
        Box::pin(async { Ok(0) })
    }

    fn prune(&self, _before: Timestamp) -> BoxFuture<'_, laravel::Result<u64>> {
        Box::pin(async { Ok(0) })
    }
}

#[tokio::test]
async fn an_injected_repository_replaces_the_workflow_store() {
    let app = app(StepwiseServiceProvider::new().with_repository(Arc::new(EmptyRepository)));

    // The application's own store still has a run; the console must not see it.
    completed(&app, "acme").await;

    let runs = app.get("/workflows/api/runs").await;
    runs.assert_ok();
    let body = runs.json();
    assert_eq!(body["runs"], json!([]));
    assert_eq!(body["workflows"], json!([]));
    assert_eq!(body["limit"], json!(50));
    assert_eq!(body["has_more"], json!(false));

    let stats = app.get("/workflows/api/stats").await;
    stats.assert_ok();
    assert_eq!(stats.json()["total"], json!(0));

    app.get("/workflows/api/runs/0198c3a0-7d6e-7c41-9a55-2f1f6f2f7a10")
        .await
        .assert_not_found();
}

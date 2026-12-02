//! The console's API, end to end, against a real workflow store.

use std::sync::atomic::{AtomicBool, Ordering};

use laravel::Application;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use laravel::workflow::{Run, workflow};
use laravel_stepwise::StepwiseServiceProvider;
use serde_json::{Value, json};

/// A run that completes, so the console can list and show it.
#[derive(laravel::queue::Queueable)]
struct CompletedRun {
    tenant: String,
    env: String,
}

#[workflow(name = "CompletedRun")]
impl CompletedRun {
    async fn handle(self, run: &Run) -> laravel::Result<Value> {
        run.step("finish", async { Ok::<_, laravel::Error>(true) })
            .await?;

        Ok(json!({ "status": "done" }))
    }
}

/// A run whose advance fails, with a secret in the error.
#[derive(laravel::queue::Queueable)]
struct FailingRun {
    tenant: String,
}

#[workflow(name = "FailingRun")]
impl FailingRun {
    async fn handle(self, _run: &Run) -> laravel::Result<()> {
        Err(laravel::Error::msg(
            "card declined: password=hunter2, api_key=sk-live-123",
        ))
    }
}

/// A run that fails on its first advance and completes on the next, as a retry does.
#[derive(laravel::queue::Queueable)]
struct RetryableRun {
    tenant: String,
}

/// Whether `RetryableRun` has already used up its failing advance.
static RETRYABLE_FAILED: AtomicBool = AtomicBool::new(false);

#[workflow(name = "RetryableRun")]
impl RetryableRun {
    async fn handle(self, run: &Run) -> laravel::Result<Value> {
        if !RETRYABLE_FAILED.swap(true, Ordering::SeqCst) {
            return Err(laravel::Error::msg("transient checkout failure"));
        }

        run.step("charge", async { Ok::<_, laravel::Error>(7) })
            .await?;

        Ok(json!({ "charged": 7 }))
    }
}

/// A run that waits for a decision, so the console can cancel or resume it.
#[derive(laravel::queue::Queueable)]
struct ApprovalFlow {
    order_id: i64,
    tenant: String,
}

#[workflow(name = "ApprovalFlow")]
impl ApprovalFlow {
    async fn handle(self, run: &Run) -> laravel::Result<Value> {
        let decision: Value = run
            .wait_for(format!("orders.{}.decision", self.order_id))
            .await?;

        Ok(decision)
    }
}

impl ApprovalFlow {
    fn token(&self) -> String {
        format!("orders.{}.decision", self.order_id)
    }
}

/// A run that sleeps, so the console can show it as overdue once its time passes.
#[derive(laravel::queue::Queueable)]
struct SleepingRun {
    tenant: String,
}

#[workflow(name = "SleepingRun")]
impl SleepingRun {
    async fn handle(self, run: &Run) -> laravel::Result<()> {
        run.sleep(1.hours()).await
    }
}

/// A run with secrets in its input, its step's output, its own output, and its attributes.
#[derive(laravel::queue::Queueable)]
struct SensitiveRun {
    tenant: String,
    password: String,
    api_key: String,
    token: String,
}

#[workflow(name = "SensitiveRun")]
impl SensitiveRun {
    async fn handle(self, run: &Run) -> laravel::Result<Value> {
        run.step("charge", async {
            Ok::<_, laravel::Error>(json!({ "api_key": "sk-live-step", "ok": true }))
        })
        .await?;

        Ok(json!({ "password": "hunter2", "status": "done" }))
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

/// The application the console runs in when nothing else is asked for.
fn console() -> Application {
    app(StepwiseServiceProvider::new())
}

/// Starts a completed run, and returns its ID.
async fn completed(app: &Application, tenant: &str, env: &str) -> String {
    app.scope(async || {
        CompletedRun {
            tenant: tenant.to_owned(),
            env: env.to_owned(),
        }
        .start()
        .attribute("tenant", tenant)
        .attribute("env", env)
        .await
    })
    .await
    .expect("the run starts")
    .to_string()
}

/// Starts a run that fails, and returns its ID.
async fn failing(app: &Application, tenant: &str) -> String {
    app.scope(async || {
        FailingRun {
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

/// Starts a run that waits for a decision, and returns its ID.
async fn waiting(app: &Application, order_id: i64) -> (String, String) {
    let flow = ApprovalFlow {
        order_id,
        tenant: "acme".to_owned(),
    };
    let token = flow.token();
    let id = app
        .scope(async || flow.start().attribute("tenant", "acme").await)
        .await
        .expect("the run starts");

    (id.to_string(), token)
}

/// Starts a run that sleeps for an hour, and returns its ID.
async fn sleeping(app: &Application, tenant: &str) -> String {
    app.scope(async || {
        SleepingRun {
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

#[tokio::test]
async fn serves_the_ui_shell_and_the_embedded_assets() {
    let app = console();
    let (id, _token) = waiting(&app, 1).await;

    let page = app.get("/workflows").await;
    page.assert_ok()
        .assert_see("window.__STEPWISE__")
        .assert_see("/vendor/stepwise/app.js")
        .assert_see("/vendor/stepwise/style.css")
        .assert_see(r#"<meta name="csrf-token""#)
        .assert_see(r#""basePath":"/workflows""#)
        .assert_see(r#""apiBase":"/workflows/api""#);

    app.get(format!("/workflows/runs/{id}"))
        .await
        .assert_ok()
        .assert_see("window.__STEPWISE__");

    app.get("/vendor/stepwise/app.js")
        .await
        .assert_ok()
        .assert_see("stepwise-root");

    let css = app.get("/vendor/stepwise/style.css").await;
    css.assert_ok()
        .assert_see("Plus Jakarta Sans")
        .assert_see("Commit Mono")
        .assert_see("/vendor/stepwise/assets/");

    // Verify at least one embedded .woff2 font referenced by style.css is served cleanly.
    let css_text = css.text();
    let font_start = css_text
        .find("/vendor/stepwise/assets/")
        .expect("embedded font URL in stylesheet");
    let font_end = css_text[font_start..]
        .find(')')
        .expect("closing parenthesis of font url()");
    let font_url = css_text[font_start..font_start + font_end].trim_matches(['"', '\'']);
    let font_res = app.get(font_url).await;
    font_res
        .assert_ok()
        .assert_header_contains("content-type", "woff2");
    let font_len: usize = font_res
        .header("content-length")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    assert!(font_len > 1_000, "expected non-empty embedded woff2 font");
}

#[tokio::test]
async fn denies_production_without_a_gate() {
    let app = app_with_env(StepwiseServiceProvider::new(), "production");

    app.get("/workflows").await.assert_forbidden();
    app.get("/workflows/api/runs").await.assert_forbidden();
    app.get("/workflows/api/stats").await.assert_forbidden();
    app.get("/workflows/api/meta").await.assert_forbidden();

    app.post("/workflows/api/runs/0198c3a0-7d6e-7c41-9a55-2f1f6f2f7a10/retry")
        .await
        .assert_forbidden();
}

#[tokio::test]
async fn denies_staging_without_a_gate() {
    let app = app_with_env(StepwiseServiceProvider::new(), "staging");

    app.get("/workflows").await.assert_forbidden();
    app.get("/workflows/api/runs").await.assert_forbidden();
}

#[tokio::test]
async fn allows_production_behind_a_gate() {
    let app = app_with_env(
        StepwiseServiceProvider::new()
            .authorize(|request| request.header("x-ops-key") == Some("allow")),
        "production",
    );

    app.get("/workflows").await.assert_forbidden();

    app.get("/workflows")
        .header("x-ops-key", "allow")
        .await
        .assert_ok()
        .assert_see("window.__STEPWISE__");

    app.get("/workflows/api/runs")
        .header("x-ops-key", "allow")
        .await
        .assert_ok();

    app.get("/workflows/api/runs")
        .header("x-ops-key", "nope")
        .await
        .assert_forbidden();
}

#[tokio::test]
async fn read_only_refuses_every_mutation() {
    let app = app(StepwiseServiceProvider::new().read_only(true));
    let (waiting_id, token) = waiting(&app, 2).await;

    app.get("/workflows").await.assert_ok();
    app.get("/workflows/api/runs").await.assert_ok();
    app.get("/workflows/api/stats").await.assert_ok();

    let meta = app.get("/workflows/api/meta").await;
    meta.assert_ok();
    let body = meta.json();
    assert_eq!(body["read_only"], json!(true));
    assert_eq!(body["can_mutate"], json!(false));

    let cancelled = app
        .post(format!("/workflows/api/runs/{waiting_id}/cancel"))
        .json(json!({ "reason": "manual stop" }))
        .await;
    cancelled.assert_forbidden();
    assert_eq!(cancelled.json()["code"], json!("read_only"));

    app.post(format!("/workflows/api/runs/{waiting_id}/resume"))
        .json(json!({ "token": token, "value": { "approved": true } }))
        .await
        .assert_forbidden();

    let recovered = app.post("/workflows/api/overdue/recover").await;
    recovered.assert_forbidden();
    assert_eq!(recovered.json()["code"], json!("read_only"));

    let pruned = app
        .post("/workflows/api/prune")
        .json(json!({ "hours": 24 }))
        .await;
    pruned.assert_forbidden();
    assert_eq!(pruned.json()["code"], json!("read_only"));
}

#[tokio::test]
async fn a_mutation_gate_guards_the_post_routes() {
    let app = app(StepwiseServiceProvider::new()
        .authorize_mutations(|request| request.header("x-mutate") == Some("allow")));
    let (waiting_id, token) = waiting(&app, 3).await;

    app.get("/workflows/api/runs").await.assert_ok();

    let denied = app
        .post(format!("/workflows/api/runs/{waiting_id}/resume"))
        .json(json!({ "token": token, "value": { "approved": true } }))
        .await;
    denied.assert_forbidden();
    assert_eq!(denied.json()["code"], json!("forbidden"));

    app.post(format!("/workflows/api/runs/{waiting_id}/resume"))
        .header("x-mutate", "allow")
        .json(json!({ "token": token, "value": { "approved": true } }))
        .await
        .assert_ok();
}

#[tokio::test]
async fn registers_nothing_when_disabled() {
    let app = app(StepwiseServiceProvider::new().enabled(false));

    app.get("/workflows").await.assert_not_found();
    app.get("/workflows/api/runs").await.assert_not_found();
    app.get("/vendor/stepwise/app.js").await.assert_not_found();
}

#[tokio::test]
async fn lists_filters_and_counts_runs() {
    let app = console();

    completed(&app, "acme", "prod").await;
    completed(&app, "globex", "prod").await;
    failing(&app, "acme").await;
    waiting(&app, 4).await;

    app.scope(async || {
        SleepingRun {
            tenant: "acme".to_owned(),
        }
        .start()
        .attribute("tenant", "acme")
        .await
    })
    .await
    .expect("the run starts");

    let all = app.get("/workflows/api/runs").await;
    all.assert_ok();
    let body = all.json();
    assert_eq!(body["runs"].as_array().expect("runs").len(), 5);
    assert_eq!(body["limit"], json!(50));
    assert_eq!(body["has_more"], json!(false));
    assert!(body["workflows"].as_array().expect("workflows").len() >= 4);

    let waiting_runs = app.get("/workflows/api/runs?status=waiting").await;
    waiting_runs.assert_ok();
    assert_eq!(
        waiting_runs.json()["runs"].as_array().expect("runs").len(),
        2
    );

    let by_workflow = app.get("/workflows/api/runs?workflow=CompletedRun").await;
    by_workflow.assert_ok();
    assert_eq!(
        by_workflow.json()["runs"].as_array().expect("runs").len(),
        2
    );

    let by_attribute = app
        .get("/workflows/api/runs?attribute=tenant%3Dglobex")
        .await;
    by_attribute.assert_ok();
    assert_eq!(
        by_attribute.json()["runs"].as_array().expect("runs").len(),
        1
    );

    let every_acme = app.get("/workflows/api/runs?attribute=tenant%3Dacme").await;
    every_acme.assert_ok();
    assert_eq!(every_acme.json()["runs"].as_array().expect("runs").len(), 4);

    let limited = app.get("/workflows/api/runs?limit=2").await;
    limited.assert_ok();
    assert_eq!(limited.json()["runs"].as_array().expect("runs").len(), 2);
    assert_eq!(limited.json()["limit"], json!(2));
    assert_eq!(limited.json()["has_more"], json!(true));

    let clamped = app.get("/workflows/api/runs?limit=100000").await;
    clamped.assert_ok();
    assert_eq!(clamped.json()["limit"], json!(200));

    let invalid_status = app.get("/workflows/api/runs?status=nope").await;
    invalid_status.assert_status(400);
    assert_eq!(invalid_status.json()["code"], json!("invalid_query"));

    let invalid_attribute = app.get("/workflows/api/runs?attribute=nope").await;
    invalid_attribute.assert_status(400);
    assert_eq!(invalid_attribute.json()["code"], json!("invalid_query"));

    let invalid_limit = app.get("/workflows/api/runs?limit=abc").await;
    invalid_limit.assert_status(400);

    app.travel(2.hours());

    let overdue = app.get("/workflows/api/runs?overdue=true").await;
    overdue.assert_ok();
    let body = overdue.json();
    let runs = body["runs"].as_array().expect("runs");
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0]["is_overdue"], json!(true));
    assert_eq!(runs[0]["workflow"], json!("SleepingRun"));

    let overdue_waiting = app
        .get("/workflows/api/runs?overdue=true&status=waiting")
        .await;
    overdue_waiting.assert_ok();
    assert_eq!(
        overdue_waiting.json()["runs"]
            .as_array()
            .expect("runs")
            .len(),
        1
    );

    let stats = app.get("/workflows/api/stats").await;
    stats.assert_ok();
    let body = stats.json();
    assert_eq!(body["pending"], json!(0));
    assert_eq!(body["running"], json!(0));
    assert_eq!(body["waiting"], json!(2));
    assert_eq!(body["completed"], json!(2));
    assert_eq!(body["failed"], json!(1));
    assert_eq!(body["cancelled"], json!(0));
    assert_eq!(body["overdue"], json!(1));
    assert_eq!(body["total"], json!(5));
    assert_eq!(body["truncated"], json!(false));
    assert_eq!(body["sampled_limit_per_status"], json!(1000));

    let meta = app.get("/workflows/api/meta").await;
    meta.assert_ok();
    let body = meta.json();
    assert_eq!(body["base_path"], json!("/workflows"));
    assert_eq!(body["api_base"], json!("/workflows/api"));
    assert_eq!(body["environment"], json!("testing"));
    assert_eq!(body["read_only"], json!(false));
    assert_eq!(body["can_mutate"], json!(true));
    assert_eq!(body["default_limit"], json!(50));
    assert_eq!(body["max_limit"], json!(200));
}

#[tokio::test]
async fn shows_a_run_and_hides_its_secrets() {
    let app = console();

    let sensitive_id = app
        .scope(async || {
            SensitiveRun {
                tenant: "acme".to_owned(),
                password: "hunter2".to_owned(),
                api_key: "sk-live-input".to_owned(),
                token: "tok-123".to_owned(),
            }
            .start()
            .attribute("tenant", "acme")
            .attribute("api_key", "sk-live-attribute")
            .await
        })
        .await
        .expect("the run starts")
        .to_string();

    let shown = app.get(format!("/workflows/api/runs/{sensitive_id}")).await;
    shown.assert_ok();
    let body = shown.json();
    let text = shown.text();
    assert!(!text.contains("hunter2"), "the output leaked a password");
    assert!(!text.contains("sk-live"), "a key leaked");

    assert_eq!(body["workflow"], json!("SensitiveRun"));
    assert_eq!(body["status"], json!("completed"));
    assert_eq!(body["attributes"]["tenant"], json!("acme"));
    assert_eq!(body["attributes"]["api_key"], json!("[REDACTED]"));
    assert_eq!(body["input"]["tenant"], json!("acme"));
    assert_eq!(body["input"]["password"], json!("[REDACTED]"));
    assert_eq!(body["input"]["api_key"], json!("[REDACTED]"));
    assert_eq!(body["input"]["token"], json!("[REDACTED]"));
    assert_eq!(body["output"]["status"], json!("done"));
    assert_eq!(body["output"]["password"], json!("[REDACTED]"));

    let entries = body["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["index"], json!(0));
    assert_eq!(entries[0]["kind"], json!("step"));
    assert_eq!(entries[0]["name"], json!("charge"));
    assert_eq!(entries[0]["status"], json!("completed"));
    assert_eq!(entries[0]["output"]["ok"], json!(true));
    assert_eq!(entries[0]["output"]["api_key"], json!("[REDACTED]"));
    assert!(entries[0]["duration_ms"].is_number());
    assert_eq!(body["waiting_tokens"], json!([]));
    assert_eq!(body["purged"], json!(false));

    let failed = failing(&app, "acme").await;
    let shown = app.get(format!("/workflows/api/runs/{failed}")).await;
    shown.assert_ok();
    let body = shown.json();
    assert_eq!(body["status"], json!("failed"));
    assert_eq!(
        body["error"],
        json!("card declined: password=[REDACTED], api_key=[REDACTED]")
    );

    let (waiting_id, token) = waiting(&app, 5).await;
    let shown = app.get(format!("/workflows/api/runs/{waiting_id}")).await;
    shown.assert_ok();
    let body = shown.json();
    assert_eq!(body["status"], json!("waiting"));
    assert_eq!(body["waiting_tokens"], json!([token]));
    assert_eq!(body["is_overdue"], json!(false));
    let entries = body["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["kind"], json!("wait"));
    assert_eq!(entries[0]["token"], json!(token));

    app.get("/workflows/api/runs/not-an-id")
        .await
        .assert_status(400);
    app.get("/workflows/api/runs/0198c3a0-7d6e-7c41-9a55-2f1f6f2f7a10")
        .await
        .assert_not_found();
}

#[tokio::test]
async fn retries_a_failed_run() {
    let app = console();
    RETRYABLE_FAILED.store(false, Ordering::SeqCst);

    let id = app
        .scope(async || {
            RetryableRun {
                tenant: "acme".to_owned(),
            }
            .start()
            .attribute("tenant", "acme")
            .await
        })
        .await
        .expect("the run starts")
        .to_string();

    let shown = app.get(format!("/workflows/api/runs/{id}")).await;
    shown.assert_ok();
    assert_eq!(shown.json()["status"], json!("failed"));

    let retried = app.post(format!("/workflows/api/runs/{id}/retry")).await;
    retried.assert_ok();
    let body = retried.json();
    assert_eq!(body["ok"], json!(true));
    assert_eq!(body["action"], json!("retry"));
    assert_eq!(body["id"], json!(id));

    let shown = app.get(format!("/workflows/api/runs/{id}")).await;
    shown.assert_ok();
    let body = shown.json();
    assert_eq!(
        body["status"],
        json!("completed"),
        "the retry ran the workflow again"
    );
    assert_eq!(body["output"]["charged"], json!(7));

    let again = app.post(format!("/workflows/api/runs/{id}/retry")).await;
    again.assert_conflict();
    assert_eq!(again.json()["code"], json!("not_retryable"));

    app.post("/workflows/api/runs/0198c3a0-7d6e-7c41-9a55-2f1f6f2f7a10/retry")
        .await
        .assert_not_found();

    app.post("/workflows/api/runs/not-an-id/retry")
        .await
        .assert_status(400);
}

#[tokio::test]
async fn cancels_a_waiting_run() {
    let app = console();
    let (id, _token) = waiting(&app, 6).await;

    let cancelled = app
        .post(format!("/workflows/api/runs/{id}/cancel"))
        .json(json!({ "reason": "manual stop" }))
        .await;
    cancelled.assert_ok();
    let body = cancelled.json();
    assert_eq!(body["ok"], json!(true));
    assert_eq!(body["action"], json!("cancel"));

    let shown = app.get(format!("/workflows/api/runs/{id}")).await;
    shown.assert_ok();
    let body = shown.json();
    assert_eq!(body["status"], json!("cancelled"));
    assert_eq!(body["error"], json!("manual stop"));

    let again = app
        .post(format!("/workflows/api/runs/{id}/cancel"))
        .json(json!({ "reason": "manual stop" }))
        .await;
    again.assert_conflict();
    assert_eq!(again.json()["code"], json!("already_ended"));

    let (other_id, _token) = waiting(&app, 7).await;
    let malformed = app
        .post(format!("/workflows/api/runs/{other_id}/cancel"))
        .json(json!({ "reason": 42 }))
        .await;
    malformed.assert_status(400);
    assert_eq!(malformed.json()["code"], json!("invalid_body"));

    app.post(format!("/workflows/api/runs/{other_id}/cancel"))
        .await
        .assert_ok();
}

#[tokio::test]
async fn resumes_a_waiting_run() {
    let app = console();
    let (id, token) = waiting(&app, 8).await;

    let wrong_token = app
        .post(format!("/workflows/api/runs/{id}/resume"))
        .json(json!({ "token": "orders.999.decision", "value": { "approved": true } }))
        .await;
    wrong_token.assert_conflict();
    assert_eq!(wrong_token.json()["code"], json!("token_not_owned"));

    let empty_token = app
        .post(format!("/workflows/api/runs/{id}/resume"))
        .json(json!({ "token": "  ", "value": { "approved": true } }))
        .await;
    empty_token.assert_unprocessable();
    assert_eq!(empty_token.json()["code"], json!("invalid_token"));

    let missing_body = app.post(format!("/workflows/api/runs/{id}/resume")).await;
    missing_body.assert_status(400);

    let resumed = app
        .post(format!("/workflows/api/runs/{id}/resume"))
        .json(json!({ "token": token, "value": { "approved": true } }))
        .await;
    resumed.assert_ok();
    let body = resumed.json();
    assert_eq!(body["ok"], json!(true));
    assert_eq!(body["action"], json!("resume"));

    let shown = app.get(format!("/workflows/api/runs/{id}")).await;
    shown.assert_ok();
    let body = shown.json();
    assert_eq!(body["status"], json!("completed"));
    assert_eq!(body["output"]["approved"], json!(true));

    let again = app
        .post(format!("/workflows/api/runs/{id}/resume"))
        .json(json!({ "token": token, "value": { "approved": false } }))
        .await;
    again.assert_conflict();
    assert_eq!(again.json()["code"], json!("already_ended"));

    app.post("/workflows/api/runs/0198c3a0-7d6e-7c41-9a55-2f1f6f2f7a10/resume")
        .json(json!({ "token": "orders.1.decision", "value": {} }))
        .await
        .assert_not_found();
}

#[tokio::test]
async fn offers_resume_templates_to_the_page_and_the_api() {
    let app = app(StepwiseServiceProvider::new().resume_template(
        "expenses.*.decision",
        json!({ "approved": true, "reviewer": "ops@acme.io" }),
    ));

    let page = app.get("/workflows").await;
    page.assert_ok().assert_see(
        r#""resumeTemplates":[{"pattern":"expenses.*.decision","value":{"approved":true,"reviewer":"ops@acme.io"}}]"#,
    );

    let meta = app.get("/workflows/api/meta").await;
    meta.assert_ok();
    assert_eq!(
        meta.json()["resume_templates"],
        json!([{
            "pattern": "expenses.*.decision",
            "value": { "approved": true, "reviewer": "ops@acme.io" },
        }])
    );

    let plain = console();
    assert_eq!(
        plain.get("/workflows/api/meta").await.json()["resume_templates"],
        json!([])
    );
}

#[tokio::test]
async fn wakes_the_overdue_runs() {
    let app = console();
    let id = sleeping(&app, "acme").await;

    app.travel(2.hours());

    let stats = app.get("/workflows/api/stats").await;
    stats.assert_ok();
    assert_eq!(stats.json()["overdue"], json!(1));

    let recovered = app.post("/workflows/api/overdue/recover").await;
    recovered.assert_ok();
    let body = recovered.json();
    assert_eq!(body["ok"], json!(true));
    assert_eq!(body["action"], json!("recover"));
    assert_eq!(body["woken"], json!(1));
    assert_eq!(body["message"], json!("1 workflow run woken."));

    let shown = app.get(format!("/workflows/api/runs/{id}")).await;
    shown.assert_ok();
    assert_eq!(
        shown.json()["status"],
        json!("completed"),
        "the wake-up advanced the run"
    );

    let stats = app.get("/workflows/api/stats").await;
    stats.assert_ok();
    assert_eq!(stats.json()["overdue"], json!(0));

    // Nothing is overdue now, so a second wake-up finds nothing to advance.
    let again = app.post("/workflows/api/overdue/recover").await;
    again.assert_ok();
    assert_eq!(again.json()["woken"], json!(0));
    assert_eq!(
        again.json()["message"],
        json!("No overdue workflow runs found.")
    );
}

#[tokio::test]
async fn prunes_finished_runs_and_keeps_waiting_ones() {
    let app = console();
    let finished = completed(&app, "acme", "prod").await;
    let (waiting_id, _token) = waiting(&app, 9).await;

    let malformed = app
        .post("/workflows/api/prune")
        .json(json!({ "hours": "lots" }))
        .await;
    malformed.assert_status(400);
    assert_eq!(malformed.json()["code"], json!("invalid_body"));

    let too_young = app
        .post("/workflows/api/prune")
        .json(json!({ "hours": 0 }))
        .await;
    too_young.assert_unprocessable();
    assert_eq!(too_young.json()["code"], json!("invalid_hours"));

    let too_old = app
        .post("/workflows/api/prune")
        .json(json!({ "hours": 100_000 }))
        .await;
    too_old.assert_unprocessable();
    assert_eq!(too_old.json()["code"], json!("invalid_hours"));

    app.travel(25.hours());

    let pruned = app
        .post("/workflows/api/prune")
        .json(json!({ "hours": 24 }))
        .await;
    pruned.assert_ok();
    let body = pruned.json();
    assert_eq!(body["ok"], json!(true));
    assert_eq!(body["action"], json!("prune"));
    assert_eq!(body["deleted"], json!(1));
    assert_eq!(body["hours"], json!(24));
    assert!(body["before"].is_string(), "the cutoff is a timestamp");

    app.get(format!("/workflows/api/runs/{finished}"))
        .await
        .assert_not_found();

    let kept = app.get(format!("/workflows/api/runs/{waiting_id}")).await;
    kept.assert_ok();
    assert_eq!(kept.json()["status"], json!("waiting"));

    // A request without a body keeps the default of 24 hours, and finds nothing left to delete.
    let empty = app.post("/workflows/api/prune").await;
    empty.assert_ok();
    assert_eq!(empty.json()["hours"], json!(24));
    assert_eq!(empty.json()["deleted"], json!(0));
}

/// The application a policy test sends requests to, in `environment`.
fn app_with_env(provider: StepwiseServiceProvider, environment: &str) -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("APP_ENV", environment)
        .with_providers(|providers| {
            providers.add(provider);
        })
        .create()
}

//! A small but realistic Laravel Rust application with Stepwise installed.
//!
//! ```sh
//! cargo run --example demo -- serve
//! ```
//!
//! The demo needs no `.env`, database, Redis, or queue worker: it fills in local, in-memory
//! defaults for anything the environment leaves unset, runs five durable workflows, and seeds a
//! handful of runs so the console has something to show at <http://127.0.0.1:8000/workflows>.
//!
//! `reports.digest` sleeps for a second on a queue connection that can't delay a job, so it turns
//! overdue a moment after boot: pressing **Wake overdue** in the console advances it live.

use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};

use laravel::Application;
use laravel::config::server::Server;
use laravel::crypt::{Cipher, Encrypter};
use laravel::time::ToSpan;
use laravel::workflow::{Run, workflow};
use laravel_stepwise::StepwiseServiceProvider;
use serde_json::{Value, json};

/// The variables the demo supplies when the environment leaves them unset.
///
/// Each entry is a fallback, so a `.env` file or an exported variable still wins.
const DEFAULTS: &[(&str, &str)] = &[
    ("APP_ENV", "local"),
    ("APP_NAME", "Acme Operations"),
    ("WORKFLOW_STORE", "memory"),
    ("QUEUE_CONNECTION", "sync"),
    ("SESSION_DRIVER", "memory"),
    ("CACHE_STORE", "memory"),
];

/// A checkout that completes and returns receipt data, with secrets in its input and output.
///
/// Operators see `api_key` and `card_token` as `[REDACTED]` in the console, both in the run's input
/// and in `capture_payment`'s output, which is what the redaction shield is for.
#[derive(laravel::queue::Queueable)]
struct OrderCheckout {
    order_id: i64,
    tenant: String,
    api_key: String,
    card_token: String,
}

#[workflow(name = "orders.checkout")]
impl OrderCheckout {
    async fn handle(self, run: &Run) -> laravel::Result<Value> {
        let api_key = self.api_key.clone();
        let card_token = self.card_token.clone();

        run.step("validate_cart", async move {
            Ok::<_, laravel::Error>(json!({
                "lines": 3,
                "subtotal_cents": 12_800,
                "currency": "USD",
            }))
        })
        .await?;

        let receipt = run
            .step("capture_payment", async move {
                Ok::<_, laravel::Error>(json!({
                    "captured": true,
                    "amount_cents": 12_800,
                    "card_token": card_token,
                    "api_key": api_key,
                }))
            })
            .await?;

        Ok(receipt)
    }
}

/// An expense that waits for an approver, so operators can resume it from the console.
///
/// The run stays `waiting` on `expenses.<id>.decision` until someone posts a resume value with
/// `{"approved": true, "reviewer": "ops@acme.io"}`.
#[derive(laravel::queue::Queueable)]
struct ExpenseApproval {
    expense_id: i64,
    tenant: String,
    amount_cents: i64,
}

#[workflow(name = "expenses.approve")]
impl ExpenseApproval {
    async fn handle(self, run: &Run) -> laravel::Result<Value> {
        let amount_cents = self.amount_cents;

        run.step("check_budget", async move {
            Ok::<_, laravel::Error>(json!({
                "budget_ok": true,
                "remaining_cents": 480_000 - amount_cents,
            }))
        })
        .await?;

        let decision: Value = run
            .wait_for(format!("expenses.{}.decision", self.expense_id))
            .await?;

        Ok(decision)
    }
}

/// Whether `BillingReconcile` has already used up its failing advance.
static BILLING_FAILED: AtomicBool = AtomicBool::new(false);

/// A reconciliation that fails its first advance with a leaked API key in the error text.
///
/// The console redacts the bearer token inline, so the error reads
/// `Authorization: Bearer [REDACTED]`. Pressing **Retry** runs the workflow again, and this time it
/// completes.
#[derive(laravel::queue::Queueable)]
struct BillingReconcile {
    batch: String,
}

#[workflow(name = "billing.reconcile")]
impl BillingReconcile {
    async fn handle(self, run: &Run) -> laravel::Result<Value> {
        if !BILLING_FAILED.swap(true, Ordering::SeqCst) {
            return Err(laravel::Error::msg(
                "ledger sync rejected the batch: Authorization: Bearer sk_live_demo_999",
            ));
        }

        run.step("match_ledger", async {
            Ok::<_, laravel::Error>(json!({ "matched": 42, "disputed": 0 }))
        })
        .await?;

        Ok(json!({ "reconciled": true, "batch": self.batch }))
    }
}

/// An onboarding that sends its welcome mail, then sleeps, so operators see a wake-at countdown.
#[derive(laravel::queue::Queueable)]
struct UserOnboard {
    user_id: i64,
    email: String,
}

#[workflow(name = "users.onboard")]
impl UserOnboard {
    async fn handle(self, run: &Run) -> laravel::Result<Value> {
        let email = self.email.clone();

        run.step("send_welcome_email", async move {
            Ok::<_, laravel::Error>(json!({ "sent_to": email, "template": "welcome" }))
        })
        .await?;

        run.sleep(2.hours()).await?;

        Ok(json!({ "onboarded": true }))
    }
}

/// A report that prepares its summary, then sleeps a second before it finishes.
///
/// The demo's queue connection runs jobs as they're sent, so it can't delay the wake-up the sleep
/// asks for: the run stays `waiting` and turns overdue a second after boot. Pressing **Wake
/// overdue** in the console advances it, which is what the recovery action is for.
#[derive(laravel::queue::Queueable)]
struct DigestReport {
    period: String,
}

#[workflow(name = "reports.digest")]
impl DigestReport {
    async fn handle(self, run: &Run) -> laravel::Result<Value> {
        let period = self.period.clone();

        run.step("prepare_summary", async move {
            Ok::<_, laravel::Error>(json!({
                "period": period,
                "rows": 1_284,
                "channel": "#ops-daily",
            }))
        })
        .await?;

        run.sleep(1.seconds()).await?;

        Ok(json!({ "sent": true, "period": self.period }))
    }
}

fn main() -> ExitCode {
    let mut envs: Vec<(&str, String)> = DEFAULTS
        .iter()
        .filter(|(key, _)| std::env::var_os(key).is_none())
        .map(|(key, value)| (*key, (*value).to_owned()))
        .collect();

    if std::env::var_os("APP_KEY").is_none() {
        envs.push(("APP_KEY", Encrypter::generate_key(Cipher::Aes256Cbc)));
    }

    Application::configure()
        .with_envs(envs)
        .with_providers(|providers| {
            providers.add(StepwiseServiceProvider::new().resume_template(
                "expenses.*.decision",
                json!({ "approved": true, "reviewer": "ops@acme.io" }),
            ));
        })
        .with_routing(|route, _config| {
            route.routes(|route| {
                route.redirect("/", "/workflows");
            });
        })
        .booted(|app| async move {
            let server = app.config().section::<Server>().clone();

            seed(&server).await
        })
        .run()
}

/// Starts the runs the console opens with, so a fresh demo is never empty.
async fn seed(server: &Server) -> laravel::Result<()> {
    OrderCheckout {
        order_id: 1042,
        tenant: "acme".to_owned(),
        api_key: "sk_live_demo_0001".to_owned(),
        card_token: "tok_visa_4242".to_owned(),
    }
    .start()
    .attribute("tenant", "acme")
    .attribute("tier", "enterprise")
    .attribute("region", "us-east")
    .await?;

    OrderCheckout {
        order_id: 2087,
        tenant: "globex".to_owned(),
        api_key: "sk_live_demo_0002".to_owned(),
        card_token: "tok_mastercard_5100".to_owned(),
    }
    .start()
    .attribute("tenant", "globex")
    .attribute("tier", "growth")
    .attribute("region", "us-west")
    .await?;

    ExpenseApproval {
        expense_id: 77,
        tenant: "acme".to_owned(),
        amount_cents: 42_000,
    }
    .start()
    .attribute("tenant", "acme")
    .attribute("tier", "enterprise")
    .attribute("region", "us-east")
    .await?;

    ExpenseApproval {
        expense_id: 78,
        tenant: "globex".to_owned(),
        amount_cents: 18_500,
    }
    .start()
    .attribute("tenant", "globex")
    .attribute("tier", "growth")
    .attribute("region", "eu-west")
    .await?;

    BillingReconcile {
        batch: "2024-06".to_owned(),
    }
    .start()
    .attribute("tenant", "acme")
    .attribute("tier", "enterprise")
    .attribute("region", "us-east")
    .await?;

    UserOnboard {
        user_id: 9102,
        email: "new.hire@acme.io".to_owned(),
    }
    .start()
    .attribute("tenant", "acme")
    .attribute("tier", "enterprise")
    .attribute("region", "us-east")
    .await?;

    DigestReport {
        period: "2024-06-01".to_owned(),
    }
    .start()
    .attribute("tenant", "acme")
    .attribute("tier", "enterprise")
    .attribute("region", "us-east")
    .await?;

    let host = if server.host.contains(':') {
        format!("[{}]", server.host)
    } else {
        server.host.clone()
    };

    tracing::info!(
        "Stepwise demo ready at http://{host}:{}/workflows — after a second, `reports.digest` \
         turns overdue and **Wake overdue** advances it.",
        server.port
    );

    Ok(())
}

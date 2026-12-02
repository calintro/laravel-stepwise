# Stepwise (`laravel-stepwise`)

**The operational console for Laravel Rust Durable Workflows.**

![Stepwise Console](https://raw.githubusercontent.com/calintro/laravel-stepwise/main/docs/screenshot.png)

> **Compatibility:** Tested against `laravel-rust 0.1.4` (`0.x` beta).

## Why Stepwise?

Laravel Rust ships great workflow CLI commands: `workflow:list`, `workflow:show`, `workflow:retry`,
and `workflow:recover`. They are exactly right for a shell and exactly wrong for the moment an
operator on call needs to see what is stuck, why it failed, and what to do about it.

Stepwise is the drop-in web operational console for that moment. It mounts a UI and a JSON API
beside your application, over the workflow store you already have, with no extra infrastructure:

- **2-step install.** `cargo add laravel-stepwise`, then register `StepwiseServiceProvider::new()`.
  That is the whole integration.
- **Store-agnostic.** Built behind a `WorkflowRepository` boundary over Laravel Rust's official
  `ErasedStore` (`laravel-rust-workflow`). PostgreSQL, SQLite, MySQL, in-memory, and custom stores
  all work, with zero raw SQL against internal tables.
- **Zero frontend requirements in the host app.** A pre-built SPA with self-hosted fonts
  (`Plus Jakarta Sans` and `Commit Mono`) and icons (`Phosphor Icons`), embedded through
  `laravel::embed!("dist")`. It works in API-only applications: no Node, no Vite, no Inertia, no
  MiniJinja.
- **Safe by default.** Fail-closed (`403`) outside `local` and `testing` without an explicit gate,
  an optional `read_only` mode, separate authorization for mutations, and automatic secret
  redaction.

```rust
use laravel::Application;
use laravel_stepwise::StepwiseServiceProvider;

fn main() -> std::process::ExitCode {
    Application::configure()
        .with_providers(|providers| {
            providers.add(StepwiseServiceProvider::new());
        })
        .run()
}
```

Open `/workflows` and the console is there.

## What's Included in v0.1.0

- **Run listing** with a unified live status bar and filters by **status**, **workflow name**,
  **`workflow_attributes`** (repeatable, such as `tenant=acme`), an **overdue** toggle, and a
  **direct Run ID (UUID) jump** from the search bar.
- **Detailed run inspector:** the workflow `input` and `context`, and a chronological timeline of
  steps, sleeps, waits, and inbox entries with attempt counts, timings, step outputs, errors, and
  `[REDACTED]` badges.
- **Safe operational actions**, all gated by `AuthorizeMutation` and disabled in `read_only` mode:
  - **Retry** failed runs (`POST /api/runs/{id}/retry`)
  - **Cancel** active runs with an optional reason (`POST /api/runs/{id}/cancel`)
  - **Manual Resume** for `wait_for` and inbox tokens (`POST /api/runs/{id}/resume`), with
    configurable wildcard **Resume Templates** (`.resume_template("expenses.*.decision", json!({...}))`),
    1-click JSON snippets, and local token history
  - **Wake Overdue Runs** (`POST /api/overdue/recover`)
  - **Prune Finished Runs** (`POST /api/prune` by age in hours)
- **Smooth light and dark themes**, keyboard shortcuts (`r`, `/`, `Escape`), and 100% self-hosted
  assets that work offline.

## Installation

```sh
cargo add laravel-stepwise
```

Register the provider where your application registers other providers:

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(StepwiseServiceProvider::new());
    })
    .run()
```

The console answers on `/workflows` by default. Any `local` or `testing` application can open it
immediately.

## Production Security

Deploying Stepwise to production fails closed: without a gate, every request is refused with
`403`. Pass a gate that decides who may look, and optionally a second gate for mutations.

```rust
use laravel_stepwise::StepwiseServiceProvider;

let provider = StepwiseServiceProvider::new()
    // Who may read the console and its API.
    .authorize(|request| request.header("x-ops-key") == Some("s3cret"))
    // Who may retry, cancel, or resume a run.
    .authorize_mutations(|request| request.header("x-ops-key") == Some("s3cret"))
    // Refuse every mutation, whoever asks.
    .read_only(false);
```

When a decision needs an `await`, such as loading the signed-in user, implement `AccessGate` and
use the async variants:

```rust
use std::sync::Arc;

use futures_util::future::BoxFuture;
use laravel::http::Request;
use laravel::Application;
use laravel_stepwise::{AccessGate, StepwiseServiceProvider};

struct OpsOnly;

impl AccessGate for OpsOnly {
    fn allows<'a>(self: Arc<Self>, request: &'a Request) -> BoxFuture<'a, bool> {
        Box::pin(async move {
            // Look the operator up here.
            request.header("x-ops-key") == Some("s3cret")
        })
    }
}

fn main() -> std::process::ExitCode {
    Application::configure()
        .with_providers(|providers| {
            providers.add(
                StepwiseServiceProvider::new()
                    .authorize_async(OpsOnly)
                    .authorize_mutations_async(OpsOnly),
            );
        })
        .run()
}
```

Mutations are checked twice: the read gate runs on every console route, and the mutation gate runs
on top of it for `POST` routes. `read_only(true)` refuses every mutation before either gate is
consulted.

## Sensitive Data Redaction

Every value the console answers with passes through a `Redactor`. By default it hides the values of
keys such as `password`, `api_key`, `secret`, `token`, `authorization`, `cookie`, `ssn`, and
`card_number`, case-insensitively and across `_`/`-` separators. Error text is scrubbed too, so
`Authorization: Bearer sk_live_999` reads `Authorization: Bearer [REDACTED]`.

Add the keys your domain treats as secret:

```rust
let provider = StepwiseServiceProvider::new().redact_keys(["iban", "tax_id"]);
```

Custom keys are *added* to the defaults. To replace the whole policy, hand over a
`RedactionConfig`:

```rust
use laravel_stepwise::{RedactionConfig, StepwiseServiceProvider};

let config = RedactionConfig {
    enabled: true,
    replacement: "[HIDDEN]".to_owned(),
    sensitive_keys: vec!["iban".to_owned(), "tax_id".to_owned()],
    redact_error_patterns: true,
};

let provider = StepwiseServiceProvider::new().redaction(config);
```

## Resume Templates

A run that waits for a token is easier to resume when the console already knows the value to send.
`resume_template` registers a value for a token pattern, and `*` matches one whole dotted segment:

```rust
use laravel_stepwise::StepwiseServiceProvider;
use serde_json::json;

let provider = StepwiseServiceProvider::new().resume_template(
    "expenses.*.decision",
    json!({ "approved": true, "reviewer": "ops@acme.io" }),
);
```

The pattern above offers that value for `expenses.77.decision` and `expenses.78.decision` alike, and
registering the same pattern twice keeps the last value. The templates reach the page in
`window.__STEPWISE__` under `resumeTemplates`, and `GET /api/meta` under `resume_templates`.

## Configuration

Settings come from the environment, and a builder call overrides what the environment said.

| Variable | Default | What it does |
| --- | --- | --- |
| `STEPWISE_ENABLED` | `true` | Register the console's routes and assets. `false` registers nothing. |
| `STEPWISE_PATH` | `/workflows` | Base path, normalized to one leading slash and no trailing slash. |
| `STEPWISE_READ_ONLY` | `false` | Refuse every retry, cancel, resume, wake-up, and prune. |
| `STEPWISE_DEFAULT_LIMIT` | `50` | Runs a listing returns when the request names no limit. |
| `STEPWISE_MAX_LIMIT` | `200` | Largest limit a listing may ask for. |
| `STEPWISE_STATS_LIMIT` | `1000` | Runs of each status the stats sample. |

`STEPWISE_DEFAULT_LIMIT` is clamped to `STEPWISE_MAX_LIMIT`. The matching builder methods are
`enabled`, `path`, `read_only`, `default_limit`, `max_limit`, and `stats_limit`.

To route the console through your own store, such as one in another process, pass a
`WorkflowRepository`:

```rust
use std::sync::Arc;
use laravel_stepwise::StepwiseServiceProvider;

let provider = StepwiseServiceProvider::new().with_repository(Arc::new(my_repository));
```

## API Endpoints

All paths sit under the configured base path.

| Method | Path | What it answers |
| --- | --- | --- |
| `GET` | `/api/meta` | Base path, API base, environment, read-only and mutation state, limits, resume templates, version. |
| `GET` | `/api/stats` | Counts per status, overdue runs, totals, and whether a sample truncated. |
| `GET` | `/api/runs` | Runs, newest first. Filters: `status`, `workflow`, `attribute=name=value`, `overdue`, `limit`. |
| `GET` | `/api/runs/{id}` | One run with its input, output, error, attributes, and journal. |
| `POST` | `/api/runs/{id}/retry` | Continue a failed run from the step that failed. |
| `POST` | `/api/runs/{id}/cancel` | Cancel a run, with an optional `{"reason": "..."}`. |
| `POST` | `/api/runs/{id}/resume` | Hand `{"token": "...", "value": ...}` to a run that waits for it. |
| `POST` | `/api/overdue/recover` | Wake every overdue run, answering `{"ok": true, "action": "recover", "woken": 2, ...}`. |
| `POST` | `/api/prune` | Delete runs that finished more than `hours` ago, defaulting to 24, answering `deleted` and the `before` cutoff. |

`POST /api/overdue/recover` runs `workflow:recover` and answers `woken: 0` without running it when
nothing is overdue. `POST /api/prune` takes an optional `{"hours": 24}` body, accepts between `1`
and `87600` hours (ten years), and keeps every run that hasn't finished.

Errors answer with `{"error": "...", "code": "..."}` and a status that fits: `400` for a malformed
request (`invalid_body`, `invalid_query`, `invalid_id`), `403` for a refused gate, `404` for an
unknown run, `409` for an action the run can't take (`not_retryable`, `already_ended`,
`token_not_owned`), and `422` for an empty token or an out-of-range age (`invalid_token`,
`invalid_hours`).

## Running the Demo

The crate ships a realistic, runnable application: five durable workflows, seeded runs, and
in-memory defaults so it starts without a `.env`, database, or Redis.

```sh
cargo run --example demo -- serve
```

Then open <http://127.0.0.1:8000/workflows>. The five seeded workflows are:

- `orders.checkout`, two completed checkouts whose `api_key` and `card_token` show up as
  `[REDACTED]` in both input and step output.
- `expenses.approve`, two runs waiting on `expenses.<id>.decision` that you resume in the browser
  with the preconfigured `expenses.*.decision` resume template.
- `billing.reconcile`, which fails its first advance with a redacted bearer token until you press
  **Retry**.
- `users.onboard`, which shows a wake-at countdown for its sleep.
- `reports.digest`, which sleeps for a second on a queue connection that can't delay a job, so it
  turns overdue just after boot: press **Wake Overdue** and the run advances live.

## Roadmap

- Automatic Rust schema derivation for `wait_for` payloads, once exposed by `laravel-rust`.
- Cursor pagination, once supported in `laravel-rust`'s `Store::list` contract.
- Compatibility tracking all the way to `laravel-rust 1.0`.

## License

Dual-licensed under either [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

The prebuilt frontend bundle in `dist/` includes third-party software:
[@phosphor-icons/react](https://github.com/phosphor-icons/react) (MIT) and the Plus Jakarta Sans and
Commit Mono fonts from [Fontsource](https://github.com/fontsource/font-files) (SIL OFL-1.1). Their
notices are reproduced in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

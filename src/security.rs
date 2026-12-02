//! Who may read the console and who may change a run.

use std::fmt;
use std::sync::Arc;

use laravel::axum::response::Html;
use laravel::config::app::Environment;
use laravel::http::{Json, Middleware, Next, Request, Response, StatusCode};

use crate::config::StepwiseConfig;
use crate::dto::ApiErrorResponse;

/// Decides whether a request may read the console, and whether it may change a run.
#[derive(Clone)]
pub struct StepwiseGate {
    config: Arc<StepwiseConfig>,
    environment: Environment,
}

impl fmt::Debug for StepwiseGate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StepwiseGate")
            .field("environment", &self.environment.as_str())
            .field("read_only", &self.config.read_only)
            .finish()
    }
}

impl StepwiseGate {
    /// Builds a gate for an application in `environment`.
    #[must_use]
    pub fn new(config: Arc<StepwiseConfig>, environment: Environment) -> Self {
        Self {
            config,
            environment,
        }
    }

    /// The configuration the gate reads.
    #[must_use]
    pub fn config(&self) -> &Arc<StepwiseConfig> {
        &self.config
    }

    /// The environment the gates default to.
    #[must_use]
    pub const fn environment(&self) -> &Environment {
        &self.environment
    }

    /// Whether `request` may read the console.
    ///
    /// An application's own gate decides, or, without one, only a local or testing application
    /// allows the console at all: production, staging, and every other environment are denied.
    pub async fn can_access(&self, request: &Request) -> bool {
        if let Some(authorize) = &self.config.authorize {
            return authorize(request).await;
        }

        matches!(self.environment, Environment::Local | Environment::Testing)
    }

    /// Whether `request` passes the mutation-specific checks (read-only flag and mutation gate).
    pub async fn allows_mutation(&self, request: &Request) -> bool {
        if self.config.read_only {
            return false;
        }

        if let Some(authorize) = &self.config.authorize_mutations {
            return authorize(request).await;
        }

        true
    }

    /// Whether `request` may retry, cancel, or resume a run.
    pub async fn can_mutate(&self, request: &Request) -> bool {
        if !self.can_access(request).await {
            return false;
        }

        self.allows_mutation(request).await
    }
}

/// Refuses the console to a request that [`StepwiseGate::can_access`] rejects.
pub struct AuthorizeAccess {
    gate: StepwiseGate,
}

impl AuthorizeAccess {
    /// Guards the console's routes with `gate`.
    #[must_use]
    pub fn new(gate: StepwiseGate) -> Self {
        Self { gate }
    }
}

impl fmt::Debug for AuthorizeAccess {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthorizeAccess")
            .field("gate", &self.gate)
            .finish()
    }
}

impl Middleware for AuthorizeAccess {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if self.gate.can_access(&request).await {
            return Ok(next.run(request).await);
        }

        Ok(forbidden(
            &request,
            "forbidden",
            "The workflow console isn't available to you.",
        ))
    }
}

/// Refuses a mutation that [`StepwiseGate::can_mutate`] rejects.
pub struct AuthorizeMutation {
    gate: StepwiseGate,
}

impl AuthorizeMutation {
    /// Guards the console's mutation routes with `gate`.
    #[must_use]
    pub fn new(gate: StepwiseGate) -> Self {
        Self { gate }
    }
}

impl fmt::Debug for AuthorizeMutation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthorizeMutation")
            .field("gate", &self.gate)
            .finish()
    }
}

impl Middleware for AuthorizeMutation {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if self.gate.config.read_only {
            return Ok(forbidden(
                &request,
                "read_only",
                "The workflow console is read-only, so runs can't be changed.",
            ));
        }

        if self.gate.allows_mutation(&request).await {
            return Ok(next.run(request).await);
        }

        Ok(forbidden(
            &request,
            "forbidden",
            "You may not change workflow runs.",
        ))
    }
}

/// The `403` answer to `request`: JSON for an API client, a small page for a browser.
fn forbidden(request: &Request, code: &str, message: &str) -> Response {
    let status = StatusCode::FORBIDDEN;

    if request.wants_json() || request.path().contains("/api/") {
        let body = ApiErrorResponse {
            error: message.to_owned(),
            code: code.to_owned(),
        };

        return Response::new((status, Json(body)));
    }

    Response::new((status, Html(forbidden_page(message))))
}

/// The minimal page a browser sees when the console refuses it.
fn forbidden_page(message: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>403 Forbidden</title></head>
<body style="font-family:system-ui,-apple-system,sans-serif;margin:4rem auto;max-width:32rem;line-height:1.5;color:#1f2937">
<h1 style="font-size:1.5rem">403 Forbidden</h1>
<p>{}</p>
</body>
</html>"#,
        escape_html(message)
    )
}

/// Escapes the characters that would end the text or start markup.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_markup() {
        assert_eq!(
            escape_html(r#"<script>"x" & 'y'</script>"#),
            "&lt;script&gt;&quot;x&quot; &amp; &#39;y&#39;&lt;/script&gt;"
        );
    }
}

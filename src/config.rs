//! The console's configuration, read from the environment and overridden in code.

use std::fmt;
use std::sync::Arc;

use futures_util::future::BoxFuture;
use laravel::config::Env;
use laravel::http::Request;

use crate::redaction::RedactionConfig;

/// A gate that decides whether a request may use the console.
pub type GateFn = Arc<dyn for<'a> Fn(&'a Request) -> BoxFuture<'a, bool> + Send + Sync>;

/// A value the console offers when an operator resumes a run that waits for a matching token.
///
/// The pattern names a token, and `*` matches one whole dotted segment, so
/// `expenses.*.decision` offers `value` for `expenses.77.decision` and `expenses.78.decision`
/// alike.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ResumeTemplate {
    /// The token pattern the value is offered for, with `*` matching one segment.
    pub pattern: String,
    /// The value the console fills in for the token.
    pub value: serde_json::Value,
}

/// The path the console answers on when nothing else is configured.
pub const DEFAULT_PATH: &str = "/workflows";
/// How many runs a listing returns when the request names no limit.
pub const DEFAULT_DEFAULT_LIMIT: usize = 50;
/// The largest limit a request may ask for.
pub const DEFAULT_MAX_LIMIT: usize = 200;
/// How many runs of each status the stats sample.
pub const DEFAULT_STATS_LIMIT: usize = 1000;

/// Everything the console reads: where it lives, who may use it, and what it hides.
#[derive(Clone)]
pub struct StepwiseConfig {
    /// Whether the provider registers its routes and assets.
    pub enabled: bool,
    /// The base path, such as `/workflows`.
    pub path: String,
    /// Whether the console answers reads only, refusing every mutation.
    pub read_only: bool,
    /// How many runs a listing returns when the request names no limit.
    pub default_limit: usize,
    /// The largest limit a request may ask for.
    pub max_limit: usize,
    /// How many runs of each status the stats sample.
    pub stats_limit: usize,
    /// Which values the console hides.
    pub redaction: RedactionConfig,
    /// The values the console offers when an operator resumes a waiting run.
    pub resume_templates: Vec<ResumeTemplate>,
    /// Who may use the console. Without a gate, only local and testing applications allow it.
    pub authorize: Option<GateFn>,
    /// Who may mutate runs. Without one, anyone who may use the console may mutate runs.
    pub authorize_mutations: Option<GateFn>,
}

impl Default for StepwiseConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            path: DEFAULT_PATH.to_owned(),
            read_only: false,
            default_limit: DEFAULT_DEFAULT_LIMIT,
            max_limit: DEFAULT_MAX_LIMIT,
            stats_limit: DEFAULT_STATS_LIMIT,
            redaction: RedactionConfig::default(),
            resume_templates: Vec::new(),
            authorize: None,
            authorize_mutations: None,
        }
    }
}

impl fmt::Debug for StepwiseConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StepwiseConfig")
            .field("enabled", &self.enabled)
            .field("path", &self.path)
            .field("read_only", &self.read_only)
            .field("default_limit", &self.default_limit)
            .field("max_limit", &self.max_limit)
            .field("stats_limit", &self.stats_limit)
            .field("redaction", &self.redaction)
            .field("resume_templates", &self.resume_templates.len())
            .field("authorize", &self.authorize.is_some())
            .field("authorize_mutations", &self.authorize_mutations.is_some())
            .finish()
    }
}

impl StepwiseConfig {
    /// Reads the console's settings from the environment, keeping defaults for the rest.
    #[must_use]
    pub fn from_env(env: &Env) -> Self {
        let mut config = Self::default();

        if let Some(enabled) = env.get("STEPWISE_ENABLED") {
            config.enabled = enabled;
        }
        if let Some(path) = env.get::<String>("STEPWISE_PATH") {
            config.path = normalize_path(&path);
        }
        if let Some(read_only) = env.get("STEPWISE_READ_ONLY") {
            config.read_only = read_only;
        }
        if let Some(limit) = env.get("STEPWISE_DEFAULT_LIMIT") {
            config.default_limit = limit;
        }
        if let Some(limit) = env.get("STEPWISE_MAX_LIMIT") {
            config.max_limit = limit;
        }
        if let Some(limit) = env.get("STEPWISE_STATS_LIMIT") {
            config.stats_limit = limit;
        }

        config.clamp_limits();
        config
    }

    /// Applies the settings a builder made in code over the ones read from the environment.
    pub fn merge_overrides(&mut self, overrides: &StepwiseOverrides) {
        if let Some(enabled) = overrides.enabled {
            self.enabled = enabled;
        }
        if let Some(path) = &overrides.path {
            self.path = normalize_path(path);
        }
        if let Some(read_only) = overrides.read_only {
            self.read_only = read_only;
        }
        if let Some(limit) = overrides.default_limit {
            self.default_limit = limit;
        }
        if let Some(limit) = overrides.max_limit {
            self.max_limit = limit;
        }
        if let Some(limit) = overrides.stats_limit {
            self.stats_limit = limit;
        }
        if let Some(redaction) = &overrides.redaction {
            self.redaction = redaction.clone();
        }
        for key in &overrides.redact_keys {
            let known = self
                .redaction
                .sensitive_keys
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(key));

            if !known {
                self.redaction.sensitive_keys.push(key.clone());
            }
        }
        if let Some(authorize) = &overrides.authorize {
            self.authorize = Some(Arc::clone(authorize));
        }
        if let Some(authorize) = &overrides.authorize_mutations {
            self.authorize_mutations = Some(Arc::clone(authorize));
        }
        for template in &overrides.resume_templates {
            match self
                .resume_templates
                .iter_mut()
                .find(|known| known.pattern == template.pattern)
            {
                Some(known) => *known = template.clone(),
                None => self.resume_templates.push(template.clone()),
            }
        }

        self.clamp_limits();
    }

    /// Keeps the limits within the bounds the console promises.
    fn clamp_limits(&mut self) {
        self.max_limit = self.max_limit.max(1);
        self.stats_limit = self.stats_limit.max(1);
        self.default_limit = self.default_limit.clamp(1, self.max_limit);
    }

    /// A limit a request asked for, kept between 1 and [`max_limit`](Self::max_limit).
    #[must_use]
    pub fn clamp_limit(&self, limit: usize) -> usize {
        limit.clamp(1, self.max_limit)
    }
}

/// The settings a [`StepwiseServiceProvider`](crate::StepwiseServiceProvider) builder changed.
///
/// Each `None` keeps whatever the environment said.
#[derive(Clone, Default)]
pub struct StepwiseOverrides {
    /// Whether the console's routes are registered.
    pub enabled: Option<bool>,
    /// The base path of the console.
    pub path: Option<String>,
    /// Whether the console refuses every mutation.
    pub read_only: Option<bool>,
    /// How many runs a listing returns when the request names no limit.
    pub default_limit: Option<usize>,
    /// The largest limit a request may ask for.
    pub max_limit: Option<usize>,
    /// How many runs of each status the stats sample.
    pub stats_limit: Option<usize>,
    /// Which values the console hides.
    pub redaction: Option<RedactionConfig>,
    /// Extra keys the console redacts, added to the defaults.
    pub redact_keys: Vec<String>,
    /// The values the console offers when an operator resumes a waiting run.
    pub resume_templates: Vec<ResumeTemplate>,
    /// Who may use the console.
    pub authorize: Option<GateFn>,
    /// Who may mutate runs.
    pub authorize_mutations: Option<GateFn>,
}

impl fmt::Debug for StepwiseOverrides {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StepwiseOverrides")
            .field("enabled", &self.enabled)
            .field("path", &self.path)
            .field("read_only", &self.read_only)
            .field("default_limit", &self.default_limit)
            .field("max_limit", &self.max_limit)
            .field("stats_limit", &self.stats_limit)
            .field("redaction", &self.redaction)
            .field("redact_keys", &self.redact_keys)
            .field("resume_templates", &self.resume_templates.len())
            .field("authorize", &self.authorize.is_some())
            .field("authorize_mutations", &self.authorize_mutations.is_some())
            .finish()
    }
}

/// Normalizes a base path: one leading slash, no trailing slash, `/workflows` when empty.
#[must_use]
pub fn normalize_path(raw: &str) -> String {
    let segments: Vec<&str> = raw
        .split('/')
        .map(str::trim)
        .filter(|segment| !segment.is_empty())
        .collect();

    if segments.is_empty() {
        DEFAULT_PATH.to_owned()
    } else {
        format!("/{}", segments.join("/"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_paths() {
        assert_eq!(normalize_path("/workflows"), "/workflows");
        assert_eq!(normalize_path("workflows"), "/workflows");
        assert_eq!(normalize_path("workflows/"), "/workflows");
        assert_eq!(normalize_path("//workflows//"), "/workflows");
        assert_eq!(normalize_path("ops/workflows"), "/ops/workflows");
        assert_eq!(normalize_path(""), DEFAULT_PATH);
        assert_eq!(normalize_path("/"), DEFAULT_PATH);
        assert_eq!(normalize_path("   "), DEFAULT_PATH);
    }

    #[test]
    fn defaults_match_the_contract() {
        let config = StepwiseConfig::default();

        assert!(config.enabled);
        assert_eq!(config.path, "/workflows");
        assert!(!config.read_only);
        assert_eq!(config.default_limit, 50);
        assert_eq!(config.max_limit, 200);
        assert_eq!(config.stats_limit, 1000);
        assert!(config.redaction.enabled);
        assert!(config.authorize.is_none());
        assert!(config.authorize_mutations.is_none());
    }

    #[test]
    fn reads_the_environment() {
        let env = Env::from_iter([
            ("STEPWISE_ENABLED".to_owned(), "false".to_owned()),
            ("STEPWISE_PATH".to_owned(), "ops/runs/".to_owned()),
            ("STEPWISE_READ_ONLY".to_owned(), "true".to_owned()),
            ("STEPWISE_DEFAULT_LIMIT".to_owned(), "500".to_owned()),
            ("STEPWISE_MAX_LIMIT".to_owned(), "250".to_owned()),
            ("STEPWISE_STATS_LIMIT".to_owned(), "42".to_owned()),
        ]);

        let config = StepwiseConfig::from_env(&env);

        assert!(!config.enabled);
        assert_eq!(config.path, "/ops/runs");
        assert!(config.read_only);
        assert_eq!(config.max_limit, 250);
        assert_eq!(config.default_limit, 250);
        assert_eq!(config.stats_limit, 42);
    }

    #[test]
    fn overrides_win_over_the_environment() {
        let env = Env::from_iter([("STEPWISE_PATH".to_owned(), "/from-env".to_owned())]);
        let mut config = StepwiseConfig::from_env(&env);

        config.merge_overrides(&StepwiseOverrides {
            path: Some("/from-code".to_owned()),
            default_limit: Some(5),
            redact_keys: vec!["iban".to_owned()],
            ..StepwiseOverrides::default()
        });

        assert_eq!(config.path, "/from-code");
        assert_eq!(config.default_limit, 5);
        assert!(
            config
                .redaction
                .sensitive_keys
                .iter()
                .any(|key| key == "iban")
        );
    }

    #[test]
    fn clamps_the_limits() {
        let mut config = StepwiseConfig::default();
        config.merge_overrides(&StepwiseOverrides {
            max_limit: Some(10),
            default_limit: Some(1000),
            stats_limit: Some(0),
            ..StepwiseOverrides::default()
        });

        assert_eq!(config.max_limit, 10);
        assert_eq!(config.default_limit, 10);
        assert_eq!(config.stats_limit, 1);
        assert_eq!(config.clamp_limit(0), 1);
        assert_eq!(config.clamp_limit(1_000), 10);
    }
}

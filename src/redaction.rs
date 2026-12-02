//! Which values the console hides before it answers, and how it hides them.

use std::collections::BTreeMap;
use std::fmt;

use serde_json::{Map, Value};

/// The keys whose values the console replaces, and the replacement it writes.
#[derive(Clone)]
pub struct RedactionConfig {
    /// Whether redaction happens at all.
    pub enabled: bool,
    /// The text written in place of a hidden value.
    pub replacement: String,
    /// The keys whose values are hidden, matched case-insensitively.
    pub sensitive_keys: Vec<String>,
    /// Whether error text and other free-form strings are scrubbed too.
    pub redact_error_patterns: bool,
}

impl Default for RedactionConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            replacement: "[REDACTED]".to_owned(),
            sensitive_keys: DEFAULT_SENSITIVE_KEYS
                .iter()
                .map(|key| (*key).to_owned())
                .collect(),
            redact_error_patterns: true,
        }
    }
}

impl fmt::Debug for RedactionConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RedactionConfig")
            .field("enabled", &self.enabled)
            .field("replacement", &self.replacement)
            .field("sensitive_keys", &self.sensitive_keys)
            .field("redact_error_patterns", &self.redact_error_patterns)
            .finish()
    }
}

/// The keys the console hides unless the application names others.
pub const DEFAULT_SENSITIVE_KEYS: &[&str] = &[
    "password",
    "passwd",
    "pwd",
    "secret",
    "token",
    "api_key",
    "apikey",
    "access_key",
    "private_key",
    "client_secret",
    "authorization",
    "cookie",
    "set_cookie",
    "session",
    "csrf",
    "xsrf",
    "bearer",
    "credential",
    "ssn",
    "credit_card",
    "card_number",
    "cvv",
    "cvc",
    "pin",
    "jwt",
    "oauth",
    "refresh_token",
    "id_token",
];

/// A key at or below this length matches a whole key or a whole word, never a substring.
const SHORT_KEY: usize = 3;

/// Hides sensitive values in the runs the console shows.
#[derive(Clone)]
pub struct Redactor {
    config: RedactionConfig,
    /// The sensitive keys, normalized once: lowercased, without `_` or `-`.
    keys: Vec<String>,
}

impl fmt::Debug for Redactor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Redactor")
            .field("enabled", &self.config.enabled)
            .field("keys", &self.keys.len())
            .field("replacement", &self.config.replacement)
            .finish()
    }
}

impl Redactor {
    /// Builds a redactor from the configuration.
    #[must_use]
    pub fn new(config: RedactionConfig) -> Self {
        let keys = config
            .sensitive_keys
            .iter()
            .map(|key| normalize_key(key))
            .filter(|key| !key.is_empty())
            .collect();

        Self { config, keys }
    }

    /// The text written in place of a hidden value.
    #[must_use]
    pub fn replacement(&self) -> &str {
        &self.config.replacement
    }

    /// Whether redaction happens at all.
    #[must_use]
    pub const fn enabled(&self) -> bool {
        self.config.enabled
    }

    /// Whether `key` names a value the console hides.
    ///
    /// A key of a few letters, such as `pin`, matches a whole key or a whole word, so
    /// `shipping_address` and `spinning` are left alone; a longer key matches anywhere in the
    /// key, so `db_password` and `apiKey` are hidden.
    #[must_use]
    pub fn is_sensitive_key(&self, key: &str) -> bool {
        if !self.config.enabled {
            return false;
        }

        let lowered = key.to_ascii_lowercase();
        let normalized = normalize_key(&lowered);

        if normalized.is_empty() {
            return false;
        }

        self.keys.iter().any(|sensitive| {
            if sensitive.len() <= SHORT_KEY {
                normalized == *sensitive
                    || lowered
                        .split(['_', '-'])
                        .any(|word| word == sensitive.as_str())
            } else {
                normalized.contains(sensitive.as_str())
            }
        })
    }

    /// Hides the values under sensitive keys of `value`, in objects and arrays alike, and
    /// scrubs inline secrets from the strings that are left.
    pub fn redact_json(&self, value: &mut Value) {
        if !self.config.enabled {
            return;
        }

        self.redact_value(value);
    }

    fn redact_value(&self, value: &mut Value) {
        match value {
            Value::Object(object) => self.redact_object(object),
            Value::Array(items) => {
                for item in items {
                    self.redact_value(item);
                }
            }
            Value::String(text) => self.redact_string(text),
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }

    fn redact_object(&self, object: &mut Map<String, Value>) {
        for (key, value) in object.iter_mut() {
            if self.is_sensitive_key(key) {
                *value = Value::String(self.config.replacement.clone());
            } else {
                self.redact_value(value);
            }
        }
    }

    fn redact_string(&self, text: &mut String) {
        if !self.config.redact_error_patterns {
            return;
        }

        let scrubbed = self.redact_text(text);

        if scrubbed != *text {
            *text = scrubbed;
        }
    }

    /// Reads `raw` as JSON and hides its secrets, or, for text that isn't JSON, scrubs it.
    #[must_use]
    pub fn redact_json_str(&self, raw: &str) -> Value {
        match serde_json::from_str::<Value>(raw) {
            Ok(mut value) => {
                self.redact_json(&mut value);
                value
            }
            Err(_) => Value::String(self.redact_text(raw)),
        }
    }

    /// Scrubs the secrets that error text and other free-form strings carry: bearer and basic
    /// credentials, URL passwords, and `key=value` pairs whose key is sensitive.
    #[must_use]
    pub fn redact_text(&self, text: &str) -> String {
        if !self.config.enabled || !self.config.redact_error_patterns {
            return text.to_owned();
        }

        let scrubbed = self.redact_url_credentials(text);

        self.redact_pairs(&scrubbed)
    }

    /// Replaces the password in `scheme://user:password@host` with the replacement.
    fn redact_url_credentials(&self, text: &str) -> String {
        let scheme_ends: Vec<usize> = text.match_indices("://").map(|(index, _)| index).collect();

        if scheme_ends.is_empty() {
            return text.to_owned();
        }

        let mut out = String::with_capacity(text.len());
        let mut copied = 0;

        for scheme_end in scheme_ends {
            if scheme_end < copied {
                continue;
            }

            let authority_start = scheme_end + 3;
            let authority_len = text[authority_start..]
                .find([
                    '/', '?', '#', ' ', '\t', '\n', '\r', '"', '\'', ')', ']', '}', ',',
                ])
                .unwrap_or(text.len() - authority_start);
            let authority_end = authority_start + authority_len;
            let authority = &text[authority_start..authority_end];

            let Some(at) = authority.rfind('@') else {
                continue;
            };
            let userinfo = &authority[..at];
            let Some(colon) = userinfo.find(':') else {
                continue;
            };

            out.push_str(&text[copied..authority_start]);
            out.push_str(&userinfo[..=colon]);
            out.push_str(&self.config.replacement);
            out.push_str(&authority[at..]);
            copied = authority_end;
        }

        out.push_str(&text[copied..]);

        out
    }

    /// Replaces the value of `key=value` and `key: value` pairs whose key is sensitive, and of a
    /// word that follows `Bearer`, `Basic`, or a key that ends with `=` or `:`.
    fn redact_pairs(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        // The next word is the value of a key or of a credential scheme.
        let mut pending = false;
        // The last word was a key whose value may follow a separator of its own.
        let mut keyed = false;

        for (is_word, piece) in segments(text) {
            if !is_word {
                out.push_str(piece);
                continue;
            }

            if pending {
                // `Authorization: Bearer <token>` names the scheme before the credential, so the
                // scheme stays and the word after it is hidden.
                if is_credential_scheme(piece) {
                    out.push_str(piece);
                    continue;
                }

                out.push_str(&self.redact_word_value(piece));
                pending = false;
                keyed = false;
                continue;
            }

            if is_separator(piece) {
                if keyed {
                    pending = true;
                    keyed = false;
                }
                out.push_str(piece);
                continue;
            }

            if is_credential_scheme(piece) {
                out.push_str(piece);
                pending = true;
                keyed = false;
                continue;
            }

            let mut ends_key = false;
            let redacted = self.redact_pair(piece, &mut ends_key);

            keyed = if ends_key {
                false
            } else {
                self.is_sensitive_key(piece.trim_matches(is_punctuation))
            };
            pending = ends_key;
            out.push_str(&redacted);
        }

        out
    }

    /// Scrubs one word such as `password=foo` or `x-api-key:abc`, and reports whether the next
    /// word holds the value of a key that ended the word.
    fn redact_pair(&self, piece: &str, pending: &mut bool) -> String {
        let Some(index) = piece.find(['=', ':']) else {
            return piece.to_owned();
        };

        let (key, separator) = (&piece[..index], &piece[index..=index]);

        if !self.is_sensitive_key(key.trim_matches(is_punctuation)) {
            return piece.to_owned();
        }

        let value = &piece[index + 1..];

        if value.trim_matches(is_punctuation).is_empty() {
            *pending = true;

            return format!("{key}{separator}");
        }

        format!("{key}{separator}{}", self.redact_word_value(value))
    }

    /// Writes the replacement in place of `word`, keeping the punctuation around it.
    fn redact_word_value(&self, word: &str) -> String {
        let (leading, rest) = split_leading(word);
        let (core, trailing) = split_trailing(rest);

        if core.is_empty() || word.contains(&self.config.replacement) {
            return word.to_owned();
        }

        format!("{leading}{}{trailing}", self.config.replacement)
    }

    /// Hides the values of sensitive attributes and scrubs the rest.
    #[must_use]
    pub fn redact_attributes(
        &self,
        attributes: &BTreeMap<String, String>,
    ) -> BTreeMap<String, String> {
        attributes
            .iter()
            .map(|(key, value)| {
                let value = if self.is_sensitive_key(key) {
                    self.config.replacement.clone()
                } else {
                    self.redact_text(value)
                };

                (key.clone(), value)
            })
            .collect()
    }
}

/// Lowercases `key` and drops its `_` and `-`, so `API-Key` and `api_key` compare equal.
fn normalize_key(key: &str) -> String {
    key.chars()
        .filter(|c| *c != '_' && *c != '-')
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether `piece` is `Bearer` or `Basic`, which name the credentials that follow.
fn is_credential_scheme(piece: &str) -> bool {
    let (core, _) = split_trailing(piece);

    core.eq_ignore_ascii_case("bearer") || core.eq_ignore_ascii_case("basic")
}

/// Whether `piece` holds only the `=` or `:` that separates a key from its value.
fn is_separator(piece: &str) -> bool {
    piece.chars().all(|c| matches!(c, '=' | ':' | '"' | '\''))
}

/// Splits the trailing punctuation of a word from its core, so `token"` keeps its quote.
fn split_trailing(word: &str) -> (&str, &str) {
    let trimmed = word.trim_end_matches(is_punctuation);

    (&word[..trimmed.len()], &word[trimmed.len()..])
}

/// Splits the leading punctuation of a word from its core, so `"token` keeps its quote.
fn split_leading(word: &str) -> (&str, &str) {
    let trimmed = word.trim_start_matches(is_punctuation);
    let start = word.len() - trimmed.len();

    (&word[..start], trimmed)
}

/// Whether `c` is punctuation that wraps a value, such as a quote, a bracket, or a separator.
fn is_punctuation(c: char) -> bool {
    matches!(
        c,
        '"' | '\'' | '`' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | '.' | ':' | '='
    )
}

/// Splits `text` into alternating white-space runs and words, keeping every character.
fn segments(text: &str) -> Vec<(bool, &str)> {
    let mut pieces = Vec::new();
    let mut start = 0;
    let mut current: Option<bool> = None;

    for (index, character) in text.char_indices() {
        let whitespace = character.is_whitespace();

        match current {
            None => {
                current = Some(whitespace);
                start = index;
            }
            Some(previous) if previous != whitespace => {
                pieces.push((!previous, &text[start..index]));
                current = Some(whitespace);
                start = index;
            }
            Some(_) => {}
        }
    }

    if let Some(whitespace) = current {
        pieces.push((!whitespace, &text[start..]));
    }

    pieces
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn redactor() -> Redactor {
        Redactor::new(RedactionConfig::default())
    }

    #[test]
    fn matches_keys_case_insensitively_and_across_separators() {
        let redactor = redactor();

        for key in [
            "password",
            "PASSWORD",
            "db_password",
            "apiKey",
            "api-key",
            "x-api-key",
            "refresh_token",
            "refreshToken",
            "Authorization",
            "client_secret",
        ] {
            assert!(
                redactor.is_sensitive_key(key),
                "`{key}` should be sensitive"
            );
        }
    }

    #[test]
    fn short_keys_do_not_match_inside_words() {
        let redactor = redactor();

        for key in [
            "shipping_address",
            "shipping",
            "spinning",
            "spinach",
            "cvv_code_ok",
        ] {
            if key == "cvv_code_ok" {
                assert!(
                    redactor.is_sensitive_key(key),
                    "`cvv` is a whole word of `{key}`"
                );
                continue;
            }

            assert!(
                !redactor.is_sensitive_key(key),
                "`{key}` should not be sensitive"
            );
        }

        assert!(redactor.is_sensitive_key("pin"));
        assert!(redactor.is_sensitive_key("user_pin"));
        assert!(redactor.is_sensitive_key("cvv"));
        assert!(redactor.is_sensitive_key("jwt"));
    }

    #[test]
    fn redacts_nested_json() {
        let redactor = redactor();
        let mut value = json!({
            "user": {
                "name": "Ada",
                "password": "hunter2",
                "cards": [
                    { "number": "4242", "cvv": "123" },
                    { "number": "5555", "cvv": "456" }
                ]
            },
            "api_key": "sk-live-123",
            "count": 3,
        });

        redactor.redact_json(&mut value);

        assert_eq!(value["user"]["name"], json!("Ada"));
        assert_eq!(value["user"]["password"], json!("[REDACTED]"));
        assert_eq!(value["user"]["cards"][0]["cvv"], json!("[REDACTED]"));
        assert_eq!(value["user"]["cards"][1]["number"], json!("5555"));
        assert_eq!(value["api_key"], json!("[REDACTED]"));
        assert_eq!(value["count"], json!(3));
    }

    #[test]
    fn redacts_attributes() {
        let redactor = redactor();
        let attributes = BTreeMap::from([
            ("tenant".to_owned(), "acme".to_owned()),
            ("api_key".to_owned(), "sk-live-123".to_owned()),
            (
                "dsn".to_owned(),
                "postgres://admin:s3cr3t@db:5432/app".to_owned(),
            ),
        ]);

        let redacted = redactor.redact_attributes(&attributes);

        assert_eq!(redacted["tenant"], "acme");
        assert_eq!(redacted["api_key"], "[REDACTED]");
        assert_eq!(
            redacted["dsn"],
            "postgres://admin:[REDACTED]@db:5432/app".to_owned()
        );
    }

    #[test]
    fn scrubs_bearer_and_basic_credentials() {
        let redactor = redactor();

        assert_eq!(
            redactor.redact_text("Authorization: Bearer abc.def.ghi"),
            "Authorization: Bearer [REDACTED]"
        );
        assert_eq!(
            redactor.redact_text("sent with bearer xyz"),
            "sent with bearer [REDACTED]"
        );
        assert_eq!(
            redactor.redact_text("Basic dXNlcjpwYXNz rejected"),
            "Basic [REDACTED] rejected"
        );
    }

    #[test]
    fn scrubs_dsn_passwords() {
        let redactor = redactor();

        assert_eq!(
            redactor.redact_text("postgres://admin:s3cr3t@db:5432/app"),
            "postgres://admin:[REDACTED]@db:5432/app"
        );
        assert_eq!(
            redactor.redact_text("redis://:hunter2@cache:6379"),
            "redis://:[REDACTED]@cache:6379"
        );
        assert_eq!(
            redactor.redact_text("no credentials in postgres://db/app"),
            "no credentials in postgres://db/app"
        );
    }

    #[test]
    fn scrubs_key_value_pairs_in_error_text() {
        let redactor = redactor();

        assert_eq!(
            redactor.redact_text("login failed: password=foo"),
            "login failed: password=[REDACTED]"
        );
        assert_eq!(
            redactor.redact_text("api_key: sk-live-1"),
            "api_key: [REDACTED]"
        );
        assert_eq!(redactor.redact_text("token = abc123"), "token = [REDACTED]");
        assert_eq!(redactor.redact_text("user=ada failed"), "user=ada failed");
        assert_eq!(
            redactor.redact_text("Error { password: \"hunter2\" }"),
            "Error { password: \"[REDACTED]\" }"
        );
    }

    #[test]
    fn reads_json_or_falls_back_to_text() {
        let redactor = redactor();

        let value = redactor.redact_json_str(r#"{"password":"hunter2","name":"Ada"}"#);
        assert_eq!(value["password"], json!("[REDACTED]"));
        assert_eq!(value["name"], json!("Ada"));

        let value = redactor.redact_json_str("boom: password=hunter2");
        assert_eq!(value, json!("boom: password=[REDACTED]"));

        // A string that already mentions the replacement token must still scrub later secrets.
        let mut bypassed = json!({ "note": "[REDACTED] password=supersecret" });
        redactor.redact_json(&mut bypassed);
        assert_eq!(bypassed["note"], json!("[REDACTED] password=[REDACTED]"));
    }

    #[test]
    fn keeps_purged_json_readable() {
        let redactor = redactor();

        assert_eq!(redactor.redact_json_str("null"), Value::Null);
        assert_eq!(redactor.redact_json_str("{}"), json!({}));
    }

    #[test]
    fn does_nothing_when_disabled() {
        let redactor = Redactor::new(RedactionConfig {
            enabled: false,
            ..RedactionConfig::default()
        });

        assert!(!redactor.is_sensitive_key("password"));
        assert_eq!(redactor.redact_text("password=hunter2"), "password=hunter2");
    }
}

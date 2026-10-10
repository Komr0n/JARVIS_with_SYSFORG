use regex::{Regex, RegexBuilder};
use std::sync::LazyLock;

/// Redaction engine to sanitize private user data, tokens, secrets,
/// and local absolute paths before sending prompts or tool outputs to cloud LLMs.
pub struct Redactor;

static RE_OPENAI_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"sk-[a-zA-Z0-9_\-]{20,}").expect("invalid openai key regex")
});

static RE_ANTHROPIC_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"sk-ant-[a-zA-Z0-9_\-]{20,}").expect("invalid anthropic key regex")
});

static RE_GOOGLE_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"AIza[0-9A-Za-z\-_]{35}").expect("invalid google key regex")
});

static RE_GITHUB_TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"gh[pousr]_[A-Za-z0-9_]{30,}").expect("invalid github token regex")
});

static RE_BEARER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)bearer\s+[a-zA-Z0-9_\-\.]{20,}").expect("invalid bearer token regex")
});

static RE_PRIVATE_KEY: LazyLock<Regex> = LazyLock::new(|| {
    RegexBuilder::new(r"-----BEGIN [A-Z ]+ PRIVATE KEY-----[\s\S]*?-----END [A-Z ]+ PRIVATE KEY-----")
        .multi_line(true)
        .build()
        .expect("invalid private key regex")
});

static RE_WIN_USER_PATH: LazyLock<Regex> = LazyLock::new(|| {
    RegexBuilder::new(r"(?i)[a-z]:\\users\\[^\s\\/<>:|*?]+\\")
        .case_insensitive(true)
        .build()
        .expect("invalid win path regex")
});

static RE_UNIX_USER_PATH: LazyLock<Regex> = LazyLock::new(|| {
    RegexBuilder::new(r"/home/[^\s/<>:|*?]+/")
        .build()
        .expect("invalid unix path regex")
});

static RE_PASSWORD_KV: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)("?password"?\s*[:=]\s*["'])([^"']{3,})(["'])"#)
        .expect("invalid password kv regex")
});

impl Redactor {
    /// Sanitize text for cloud transit by masking secrets, credentials and local filesystem user paths.
    pub fn sanitize(text: &str) -> String {
        if text.is_empty() {
            return String::new();
        }

        let mut output = text.to_string();

        // 1. Private keys
        output = RE_PRIVATE_KEY.replace_all(&output, "[REDACTED_PRIVATE_KEY]").into_owned();

        // 2. High-entropy API keys
        output = RE_OPENAI_KEY.replace_all(&output, "[REDACTED_OPENAI_KEY]").into_owned();
        output = RE_ANTHROPIC_KEY.replace_all(&output, "[REDACTED_ANTHROPIC_KEY]").into_owned();
        output = RE_GOOGLE_KEY.replace_all(&output, "[REDACTED_GOOGLE_KEY]").into_owned();
        output = RE_GITHUB_TOKEN.replace_all(&output, "[REDACTED_GITHUB_TOKEN]").into_owned();
        output = RE_BEARER.replace_all(&output, "Bearer [REDACTED_TOKEN]").into_owned();

        // 3. Password pairs
        output = RE_PASSWORD_KV.replace_all(&output, "${1}[REDACTED_PASSWORD]${3}").into_owned();

        // 4. Windows user paths (e.g., C:\Users\alice\Documents -> C:\Users\<USER>\Documents)
        output = RE_WIN_USER_PATH.replace_all(&output, "C:\\Users\\<USER>\\").into_owned();
        output = RE_UNIX_USER_PATH.replace_all(&output, "/home/<USER>/").into_owned();

        // 5. Explicit current username if present in environment
        if let Ok(username) = std::env::var("USERNAME").or_else(|_| std::env::var("USER")) {
            if username.len() > 2 {
                output = output.replace(&username, "<USER>");
            }
        }

        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_redact_api_keys() {
        let text = "Here is my key: sk-abcdef12345678901234567890 and also AIzaSyD91823749821374982137498213749812";
        let sanitized = Redactor::sanitize(text);
        assert!(!sanitized.contains("sk-abcdef12345678901234567890"));
        assert!(!sanitized.contains("AIzaSyD91823749821374982137498213749812"));
        assert!(sanitized.contains("[REDACTED_OPENAI_KEY]"));
        assert!(sanitized.contains("[REDACTED_GOOGLE_KEY]"));
    }

    #[test]
    fn test_redact_windows_paths() {
        let text = r"Check file C:\Users\komron\Documents\Secret\doc.txt";
        let sanitized = Redactor::sanitize(text);
        assert!(!sanitized.contains("komron"));
        assert!(sanitized.contains(r"C:\Users\<USER>\Documents\Secret\doc.txt"));
    }

    #[test]
    fn test_redact_password() {
        let text = r#"{"username": "admin", "password": "SuperSecret123"}"#;
        let sanitized = Redactor::sanitize(text);
        assert!(!sanitized.contains("SuperSecret123"));
        assert!(sanitized.contains("[REDACTED_PASSWORD]"));
    }
}

use fancy_regex::Regex;
use std::sync::LazyLock;

pub static SECRET_PATTERNS: LazyLock<Vec<(&'static str, Regex)>> = LazyLock::new(|| {
    vec![
        ("AWS access key", Regex::new(r"\bAKIA[0-9A-Z]{16}\b").unwrap()),
        ("GitHub token", Regex::new(r"\bgh[pousr]_[A-Za-z0-9]{36,}\b").unwrap()),
        ("GitHub fine-grained PAT", Regex::new(r"\bgithub_pat_[A-Za-z0-9_]{22,}\b").unwrap()),
        ("OpenAI/Anthropic-style API key", Regex::new(r"\bsk-(ant-|proj-)?[A-Za-z0-9_-]{20,}\b").unwrap()),
        ("Slack token", Regex::new(r"\bxox[baprs]-[A-Za-z0-9-]{10,}\b").unwrap()),
        ("Google API key", Regex::new(r"\bAIza[0-9A-Za-z_-]{35}\b").unwrap()),
        ("Stripe live key", Regex::new(r"\b(sk|rk)_live_[0-9a-zA-Z]{24,}\b").unwrap()),
        ("npm token", Regex::new(r"\bnpm_[A-Za-z0-9]{36}\b").unwrap()),
        ("PEM private key block", Regex::new(r"-----BEGIN [A-Z ]*PRIVATE KEY-----").unwrap()),
        ("JWT", Regex::new(r"\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\b").unwrap()),
    ]
});

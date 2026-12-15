//! `aodd-hooks secret-scan`: scan stdin for credential shapes (the shared `crate::secrets::SECRET_PATTERNS`).
//! Prints a JSON list of `{"name", "line"}` hits. Exit 0 = clean, 2 = at least one hit, 1 = unreadable input.
//! Lets scripts outside this package reuse one pattern list instead of keeping their own copy.
use serde_json::json;
use std::io::{self, Read};

pub fn scan(text: &str) -> Vec<(&'static str, usize)> {
    let mut hits = Vec::new();
    for (n, line) in text.lines().enumerate() {
        for (name, re) in crate::secrets::SECRET_PATTERNS.iter() {
            if re.is_match(line).unwrap_or(false) {
                hits.push((*name, n + 1));
            }
        }
    }
    hits
}

pub fn run() -> i32 {
    let mut text = String::new();
    if io::stdin().read_to_string(&mut text).is_err() {
        eprintln!("secret-scan: stdin is not readable text");
        return 1;
    }
    let hits = scan(&text);
    let out: Vec<_> = hits.iter().map(|(name, line)| json!({"name": name, "line": line})).collect();
    println!("{}", serde_json::Value::Array(out));
    if hits.is_empty() { 0 } else { 2 }
}

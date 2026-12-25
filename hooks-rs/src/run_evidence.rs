//! Which scenario IDs have a recorded passing run (format: `qa-automation-loop.md` § Test Results).
use fancy_regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

static ID_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bT[CS]-\d+\b").unwrap());
// "Key: value"; a value still starting with "[" is the unfilled template for Command and Tested.
static LINE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*- (Command|Tested|Passed IDs|Failed tests|Not run|Blocked):\s*(\S.*)$").unwrap()
});

#[derive(Default)]
struct Record {
    command: bool,
    tested: bool,
    passed: HashSet<String>,
    not_passed: HashSet<String>,
}

impl Record {
    fn apply(self, ids: &mut HashSet<String>) {
        if self.command && self.tested {
            ids.extend(self.passed);
        }
        ids.retain(|id| !self.not_passed.contains(id));
    }
}

/// IDs whose newest mention in a run record is a pass. Records are appended, so later ones win.
pub(crate) fn passed_ids(text: &str) -> HashSet<String> {
    let mut ids = HashSet::new();
    let mut rec = Record::default();
    for line in text.lines() {
        if line.starts_with('#') {
            std::mem::take(&mut rec).apply(&mut ids);
            continue;
        }
        let Ok(Some(c)) = LINE_RE.captures(line) else { continue };
        let value = &c[2];
        let found = || ID_RE.find_iter(value).filter_map(|m| m.ok()).map(|m| m.as_str().to_string());
        match &c[1] {
            "Command" => rec.command = !value.starts_with('['),
            "Tested" => rec.tested = !value.starts_with('['),
            "Passed IDs" => rec.passed.extend(found()),
            _ => rec.not_passed.extend(found()),
        }
    }
    rec.apply(&mut ids);
    ids
}

#[cfg(test)]
mod tests {
    use super::passed_ids;

    fn sorted(text: &str) -> Vec<String> {
        let mut v: Vec<String> = passed_ids(text).into_iter().collect();
        v.sort();
        v
    }

    #[test]
    fn complete_record_counts() {
        let t = "### Test Results — 2026-01-02 10:00\n- Command: npx playwright test login\n- Tested: abc1234, SIT\n- Passed IDs: [TC-0001], TS-0002\n- Failed tests: [TC-0003]\n- Not run: [TC-0004] skipped\n";
        assert_eq!(sorted(t), ["TC-0001", "TS-0002"]);
    }

    #[test]
    fn record_without_command_or_revision_is_no_evidence() {
        for t in [
            "### Test Results\n- Passed IDs: [TC-0001]\n",
            "### Test Results\n- Command: npm test\n- Passed IDs: [TC-0001]\n",
            "### Test Results\n- Command:\n- Tested: abc1234\n- Passed IDs: [TC-0001]\n",
            "### Test Results\n- Command: [exact command]\n- Tested: [commit]\n- Passed IDs: [TC-0001]\n",
            // the command belongs to another record
            "### Test Results\n- Command: npm test\n- Tested: abc1234\n### Test Results\n- Passed IDs: [TC-0001]\n",
            "- [x] [TC-0001] PASS\n",
        ] {
            assert!(sorted(t).is_empty(), "{t}");
        }
    }

    #[test]
    fn newest_record_wins() {
        let rec = |line: &str| format!("### Test Results\n- Command: npm test\n- Tested: abc1234\n{line}\n");
        let pass = rec("- Passed IDs: [TC-0001]");
        assert!(sorted(&(pass.clone() + &rec("- Failed tests: [TC-0001] login"))).is_empty());
        assert!(sorted(&(pass.clone() + &rec("- Not run: [TC-0001] skipped"))).is_empty());
        assert!(sorted(&(pass.clone() + &rec("- Blocked: [TC-0001]: no test user"))).is_empty());
        assert_eq!(sorted(&(rec("- Failed tests: [TC-0001]") + &pass)), ["TC-0001"]);
        // in one record, a failure beats a pass whatever the line order
        assert!(sorted(&rec("- Failed tests: [TC-0001]\n- Passed IDs: [TC-0001]")).is_empty());
    }
}

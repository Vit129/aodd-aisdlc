use serde_json::json;
use std::path::Path;

use crate::{auditor_readonly, paths, secret_read_guard, subagent_rules, transcript_signals};

#[test]
fn paths_session_id_formats() {
    assert_eq!(
        paths::session_id(Path::new("/tmp/brain/abcdef12-3456/.system_generated/logs/transcript.jsonl")),
        "abcdef12"
    );
    assert_eq!(
        paths::session_id(Path::new("/tmp/sessions/rollout-2026-11-30-12345678.jsonl")),
        "12345678"
    );
    assert_eq!(
        paths::session_id(Path::new("/tmp/98765432-abcd.jsonl")),
        "98765432"
    );
}

#[test]
fn paths_sanitize_and_sha1() {
    assert_eq!(paths::sanitize_id("a/b:c d"), "a_b_c_d");
    // marker files built from a payload session_id stay inside their state dir
    let m = crate::coding_rules_gate::marker("../../etc/x", "read");
    assert!(!m.to_string_lossy().contains("../"), "{m:?}");
    let m = crate::code_search_guard::marker("../../etc/x", std::path::Path::new("/r"), "searched");
    assert!(!m.to_string_lossy().contains("../"), "{m:?}");
    assert_eq!(
        paths::sha1_hex(b"hello"),
        "aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d"
    );
}

struct TestDir(std::path::PathBuf);
impl TestDir {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!("aodd-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn paths_project_resolves_linked_worktree_via_commondir() {
    let t = TestDir::new("wt-commondir");
    let repo = t.path().join("myrepo");
    std::fs::create_dir_all(repo.join(".git/worktrees/feat-x")).unwrap();
    std::fs::write(repo.join(".git/worktrees/feat-x/commondir"), "../..\n").unwrap();
    let wt = repo.join(".kouen-worktrees/feat-x");
    std::fs::create_dir_all(wt.join("sub/dir")).unwrap();
    std::fs::write(wt.join(".git"), "gitdir: ../../.git/worktrees/feat-x\n").unwrap();
    assert_eq!(paths::project(Some(&wt.join("sub/dir"))), "myrepo");
}

#[test]
fn paths_project_resolves_external_worktree_without_commondir() {
    let t = TestDir::new("wt-external");
    let repo = t.path().join("myrepo");
    std::fs::create_dir_all(repo.join(".git/worktrees/ext")).unwrap();
    let wt = t.path().join("ext-wt");
    std::fs::create_dir_all(&wt).unwrap();
    std::fs::write(
        wt.join(".git"),
        format!("gitdir: {}/.git/worktrees/ext\r\n", repo.display()),
    )
    .unwrap();
    assert_eq!(paths::project(Some(&wt)), "myrepo");
}

#[test]
fn paths_project_keeps_submodule_name() {
    let t = TestDir::new("wt-submodule");
    let repo = t.path().join("myrepo");
    std::fs::create_dir_all(repo.join(".git/modules/mysub")).unwrap();
    let sub = repo.join("vendor/mysub");
    std::fs::create_dir_all(sub.join("src")).unwrap();
    std::fs::write(sub.join(".git"), "gitdir: ../../.git/modules/mysub\n").unwrap();
    assert_eq!(paths::project(Some(&sub)), "mysub");
    assert_eq!(paths::project(Some(&sub.join("src"))), "mysub");
}

#[test]
fn paths_project_falls_back_on_malformed_git_file() {
    let t = TestDir::new("wt-malformed");
    let bad = t.path().join("badwt");
    std::fs::create_dir_all(&bad).unwrap();
    std::fs::write(bad.join(".git"), "not-gitdir\n").unwrap();
    assert_eq!(paths::project(Some(&bad)), "badwt");
    std::fs::write(bad.join(".git"), "").unwrap();
    assert_eq!(paths::project(Some(&bad)), "badwt");
}

#[test]
fn auditor_readonly_rules() {
    unsafe {
        std::env::set_var("AODD_AUDITOR", "1");
    }
    assert!(auditor_readonly::decide(&json!({"tool_name": "Edit"})).is_some());
    assert!(auditor_readonly::decide(&json!({
        "tool_name": "Bash",
        "tool_input": {"command": "grep \"rm \" x.txt"}
    })).is_none());
    assert!(auditor_readonly::decide(&json!({
        "tool_name": "Bash",
        "tool_input": {"command": "git tag -l"}
    })).is_none());
    assert!(auditor_readonly::decide(&json!({
        "tool_name": "Bash",
        "tool_input": {"command": "rm -rf tmp"}
    })).is_some());
    let denied = |c: &str| auditor_readonly::decide(&json!({"tool_name": "Bash", "tool_input": {"command": c}})).is_some();
    // bypasses found in the 2026-12-08 audit
    assert!(denied("echo x 1> notes.md"), "fd redirect");
    assert!(denied("git -C /repo commit -m x"), "git -C");
    assert!(denied("git -c user.name=x commit -m y"), "git -c");
    assert!(denied("sh -c 'echo x > f'"), "sh -c");
    assert!(denied("git --git-dir=/repo/.git commit -m x"), "--git-dir=");
    assert!(denied("git -C/repo commit -m x"), "-C attached");
    assert!(denied("git --no-pager -C /repo push"), "other global flags");
    assert!(denied("bash --login -c 'rm -rf tmp'"), "long option before -c");
    assert!(denied("sh -o errexit -c 'rm -rf tmp'"), "option with value before -c");
    assert!(denied("bash -lc \"rm -rf tmp\""), "bash -lc");
    // still allowed
    assert!(!denied("ls 2>/dev/null"));
    assert!(!denied("cmd 2>&1 | head"));
    assert!(!denied("git -C /repo log --oneline"));
    assert!(!denied("git --no-pager -C /repo log --oneline"));
    assert!(!denied("git --git-dir=/repo/.git status"));
    assert!(!denied("bash -c 'grep x file'"));
    for c in [
        "git cherry-pick abc", "git revert HEAD", "git am x.patch", "git apply x.patch",
        "git update-ref refs/heads/x HEAD", "git worktree add ../x", "git worktree remove ../x",
        "git mv a b", "git branch new-name", "git -C /repo branch new-name HEAD~1",
        "git branch \"quoted\"", "git branch -m a b", "bash -c \"git branch 'new-branch'\"", "sh -c 'git branch \"new-branch\"'", "git branch --set-upstream-to=origin/x",
        "bash -c 'git branch new-name'", "grep -l x . | xargs rm", "grep x f > out", "find . -exec rm {} ;",
    ] {
        assert!(denied(c), "expected deny: {c}");
    }
    for c in [
        "git tag -v v1.0.0", "grep rm README.md", "grep -rn \"x\" mv.txt", "rg touch src", "git grep rm",
        "bash -c 'grep rm README.md'", "git branch", "git branch -a", "git branch -vv", "git branch --list 'feat/*'",
        "git branch --contains HEAD", "git branch --merged main", "git branch --show-current",
        "git branch --sort=-committerdate --format '%(refname)'", "bash -c 'git branch'", "bash -c \"git branch -a\" 2>&1", "bash -c \"git branch --list 'feat/*'\"",
        "git worktree list", "git log --oneline 2>&1 | grep revert",
    ] {
        assert!(!denied(c), "expected allow: {c}");
    }
    unsafe {
        std::env::remove_var("AODD_AUDITOR");
    }
    assert!(auditor_readonly::decide(&json!({"tool_name": "Edit"})).is_none());
}

#[test]
fn secret_read_guard_masking_and_levels() {
    let dir = std::env::temp_dir().join("aodd_hooks_rs_test_srg");
    let _ = std::fs::create_dir_all(&dir);
    let env_file = dir.join(".env");
    std::fs::write(&env_file, "API_KEY=\"sk-ant-1234567890abcdefghij1234\"\nMAX_TOKENS=4096\n").unwrap();
    assert_eq!(
        secret_read_guard::secret_level(&env_file.to_string_lossy()),
        Some("hard")
    );
    let masked = secret_read_guard::mask("API_KEY=\"sk-ant-1234567890abcdefghij1234\"\nMAX_TOKENS=4096\n");
    assert!(masked.contains("API_KEY=\"***\""));
    assert!(masked.contains("MAX_TOKENS=4096"));
    assert!(!masked.contains("sk-ant-"));

    let py_file = dir.join("app.py");
    std::fs::write(&py_file, "secret = 'x'\n").unwrap();
    assert_eq!(secret_read_guard::secret_level(&py_file.to_string_lossy()), None);
    for name in ["antigravity-oauth-token", "oauth_token.json", "mcp_config.json"] {
        assert_eq!(secret_read_guard::secret_level(&dir.join(name).to_string_lossy()), Some("hard"), "{name}");
    }
    assert_eq!(secret_read_guard::secret_level(&dir.join("tokenizer.rs").to_string_lossy()), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn subagent_rules_emits_context() {
    unsafe {
        std::env::remove_var("SUBAGENT_RULES");
        std::env::remove_var("SUBAGENT_RULES_MATCH");
    }
    let out = subagent_rules::decide(&json!({"agent_type": "Explore"})).unwrap();
    let ctx = out["hookSpecificOutput"]["additionalContext"].as_str().unwrap();
    assert!(ctx.contains("AODD rules for this subagent"));
}

#[test]
fn transcript_scan_detects_signals() {
    let dir = std::env::temp_dir().join("aodd_hooks_rs_test_scn");
    let _ = std::fs::create_dir_all(&dir);
    let tr = dir.join("tr.jsonl");
    let lines = [
        json!({"type": "user", "message": {"content": "that is wrong, stop doing that"}}).to_string(),
        json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "Bash", "input": {"command": "git commit -m 'fix: bug'"}}]}}).to_string(),
    ];
    std::fs::write(&tr, lines.join("\n")).unwrap();
    let (n, written, signals, _loaded) = transcript_signals::scan(&tr, 0);
    assert_eq!(n, 1);
    assert!(!written);
    assert_eq!(signals, vec!["1 user correction(s)", "fix commit"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn agy_payload_translation() {
    let p = crate::agy::to_claude_payload(&json!({
        "conversationId": "c1",
        "workspacePaths": ["/w"],
        "toolCall": {"name": "run_command", "args": {"CommandLine": "ls"}}
    }));
    assert_eq!(p["tool_name"], "Bash");
    assert_eq!(p["tool_input"]["command"], "ls");
    assert_eq!(p["session_id"], "c1");
    assert_eq!(p["cwd"], "/w");
    assert_eq!(p["stop_hook_active"], false);

}

#[test]
fn agy_pre_response_drops_additional_context() {
    let advice = json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "additionalContext": "dirty-branch-switch-guard (advice, not a block): uncommitted files"
        }
    });
    let out = crate::agy::pre_response(Some(&advice));
    assert_eq!(out, json!({"decision": "allow"}));
    assert!(out.get("additionalContext").is_none());
    assert!(out.get("systemMessage").is_none());

    let deny = json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason": "secret access denied"
        }
    });
    assert_eq!(
        crate::agy::pre_response(Some(&deny)),
        json!({"decision": "deny", "reason": "secret access denied"})
    );
    assert_eq!(crate::agy::pre_response(None), json!({"decision": "allow"}));
}

fn agent_call(model: Option<&str>, prompt: &str, agent_id: Option<&str>) -> serde_json::Value {
    let mut ti = json!({"prompt": prompt});
    if let Some(m) = model {
        ti["model"] = json!(m);
    }
    let mut p = json!({"tool_name": "Agent", "tool_input": ti});
    if let Some(a) = agent_id {
        p["agent_id"] = json!(a);
    }
    p
}

#[test]
fn ops_model_guard() {
    use crate::delegation_nudge::decide_ops_model as d;
    assert!(d(&agent_call(Some("sonnet"), "bump version then gh release create v1", None)).is_some());
    assert!(d(&agent_call(None, "run git push origin main", None)).is_some());
    assert!(d(&agent_call(Some("opus"), "npm run release", None)).is_some());
    assert!(d(&agent_call(Some("haiku"), "gh release create v1", None)).is_none());
    assert!(d(&agent_call(Some("sonnet"), "gh pr merge 5 [model-override: user]", None)).is_none());
    assert!(d(&agent_call(Some("sonnet"), "refactor the parser and add tests", None)).is_none());
    assert!(d(&agent_call(Some("sonnet"), "gh release create v1", Some("sub-1"))).is_none());
    assert!(d(&json!({"tool_name": "Bash", "tool_input": {"prompt": "git push"}})).is_none());
}

/// TC-MPS-24: the git/release guard names the small-tier model from the policy file.
#[test]
fn ops_deny_names_policy_models() {
    use crate::delegation_nudge::decide_ops_model as d;
    let reason = d(&agent_call(Some("sonnet"), "gh release create v1", None)).unwrap();
    assert!(reason.contains("go to haiku") && reason.contains("(sonnet)") && reason.contains("[model-override: user]"), "{reason}");
}

#[test]
fn pick_reads_work_tier_and_model() {
    let p = json!({"schema": 1, "work": {"read": {"tier": "small", "effort": "high"}}, "tools": {"claude": {"small": "tiny"}}});
    let got = crate::models::pick_from(&p, "claude", "read").unwrap();
    assert_eq!((got.model.as_str(), got.effort.as_str()), ("tiny", "high"));
    assert!(crate::models::pick_from(&p, "codex", "read").is_none());
    assert!(crate::models::pick_from(&p, "claude", "nope").is_none());
}

#[test]
fn repo_policy_matches_the_tables() {
    for (tool, work, model, effort) in [("claude", "read", "haiku", "medium"), ("claude", "command", "haiku", "low"), ("claude", "code-complex", "sonnet", "high"), ("claude", "plan", "opus", "medium"), ("codex", "read", "luna", "medium")] {
        let p = crate::models::pick(tool, work).unwrap();
        assert_eq!((p.model.as_str(), p.effort.as_str()), (model, effort), "{tool} {work}");
    }
    assert_eq!(crate::models::tier_model("codex", "middle").as_deref(), Some("terra"));
}

static DONE_GATE_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn done_gate_scopes_items_to_current_project() {
    let _guard = DONE_GATE_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let t = TestDir::new("done-gate-scope");
    let root = t.path();
    let mem = root.join("unified-memory-vault").join("memory-vault");
    let state = root.join("state");
    let reports = root.join("reports");
    std::fs::create_dir_all(&reports).unwrap();

    // 1. Current project vs another project in vault
    let proj_a = root.join("proj-a");
    std::fs::create_dir_all(proj_a.join(".git")).unwrap();
    let prog_a = mem.join("proj-a/plans/feat-a/ai-sdlc-task-progress.md");
    let prog_b = mem.join("proj-b/plans/feat-b/ai-sdlc-task-progress.md");
    std::fs::create_dir_all(prog_a.parent().unwrap()).unwrap();
    std::fs::create_dir_all(prog_b.parent().unwrap()).unwrap();
    std::fs::write(&prog_a, "- [ ] task A\n").unwrap();
    std::fs::write(&prog_b, "- [ ] task B\n").unwrap();

    // 2. Vault repo itself: its own plans included, other project's plans excluded
    let vault_repo = root.join("unified-memory-vault");
    std::fs::create_dir_all(vault_repo.join(".git")).unwrap();
    let prog_vault = mem.join("unified-memory-vault/plans/feat-v/ai-sdlc-task-progress.md");
    std::fs::create_dir_all(prog_vault.parent().unwrap()).unwrap();
    std::fs::write(&prog_vault, "- [ ] task V\n").unwrap();

    // 3. Aliased project (.claude -> claude-workspace)
    let dot_claude = root.join(".claude");
    std::fs::create_dir_all(dot_claude.join(".git")).unwrap();
    let prog_cw = mem.join("claude-workspace/plans/feat-cw/ai-sdlc-task-progress.md");
    std::fs::create_dir_all(prog_cw.parent().unwrap()).unwrap();
    std::fs::write(&prog_cw, "- [ ] task CW\n").unwrap();

    unsafe {
        std::env::set_var("AODD_MEMORY", &mem);
        std::env::set_var("AODD_PLANS", format!("{}/{{project}}/plans", mem.display()));
        std::env::set_var("AODD_PROJECT_ALIASES", ".claude=claude-workspace");
        std::env::set_var("AODD_STATE", &state);
        std::env::remove_var("DONE_GATE_ITEMS");
        std::env::set_var("DONE_GATE_AUDIT", "0");
    }

    // Case 1: proj-a session touches both prog_a and prog_b -> only task A
    let tr1 = root.join("sess1.jsonl");
    let tr1_lines = [
        json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "name": "Read", "input": {"file_path": prog_a}},
            {"type": "tool_use", "name": "Read", "input": {"file_path": prog_b}}
        ]}})
        .to_string(),
    ];
    std::fs::write(&tr1, tr1_lines.join("\n")).unwrap();
    let msg1 = crate::done_gate::decide(
        &json!({"cwd": proj_a, "transcript_path": tr1, "stop_hook_active": false}),
        &reports,
    )
    .expect("expected done-gate message for proj-a");
    assert!(msg1.contains("task A"), "expected task A in: {msg1}");
    assert!(!msg1.contains("task B"), "unexpected task B in: {msg1}");

    // Case 2: vault repo session touches prog_b (another project) and prog_vault -> only task V
    let tr2 = root.join("sess2.jsonl");
    let tr2_lines = [
        json!({"tool_calls": [
            {"name": "read_file", "args": {"Path": prog_b}},
            {"name": "read_file", "args": {"Path": prog_vault}}
        ]})
        .to_string(),
    ];
    std::fs::write(&tr2, tr2_lines.join("\n")).unwrap();
    let msg2 = crate::done_gate::decide(
        &json!({"cwd": vault_repo, "transcript_path": tr2, "stop_hook_active": false}),
        &reports,
    )
    .expect("expected done-gate message for vault repo");
    assert!(msg2.contains("task V"), "expected task V in: {msg2}");
    assert!(!msg2.contains("task B"), "unexpected task B in: {msg2}");

    // Case 3: .claude session touches prog_cw and prog_b -> only task CW
    let tr3 = root.join("sess3.jsonl");
    let tr3_lines = [
        json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "name": "Edit", "input": {"file_path": prog_cw}},
            {"type": "tool_use", "name": "Read", "input": {"file_path": prog_b}}
        ]}})
        .to_string(),
    ];
    std::fs::write(&tr3, tr3_lines.join("\n")).unwrap();
    let msg3 = crate::done_gate::decide(
        &json!({"cwd": dot_claude, "transcript_path": tr3, "stop_hook_active": false}),
        &reports,
    )
    .expect("expected done-gate message for .claude alias");
    assert!(msg3.contains("task CW"), "expected task CW in: {msg3}");
    assert!(!msg3.contains("task B"), "unexpected task B in: {msg3}");

    // Case 4: proj-a session touches ONLY prog_b -> None
    let tr4 = root.join("sess4.jsonl");
    std::fs::write(
        &tr4,
        json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "name": "Read", "input": {"file_path": prog_b}}
        ]}})
        .to_string(),
    )
    .unwrap();
    assert!(
        crate::done_gate::decide(
            &json!({"cwd": proj_a, "transcript_path": tr4, "stop_hook_active": false}),
            &reports,
        )
        .is_none()
    );
}

#[test]
fn done_gate_keeps_default_plans_when_aodd_plans_unset() {
    let _guard = DONE_GATE_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let t = TestDir::new("done-gate-default-plans");
    let root = t.path();
    let aodd_home = root.join(".aodd");
    let state = root.join("state");
    let reports = root.join("reports");
    std::fs::create_dir_all(&reports).unwrap();

    let proj = root.join("proj");
    std::fs::create_dir_all(proj.join(".git")).unwrap();
    let prog = aodd_home.join("plans/feat-default/ai-sdlc-task-progress.md");
    std::fs::create_dir_all(prog.parent().unwrap()).unwrap();
    std::fs::write(&prog, "- [ ] default plan task\n").unwrap();

    unsafe {
        std::env::set_var("AODD_HOME", &aodd_home);
        std::env::remove_var("AODD_PLANS");
        std::env::remove_var("AODD_MEMORY");
        std::env::set_var("AODD_STATE", &state);
        std::env::remove_var("DONE_GATE_ITEMS");
        std::env::set_var("DONE_GATE_AUDIT", "0");
    }

    let tr = root.join("sess.jsonl");
    std::fs::write(
        &tr,
        json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "name": "Read", "input": {"file_path": prog}}
        ]}})
        .to_string(),
    )
    .unwrap();

    let msg = crate::done_gate::decide(
        &json!({"cwd": proj, "transcript_path": tr, "stop_hook_active": false}),
        &reports,
    )
    .expect("expected done-gate message when AODD_PLANS is unset");
    assert!(
        msg.contains("default plan task"),
        "expected default plan task in: {msg}"
    );
}

#[test]
fn done_gate_reminds_once_when_code_edited_without_progress_file() {
    let _guard = DONE_GATE_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let t = TestDir::new("done-gate-no-progress");
    let root = t.path();
    let state = root.join("state");
    let reports = root.join("reports");
    std::fs::create_dir_all(&reports).unwrap();

    let proj = root.join("proj");
    std::fs::create_dir_all(proj.join(".git")).unwrap();

    unsafe {
        std::env::set_var("AODD_STATE", &state);
        std::env::remove_var("DONE_GATE_ITEMS");
        std::env::set_var("DONE_GATE_AUDIT", "0");
    }

    // The edited file is a fixed path outside the temp dir: done-gate ignores scratch edits under /tmp/
    // (NOT_WORK_RE), and temp_dir() is /tmp on Linux, so a temp-dir path passed on macOS only.
    // 1. Code edit without progress file -> reminds once, then silent on repeat
    let tr_code = root.join("sess-code.jsonl");
    std::fs::write(
        &tr_code,
        json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "name": "Edit", "input": {"file_path": "/work/proj/src/lib.rs"}}
        ]}})
        .to_string(),
    )
    .unwrap();
    let msg = crate::done_gate::decide(
        &json!({"cwd": proj, "transcript_path": tr_code, "stop_hook_active": false}),
        &reports,
    )
    .expect("expected done-gate reminder when code edited without progress file");
    assert!(msg.contains("progress file"), "unexpected msg: {msg}");
    assert!(
        crate::done_gate::decide(
            &json!({"cwd": proj, "transcript_path": tr_code, "stop_hook_active": false}),
            &reports,
        )
        .is_none(),
        "expected reminder to fire only once per session"
    );

    // 2. Doc-only session -> None
    let tr_doc = root.join("sess-doc.jsonl");
    std::fs::write(
        &tr_doc,
        json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "name": "Edit", "input": {"file_path": proj.join("README.md")}}
        ]}})
        .to_string(),
    )
    .unwrap();
    assert!(
        crate::done_gate::decide(
            &json!({"cwd": proj, "transcript_path": tr_doc, "stop_hook_active": false}),
            &reports,
        )
        .is_none()
    );

    // 3. Config-only session -> None
    let tr_cfg = root.join("sess-cfg.jsonl");
    std::fs::write(
        &tr_cfg,
        json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "name": "Write", "input": {"file_path": proj.join("config.yaml")}}
        ]}})
        .to_string(),
    )
    .unwrap();
    assert!(
        crate::done_gate::decide(
            &json!({"cwd": proj, "transcript_path": tr_cfg, "stop_hook_active": false}),
            &reports,
        )
        .is_none()
    );

    // 4. Code edit WITH checked progress file -> None
    let prog = proj.join("ai-sdlc-task-progress.md");
    std::fs::write(&prog, "- [x] done\n").unwrap();
    let tr_with_prog = root.join("sess-with-prog.jsonl");
    std::fs::write(
        &tr_with_prog,
        json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "name": "Edit", "input": {"file_path": proj.join("app.py")}},
            {"type": "tool_use", "name": "Edit", "input": {"file_path": prog}}
        ]}})
        .to_string(),
    )
    .unwrap();
    assert!(
        crate::done_gate::decide(
            &json!({"cwd": proj, "transcript_path": tr_with_prog, "stop_hook_active": false}),
            &reports,
        )
        .is_none()
    );

    // 5. DONE_GATE_ITEMS=0 silences no-progress reminder too
    let tr_silenced = root.join("sess-silenced.jsonl");
    std::fs::write(
        &tr_silenced,
        json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "name": "Edit", "input": {"file_path": "/work/proj/src/main.rs"}}
        ]}})
        .to_string(),
    )
    .unwrap();
    unsafe {
        std::env::set_var("DONE_GATE_ITEMS", "0");
    }
    let silenced_res = crate::done_gate::decide(
        &json!({"cwd": proj, "transcript_path": tr_silenced, "stop_hook_active": false}),
        &reports,
    );
    unsafe {
        std::env::remove_var("DONE_GATE_ITEMS");
    }
    assert!(
        silenced_res.is_none(),
        "expected DONE_GATE_ITEMS=0 to silence no-progress reminder, got: {silenced_res:?}"
    );
}

#[test]
fn paths_expand_env_path_preserves_utf8() {
    let _guard = DONE_GATE_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        std::env::set_var("AODD_UTF8_TEST", "/tmp/งาน");
    }
    assert_eq!(
        paths::expand_env_path("/tmp/แผน/ไฟล์.md"),
        Path::new("/tmp/แผน/ไฟล์.md")
    );
    assert_eq!(
        paths::expand_env_path("$AODD_UTF8_TEST/แผน/${AODD_UTF8_TEST}/ไฟล์.md"),
        Path::new("/tmp/งาน/แผน//tmp/งาน/ไฟล์.md")
    );
    unsafe {
        std::env::remove_var("AODD_UTF8_TEST");
    }
}

#[test]
fn done_gate_flags_phantom_pass_and_missing_design_doc() {
    let _guard = DONE_GATE_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let t = TestDir::new("done-gate-checks");
    let root = t.path();
    let state = root.join("state");
    let reports = root.join("reports");
    std::fs::create_dir_all(&reports).unwrap();
    let proj = root.join("proj");
    std::fs::create_dir_all(proj.join(".git")).unwrap();
    std::fs::create_dir_all(proj.join("tests")).unwrap();
    std::fs::write(proj.join("tests/a.spec.ts"), "test('[TC-0001] works', () => {});\n").unwrap();
    std::fs::write(proj.join("DESIGN.md"), "# Design\n").unwrap();
    let prog = proj.join("plans/f/ai-sdlc-task-progress.md");
    std::fs::create_dir_all(prog.parent().unwrap()).unwrap();
    std::fs::write(&prog, "- [x] [TC-0001] PASS\n- [x] [TC-0002] PASS\n- [x] [TC-0003] FAIL\n").unwrap();

    unsafe {
        std::env::remove_var("AODD_MEMORY");
        std::env::set_var("AODD_PLANS", proj.join("plans"));
        std::env::set_var("AODD_STATE", &state);
        std::env::set_var("DONE_GATE_AUDIT", "0");
        std::env::remove_var("DONE_GATE_ITEMS");
        std::env::remove_var("DONE_GATE_PHANTOM");
        std::env::remove_var("DONE_GATE_DOCSYNC");
    }

    let audit = prog.with_file_name("qa-audit.md");
    let record = "### Test Results\n- Command: npm test\n- Tested: abc1234\n- Passed IDs: [TC-0001], [TC-0002]\n";
    std::fs::write(&audit, record).unwrap();

    // Phantom PASS through the full hook: TC-0002 has no test, TC-0001 does, TC-0003 is FAIL.
    let tr = root.join("sess.jsonl");
    std::fs::write(
        &tr,
        json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "name": "Edit", "input": {"file_path": prog}}
        ]}})
        .to_string(),
    )
    .unwrap();
    let call = json!({"cwd": proj, "transcript_path": tr, "stop_hook_active": false});
    let msg = crate::done_gate::decide(&call, &reports).expect("expected phantom PASS message");
    assert!(msg.contains("TC-0002"), "phantom PASS missing: {msg}");
    assert!(!msg.contains("TC-0001"), "TC-0001 has a test: {msg}");
    assert!(!msg.contains("TC-0003"), "FAIL lines are not PASS: {msg}");
    assert!(crate::done_gate::decide(&call, &reports).is_none(), "raised twice");

    // Doc sync: UI edit without DESIGN.md is flagged; test files and a DESIGN.md edit are not.
    let progs = vec![prog.clone()];
    std::fs::write(proj.join("tests/b.spec.ts"), "test('[TC-0002] ok', () => {});\n").unwrap();

    // Run evidence: a PASS with a test file but no recorded passing run is flagged, once per ID.
    let none = std::collections::HashMap::new();
    assert!(crate::done_gate::verify_checks(&progs, &none, &proj).is_empty());
    std::fs::write(&audit, format!("{record}### Test Results\n- Command: npm test\n- Tested: abc1234\n- Not run: [TC-0002] skipped\n")).unwrap();
    let out = crate::done_gate::verify_checks(&progs, &none, &proj);
    assert_eq!(out.len(), 1, "{out:?}");
    assert!(out[0].contains("no recorded passing run") && out[0].contains("TC-0002"), "{out:?}");
    assert!(!out[0].contains("TC-0001"), "{out:?}");
    std::fs::remove_file(&audit).unwrap();
    let out = crate::done_gate::verify_checks(&progs, &none, &proj);
    assert!(out.len() == 1 && out[0].contains("TC-0001") && out[0].contains("TC-0002"), "{out:?}");
    unsafe { std::env::set_var("DONE_GATE_PHANTOM", "0") };
    assert!(crate::done_gate::verify_checks(&progs, &none, &proj).is_empty());
    unsafe { std::env::remove_var("DONE_GATE_PHANTOM") };
    std::fs::write(&audit, record).unwrap();

    let mut edited = std::collections::HashMap::new();
    edited.insert("/w/proj/src/App.tsx".to_string(), String::new());
    let out = crate::done_gate::verify_checks(&progs, &edited, &proj);
    assert_eq!(out.len(), 1, "{out:?}");
    assert!(out[0].contains("DESIGN.md not updated"), "{out:?}");
    edited.insert("/w/proj/DESIGN.md".to_string(), String::new());
    assert!(crate::done_gate::verify_checks(&progs, &edited, &proj).is_empty());
    let mut only_tests = std::collections::HashMap::new();
    only_tests.insert("/w/proj/tests/login.spec.tsx".to_string(), String::new());
    assert!(crate::done_gate::verify_checks(&progs, &only_tests, &proj).is_empty());
    unsafe { std::env::set_var("DONE_GATE_DOCSYNC", "0") };
    assert!(crate::done_gate::verify_checks(&progs, &edited, &proj).is_empty());
    unsafe { std::env::remove_var("DONE_GATE_DOCSYNC") };
}

#[test]
fn done_gate_counts_pass_lines_and_real_test_files_only() {
    let _guard = DONE_GATE_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let t = TestDir::new("done-gate-ids");
    let proj = t.path().join("proj");
    let write = |rel: &str, body: &str| {
        let p = proj.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, body).unwrap();
        p
    };
    unsafe {
        std::env::remove_var("DONE_GATE_PHANTOM");
        std::env::remove_var("DONE_GATE_DOCSYNC");
    }
    // one test file per supported naming, each holding one ID
    let tests = [
        "tests/a.rs", "src/tests.rs", "pkg/test_a.py", "pkg/a_test.py", "Tests/AppTests/A.swift",
        "Sources/LoginTests.swift", "go/a_test.go", "app/src/test/java/A.java", "app/LoginTest.kt",
        "web/a.spec.ts", "web/a.cy.ts", "features/a.feature",
    ];
    let mut lines = String::new();
    for (i, rel) in tests.iter().enumerate() {
        write(rel, &format!("// [TC-{:04}]\n", i + 1));
        lines.push_str(&format!("- [x] [TC-{:04}] PASS\n", i + 1));
    }
    write("src/lib.rs", "#[cfg(test)]\nmod t { /* [TC-0100] */ }\n");
    lines.push_str("- [x] [TC-0100] PASS\n");
    // IDs only in product code or exported data are not tests
    for (id, rel, body) in [
        (101, "Sources/A.swift", "import Testing\n"),
        (102, "Sources/B.swift", "  @Test func b() {}\n"),
        (103, "Sources/C.swift", "import XCTest\n"),
    ] {
        write(rel, &format!("{body}// [TC-{id:04}]\n"));
        lines.push_str(&format!("- [x] [TC-{id:04}] PASS\n"));
    }
    write("tests/cases.json", "{\"id\": \"[TC-0203]\"}\n");
    write("tests/cases.yaml", "id: '[TC-0204]'\n");
    lines.push_str("- [x] [TC-0203] PASS\n- [x] [TC-0204] PASS\n");
    lines.push_str("- [ ] [TC-0303] NOT PASSED\n- [ ] [TC-0304] DID NOT PASS\n- [ ] [TC-0305] didn't PASS\n");
    write("src/app.py", "# [TC-0200]\n");
    write("tests/test-scenario/export.csv", "[TC-0201]\n");
    write("src/Audit.java", "// [TC-0202]\n");
    lines.push_str("- [x] [TC-0200] PASS\n- [x] [TC-0201] PASS\n- [x] [TC-0202] PASS\n");
    lines.push_str("- [x] [TC-0300] PASS (was FAIL, fixed)\n- [ ] [TC-0301] BYPASSED\n- [ ] [TC-0302] FAIL, PASS expected\n");
    let prog = write("plans/ai-sdlc-task-progress.md", &lines);

    let out = crate::done_gate::verify_checks(&[prog], &std::collections::HashMap::new(), &proj);
    let listed = out.join("\n");
    let ids: Vec<&str> = listed.split("ID: ").nth(1).unwrap_or("").split(" (").next().unwrap_or("").split(", ").collect();
    assert_eq!(ids, ["TC-0203", "TC-0204", "TC-0200", "TC-0201", "TC-0202", "TC-0300"], "{listed}");

    // DOCSYNC: a SwiftUI view counts as UI, other Swift does not
    write("DESIGN.md", "# d\n");
    let view = write("Sources/V.swift", "import SwiftUI\nstruct V: View { var body: some View { Text(\"a\") } }\n");
    let model = write("Sources/M.swift", "import Foundation\nstruct M { let id: Int }\n");
    let edits = |p: &std::path::Path| std::collections::HashMap::from([(p.to_string_lossy().into_owned(), String::new())]);
    assert!(crate::done_gate::verify_checks(&[], &edits(&model), &proj).is_empty());
    assert_eq!(crate::done_gate::verify_checks(&[], &edits(&view), &proj).len(), 1);
}

#[test]
fn done_gate_counts_notebook_edit_as_an_edit() {
    let _guard = DONE_GATE_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let t = TestDir::new("done-gate-notebook");
    let proj = t.path().join("proj");
    std::fs::create_dir_all(proj.join(".git")).unwrap();
    unsafe {
        std::env::remove_var("AODD_MEMORY");
        std::env::set_var("AODD_PLANS", proj.join("plans"));
        std::env::set_var("AODD_STATE", t.path().join("state"));
        std::env::set_var("DONE_GATE_AUDIT", "0");
        std::env::remove_var("DONE_GATE_ITEMS");
    }
    let tr = t.path().join("sess.jsonl");
    std::fs::write(
        &tr,
        json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "name": "NotebookEdit", "input": {"notebook_path": "/w/proj/a.ipynb"}}
        ]}})
        .to_string(),
    )
    .unwrap();
    let msg = crate::done_gate::decide(&json!({"cwd": proj, "transcript_path": tr}), &t.path().join("reports"));
    unsafe {
        std::env::remove_var("AODD_PLANS");
        std::env::remove_var("AODD_STATE");
        std::env::remove_var("DONE_GATE_AUDIT");
    }
    assert!(msg.is_some_and(|m| m.contains("no ai-sdlc-task-progress.md")));
}

#[test]
fn code_search_guard_modes() {
    let _guard = DONE_GATE_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let t = TestDir::new("search-guard-modes");
    let proj = t.path().join("proj");
    std::fs::create_dir_all(proj.join(".git")).unwrap();
    let fake_claude = t.path().join("claude");
    let legacy_script = fake_claude.join("scripts/lib/project_search.py");
    std::fs::create_dir_all(legacy_script.parent().unwrap()).unwrap();
    std::fs::write(&legacy_script, "# stub\n").unwrap();

    let run = |mode: Option<&str>, index_cmd: Option<&str>, graph_bin: Option<&str>, backend: Option<&str>, sid: &str| {
        unsafe {
            std::env::set_var("AODD_SEARCH_GUARD_STATE", t.path().join("state"));
            std::env::set_var("CLAUDE_HOME", &fake_claude);
            std::env::remove_var("AODD_SEARCH_CLI");
            match mode {
                Some(v) => std::env::set_var("AODD_SEARCH_GUARD", v),
                None => std::env::remove_var("AODD_SEARCH_GUARD"),
            }
            match index_cmd {
                Some(v) => std::env::set_var("AODD_INDEX_CMD", v),
                None => std::env::remove_var("AODD_INDEX_CMD"),
            }
            match graph_bin {
                Some(v) => std::env::set_var("AODD_CODE_GRAPH_BIN", v),
                None => std::env::remove_var("AODD_CODE_GRAPH_BIN"),
            }
            match backend {
                Some(v) => std::env::set_var("CODE_SEARCH_BACKEND", v),
                None => std::env::remove_var("CODE_SEARCH_BACKEND"),
            }
        }
        let out = crate::code_search_guard::decide_pre(&json!({
            "cwd": proj,
            "session_id": sid,
            "tool_name": "Grep",
            "tool_input": {"pattern": "foo"},
        }));
        unsafe {
            std::env::remove_var("AODD_SEARCH_GUARD_STATE");
            std::env::remove_var("CLAUDE_HOME");
            std::env::remove_var("AODD_SEARCH_GUARD");
            std::env::remove_var("AODD_INDEX_CMD");
            std::env::remove_var("AODD_CODE_GRAPH_BIN");
            std::env::remove_var("CODE_SEARCH_BACKEND");
        }
        out
    };

    // auto (unset) with no index cmd or graph bin -> silent even if legacy project_search.py exists
    assert!(run(None, None, None, None, "s1").is_none());
    assert!(run(Some("auto"), None, None, None, "s2").is_none());
    // off and 0 -> silent even with AODD_INDEX_CMD
    assert!(run(Some("off"), Some("true"), None, None, "s3").is_none());
    assert!(run(Some("0"), Some("true"), None, None, "s4").is_none());
    // auto with CODE_SEARCH_BACKEND=none -> silent even with AODD_INDEX_CMD / AODD_CODE_GRAPH_BIN
    assert!(run(None, Some("true"), Some("/bin/true"), Some("none"), "s5").is_none());
    // auto with AODD_INDEX_CMD -> advises
    assert!(run(None, Some("true"), None, None, "s6").is_some());
    // auto with AODD_CODE_GRAPH_BIN -> advises
    assert!(run(Some("auto"), None, Some("/bin/true"), None, "s7").is_some());
    // on / 1 -> preserves legacy project_search.py fallback
    assert!(run(Some("on"), None, None, None, "s8").is_some());
    assert!(run(Some("1"), None, None, None, "s9").is_some());
}

#[test]
fn compact_guard_lifecycle_and_fail_open() {
    let _guard = DONE_GATE_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let t = TestDir::new("compact-guard");
    let tr = t.path().join("transcript.jsonl");
    let write_usage = |input: u64, create: u64, read: u64| {
        let prev = json!({"type": "assistant", "message": {"usage": {"input_tokens": 250000, "cache_creation_input_tokens": 200000, "cache_read_input_tokens": 0}}});
        let last = json!({"type": "assistant", "message": {"usage": {"input_tokens": input, "cache_creation_input_tokens": create, "cache_read_input_tokens": read}}});
        let trailing = json!({"type": "progress", "note": "no usage here"});
        std::fs::write(&tr, format!("{prev}\n{last}\n{trailing}\n")).unwrap();
    };

    unsafe {
        std::env::set_var("AODD_STATE", t.path().join("state"));
        std::env::set_var("AODD_COMPACT_WARN_TOKENS", "100000");
    }
    let payload = |sid: &str, path: &std::path::Path| {
        json!({"session_id": sid, "transcript_path": path})
    };

    // Below threshold (uses latest turn only, NOT sum with prev 450k) -> silent
    write_usage(10_000, 20_000, 30_000);
    assert!(crate::compact_guard::decide(&payload("s1", &tr)).is_none());

    // At/above threshold -> emits once with token count and rules/compact.md pointer
    write_usage(40_000, 10_000, 50_000);
    let msg = crate::compact_guard::decide(&payload("s1", &tr)).expect("should warn");
    assert!(msg.contains("100000"), "{msg}");
    assert!(msg.contains("rules/compact.md"), "{msg}");
    assert!(msg.contains("/compact"), "{msg}");

    // Second call at/above threshold -> suppressed
    write_usage(45_000, 10_000, 60_000);
    assert!(crate::compact_guard::decide(&payload("s1", &tr)).is_none());

    // Post-compaction drop (< threshold / 2 = 50_000) resets warned
    write_usage(10_000, 10_000, 20_000);
    assert!(crate::compact_guard::decide(&payload("s1", &tr)).is_none());

    // Next spike fires again
    write_usage(50_000, 30_000, 40_000);
    assert!(crate::compact_guard::decide(&payload("s1", &tr)).is_some());

    // AODD_COMPACT_WARN_TOKENS=0 disables
    unsafe { std::env::set_var("AODD_COMPACT_WARN_TOKENS", "0"); }
    assert!(crate::compact_guard::decide(&payload("s2", &tr)).is_none());
    unsafe { std::env::set_var("AODD_COMPACT_WARN_TOKENS", "100000"); }

    // Missing / malformed / empty session_id fail open silently
    assert!(crate::compact_guard::decide(&payload("s3", &t.path().join("missing.jsonl"))).is_none());
    let bad = t.path().join("bad.jsonl");
    std::fs::write(&bad, "not json\n{also broken\n").unwrap();
    assert!(crate::compact_guard::decide(&payload("s4", &bad)).is_none());
    assert!(crate::compact_guard::decide(&payload("", &tr)).is_none());

    unsafe {
        std::env::remove_var("AODD_STATE");
        std::env::remove_var("AODD_COMPACT_WARN_TOKENS");
    }
}

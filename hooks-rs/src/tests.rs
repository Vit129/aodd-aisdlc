use serde_json::json;
use std::path::Path;

use crate::{auditor_readonly, paths, secret_read_guard, skill_capture_nudge, subagent_rules};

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
fn skill_capture_scan_detects_signals() {
    let dir = std::env::temp_dir().join("aodd_hooks_rs_test_scn");
    let _ = std::fs::create_dir_all(&dir);
    let tr = dir.join("tr.jsonl");
    let lines = [
        json!({"type": "user", "message": {"content": "that is wrong, stop doing that"}}).to_string(),
        json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "Bash", "input": {"command": "git commit -m 'fix: bug'"}}]}}).to_string(),
    ];
    std::fs::write(&tr, lines.join("\n")).unwrap();
    let (n, written, signals, _loaded) = skill_capture_nudge::scan(&tr, 0);
    assert_eq!(n, 1);
    assert!(!written);
    assert_eq!(signals, vec!["1 user correction(s)", "fix commit"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn agy_payload_translation_and_scan() {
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

    let f = std::env::temp_dir().join(format!("agy-scan-{}.jsonl", std::process::id()));
    let mut body = String::from("{\"type\":\"USER_INPUT\",\"content\":\"that is wrong\"}\n");
    for i in 0..3 {
        body += &format!("{{\"tool_calls\":[{{\"name\":\"run_command\",\"args\":{{\"CommandLine\":\"echo {i}\"}}}}]}}\n");
    }
    std::fs::write(&f, body).unwrap();
    let (n, written, signals, _) = crate::agy::scan_transcript(&f);
    let _ = std::fs::remove_file(&f);
    assert_eq!((n, written), (3, false));
    assert_eq!(signals, vec!["1 user correction(s)".to_string()]);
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

#[test]
fn done_gate_scopes_items_to_current_project() {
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
fn board_changes_filters_project_and_tracks_cursor() {
    let t = TestDir::new("board-changes");
    let root = t.path();
    let state = root.join("state");
    std::fs::create_dir_all(&state).unwrap();

    let proj_a = root.join("proj-a");
    let dot_claude = root.join(".claude");
    std::fs::create_dir_all(proj_a.join(".git")).unwrap();
    std::fs::create_dir_all(dot_claude.join(".git")).unwrap();

    let log = state.join("board-events.jsonl");
    let ev1 = json!({
        "ts": "2026-12-06T04:00:00Z",
        "action": "update",
        "project": "proj-a",
        "feature": "feat-1",
        "filePath": "proj-a/plans/feat-1/ai-sdlc-task-progress.md",
        "changes": [{"field": "status", "from": "backlog", "to": "in_progress"}]
    });
    let ev2 = json!({
        "ts": "2026-12-06T04:01:00Z",
        "action": "update",
        "project": "proj-b",
        "feature": "feat-2",
        "filePath": "proj-b/plans/feat-2/ai-sdlc-task-progress.md",
        "changes": [{"field": "priority", "from": "", "to": "High"}]
    });
    let ev3 = json!({
        "ts": "2026-12-06T04:02:00Z",
        "action": "create",
        "project": "claude-workspace",
        "feature": "feat-3",
        "filePath": "claude-workspace/plans/feat-3/ai-sdlc-task-progress.md",
        "changes": [{"field": "created", "from": null, "to": {"status": "backlog", "priority": "Very High"}}]
    });
    std::fs::write(&log, format!("{ev1}\n{ev2}\n{ev3}\n")).unwrap();

    unsafe {
        std::env::set_var("AODD_STATE", &state);
        std::env::set_var("AODD_PROJECT_ALIASES", ".claude=claude-workspace");
        std::env::remove_var("BOARD_CHANGE_HOOK");
    }

    let p_a = json!({"cwd": proj_a});
    // 1. proj-a sees only ev1
    let msg1 = crate::board_changes::check(&p_a, "claude").expect("expected alert for proj-a");
    assert!(msg1.contains("feat-1: status backlog -> in_progress"));
    assert!(!msg1.contains("feat-2"));
    assert!(!msg1.contains("feat-3"));

    // 2. Second call with no new events -> None
    assert!(crate::board_changes::check(&p_a, "claude").is_none());

    // 3. Append new proj-a event -> only new event shown
    let ev4 = json!({
        "ts": "2026-12-06T04:03:00Z",
        "action": "update",
        "project": "proj-a",
        "feature": "feat-1",
        "filePath": "proj-a/plans/feat-1/ai-sdlc-task-progress.md",
        "changes": [{"field": "priority", "from": "", "to": "High"}]
    });
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
    writeln!(f, "{ev4}").unwrap();
    let msg2 = crate::board_changes::check(&p_a, "claude").expect("expected alert for new proj-a event");
    assert!(msg2.contains("priority \"\" -> High"));
    assert!(!msg2.contains("backlog -> in_progress"));

    // 4. agy runtime has independent cursor -> sees both ev1 and ev4
    let msg_agy = crate::board_changes::check(&p_a, "agy").expect("expected alert for agy");
    assert!(msg_agy.contains("backlog -> in_progress"));
    assert!(msg_agy.contains("priority \"\" -> High"));

    // 5. Aliased project (.claude -> claude-workspace) sees ev3
    let p_cw = json!({"cwd": dot_claude});
    let msg_cw = crate::board_changes::check(&p_cw, "claude").expect("expected alert for .claude alias");
    assert!(msg_cw.contains("feat-3: created (status=backlog, priority=Very High)"));

    // 6. Disabled via BOARD_CHANGE_HOOK=0
    unsafe {
        std::env::set_var("BOARD_CHANGE_HOOK", "0");
    }
    assert!(crate::board_changes::check(&p_cw, "agy").is_none());
    unsafe {
        std::env::remove_var("BOARD_CHANGE_HOOK");
    }
}

mod agy;
mod auditor_readonly;
mod cli;
mod code_search_guard;
mod coding_rules_gate;
mod common;
mod compact_guard;
mod delegation_nudge;
mod dirty_branch_switch_guard;
mod dispatch;
mod done_gate;
mod memory;
mod models;
mod paths;
mod run_evidence;
mod secret_read_guard;
mod secrets;
mod transcript_signals;
mod subagent_rules;
#[cfg(test)]
mod tests;
mod work_log;

use std::env;
use std::process;

fn main() {
    let args: Vec<String> = env::args().collect();
    let Some(cmd) = args.get(1).map(String::as_str) else {
        eprintln!("usage: aodd-hooks <hook-name> [args...]");
        process::exit(1);
    };
    let rest = &args[2..];
    match cmd {
        "paths" | "_aodd_paths" => process::exit(paths::cli(rest)),
        "dispatch" => dispatch::run(rest),
        "agy" => agy::run(rest),
        "auditor-readonly" => auditor_readonly::run(),
        "subagent-rules" => subagent_rules::run(),
        "delegation-nudge" => delegation_nudge::run(),
        "dirty-branch-switch-guard" => dirty_branch_switch_guard::run(),
        "coding-rules-gate" => coding_rules_gate::run(rest),
        "code-search-guard" => code_search_guard::run(rest),
        "compact-guard" => compact_guard::run(),
        "done-gate" => done_gate::run(),
        "secret-read-guard" => process::exit(secret_read_guard::run(rest)),
        "work-log" => work_log::run(rest),
        // Removed (each feature now closes with a Retro); a no-op so an old registration never blocks.
        "skill-capture-nudge" => {}
        "check-agy-proposal" => process::exit(cli::check_agy_proposal::run(rest)),
        "rea-check" => process::exit(cli::rea_check::run_cli(rest)),
        "secret-scan" => process::exit(cli::secret_scan::run()),
        "memory" => process::exit(memory::run(rest)),
        other => {
            eprintln!("aodd-hooks: unknown subcommand '{other}'");
            process::exit(1);
        }
    }
}

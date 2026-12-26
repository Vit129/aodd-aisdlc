# Product

> Package scope only.

- Overview: [README.md](README.md)
- Structure: [PROJECT_STRUCTURE.md](PROJECT_STRUCTURE.md)
- Architecture: [ARCHITECTURE.md](ARCHITECTURE.md)

## Purpose

AODD and ai-sdlc are installable agent-workflow packages. They provide operating rules, skills, hooks, scripts, and optional modules across Claude Code, Codex, and Antigravity. AODD keeps the human responsible for decisions and requires evidence of completion; an independent audit runs when requested or proposed and approved. ai-sdlc routes changes by kind, preserves Dev and QA responsibilities, and applies two approval gates to Requirement work. Clarification produces an evolving Markdown plan (`plan-<slug>.md`), and Requirement design is approved on an openable HTML mock at Gate 1; delivery can reuse covering scenario results. The governing contract is `rules/ai-sdlc-workflow.md`.

## Product Terms

- **AODD (AI Orchestrator Driven Development):** human decides (`CEO / judge`), main agent orchestrates (`chief-of-staff`), cheap models handle mechanics, independent `auditor` checks Done claims on request, and `advisor` gives second opinions on hard decisions.
- **Triage & Paths:** the gate in `rules/ai-sdlc-workflow.md` classifying requests into `Light`, `Logic`, `Design`, or `Requirement` (only `Requirement` has the 2 approval gates).
- **Long run:** the unattended stretch from the last gate to a draft PR and a running local preview; the user then decides on merge and release (`skills/ai-sdlc/references/long-run.md`).

## Users and interface

The users are people configuring coding agents. The product interface is the installed command-line agent environment: prompts, skills, hooks, and installer options. This repository does not ship a graphical application.

## Supported delivery

- Coding enters the release workflow; non-coding delivery defaults to no version change. An explicit bump request wins.
- Preview installation changes with `./install.sh --dry-run --all --codex` using temporary agent-home paths.
- Run the repository checks with `make start`.
- Install into an agent home only by explicitly running the installer with the intended target and options.

## Out of scope

The package does not make product decisions, publish releases, or install optional schedules unless the user explicitly chooses those actions.

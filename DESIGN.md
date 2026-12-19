# Design

## Interface model

This is a command-line and agent-configuration product. Its interaction surfaces are Markdown instructions, agent skill prompts, hook messages, installer flags, and command output. There is no graphical user interface; visual layout specifications do not apply.

## Interaction principles

- Keep the human in control of consequential decisions and external actions.
- Make stage boundaries and approval points explicit.
- Show evidence for completion claims and preserve failed checks as failures.
- Keep optional modules opt-in and core behavior usable without them.
- Keep previews isolated from real agent homes and production state.

## Model choice

- The user picks models in the agent's own app; instructions only state the tier and effort a job needs.
- A model the user names for a task always wins over the tier.
- A second reviewer, an Orchestrator or an Advisor runs only when the user asks for or approves it. The reviewer may be the same model as the author.
- An unresolved model is a visible warning, never a silent guess at another model.

See [ARCHITECTURE.md](ARCHITECTURE.md#model-selection) for how a tier becomes a model.

## Preview

Use the installer's dry-run mode with temporary home paths. It prints the planned file operations without installing the package. `make start` runs this preview after tests and syntax checks.

## Release gate

The release script runs `make start` on the versioned release commit before it creates or pushes the tag. A failed check stops publication.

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

- The user picks agy models in the app; instructions state only the kind of work, and the policy gives the tier and effort.
- A model or effort the user names for a task always wins over the policy.
- A new model family is a question with the choices listed, never a silent switch. A retired model stops the job with the reason and the choices.

See [ARCHITECTURE.md](ARCHITECTURE.md#model-selection) for how a tier becomes a model.

## Preview

Use the installer's dry-run mode with temporary home paths. It prints the planned file operations without installing the package. `make start` runs this preview after tests and syntax checks.

## Release gate

The release script runs `make start` on the versioned release commit before it creates or pushes the tag. A failed check stops publication.

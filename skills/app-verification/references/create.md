# Create a verify-<app> skill

The reader is an agent that has never seen the app and opens the skill in the middle of another task. Write for that reader.

## 1. Ask the repository first

Answer these from the code, and ask the user only what the code cannot show:

- **Surface:** what does a user touch: web page, command, desktop app, API? Pick the main one and note the others.
- **Run:** the documented start command, ports, environment variables, seed data, sign-in.
- **Drive:** an existing harness (Playwright specs, page objects, terminal scripts) before a new one.
- **Observe:** screenshots, terminal text, response bodies, logs, exit codes, stored data.
- **Isolate:** can two copies run side by side? If not, the skill must refuse to drive a shared one.

If the app does not build or start, report that and stop. Steps written against a broken app are wrong steps.

## 2. Write the skill

Put it where the project keeps its skill source (`_skills/verify-<app>/` with a link per agent, `docs/skill-learning.md` § Project skills). Leave no placeholder. Sections:

| Section | Content |
|---|---|
| Safety | commands and data the run must never touch |
| Launch | exact command from an empty data folder, and the sign that the app is usable, not only that a port answers |
| Doctor | one read-only check: our process, our port, right build, sign-in valid |
| Drive | real selectors and commands from this repository; labels and test IDs before coordinates |
| Evidence | what to capture and the folder it goes to |
| Cleanup | how to stop what the run started while keeping the evidence |

Any helper script is executable, and the skill shows the exact line that runs it.

## 3. Map the features

Create `features/README.md` as an index and one file for each of the 3 to 5 main features, found from routes, commands or menus. Each file says what the feature is, how a user reaches it, how to drive it, which visible result proves it, and known traps.
Mark each feature `proven`, `not run` or `unreachable: <what is missing>`. When the seed data cannot support a journey, record the failure; do not weaken the journey until it passes.

## 4. Run it before handing it over

Follow the new skill from start to end once: launch, doctor, drive one feature, capture, clean up. Then confirm that the evidence is still there. Run cleanup after each failed attempt too. A skill that was never run is a draft, and the report must call it one. If the run used a stand-in for the real target, list every step the stand-in did that the real target will not.

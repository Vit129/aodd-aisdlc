# Drive a terminal app

Use the repository's own harness when it has one. Otherwise run the program in its own `tmux` session, or in a pseudo-terminal when `tmux` is missing (Python's `pty` module, or `pexpect` when it is already installed).

1. Start it in a fresh session with fixed environment variables and window size, in a scratch folder.
2. Capture the screen before touching anything.
3. Send **one** action: text, Enter, an arrow key, Ctrl-C.
4. Wait for specific text on the screen, with a time limit. Do not use a fixed sleep.
5. Capture again, then repeat from step 3.
6. Save the transcript and end the session by its name.

```bash
S="verify-$$"; OUT=".tmp/$S"; mkdir -p "$OUT"
tmux new-session -d -s "$S" -x 120 -y 40 "<command>"
screen() { tmux capture-pane -pt "$S"; }
wait_for() { for _ in $(seq 1 50); do screen | grep -qF -- "$1" && return 0; sleep 0.2; done; echo "timed out: $1" >&2; return 1; }
wait_for "<ready text>" && screen > "$OUT/1-before.txt"
tmux send-keys -t "$S" "<input>" Enter
wait_for "<expected text>" && screen > "$OUT/2-after.txt"
tmux kill-session -t "$S"
```

- The expected text must not appear on the screen before the action, or the wait passes at once and proves nothing.
- A program that exits takes its screen with it. For a short command, capture its output and exit code directly.
- If it hangs, save the screen and the process state before interrupting it.

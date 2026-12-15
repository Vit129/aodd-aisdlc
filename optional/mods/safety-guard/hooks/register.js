// Matches the command text only: an alias or a script that hides `rm` slips past.
// Not a permission system. Pair with permission rules for hard limits.
const RISKY = [
  /\brm\s+(-[a-zA-Z]*[rf][a-zA-Z]*|--recursive|--force)\b/,
  /\bgit\s+reset\s+--hard\b/,
  /\bgit\s+clean\s+-[a-zA-Z]*f/,
  /\bgit\s+push\b.*(--force\b|--force-with-lease|\s-f\b)/,
  /\bgit\s+branch\s+-D\b/,
  /\bgit\s+stash\s+(drop|clear)\b/,
  /\bkubectl\s+delete\b/,
  /\b(drop|truncate)\s+(table|database)\b/i,
]

export function register(on) {
  on('tool.call', { tool: 'Bash' }, async ($, e, next) => {
    if (!RISKY.some((re) => re.test(e.command))) return next(e)
    // Safe default: a dismissed question or a claude -p run refuses the command
    let answer = 'Refuse'
    try {
      answer = await $.ui.ask('Run this command? ' + e.command, ['Run it', 'Refuse'])
    } catch {}
    if (answer !== 'Run it') {
      return { deny: 'The user declined this command. Ask before trying a different approach.' }
    }
    return next(e)
  }).catch(async (_$, _e, next) => ({
    deny: 'The safety guard failed, so this command was not run: ' + next.error.kind,
  }))
}

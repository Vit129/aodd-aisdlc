// Matches the command text only: an alias or a script that hides `rm` slips past.
// Not a permission system. Pair with permission rules for hard limits.
const RISKY = [
  /\brm\s+(-[a-zA-Z]*[rf][a-zA-Z]*|--recursive|--force)\b/,
  /\bgit\s+reset\s+--hard\b/,
  /\bgit\s+clean\s+-[a-zA-Z]*f/,
  /\bgit\s+push\b.*(--force\b|--force-with-lease|\s-f\b)/,
  /\bgit\s+push\b.*\s['"]?\+[\w/.]/,
  /\bgit\s+branch\s+-D\b/,
  /\bgit\s+branch\b(?=.*\s(--delete|-d)\b)(?=.*\s(--force|-f)\b)/,
  /\bgit\s+restore\b(?!.*(--staged|\s-S\b)).*\s\.(?![\w/.-])/,
  /\bgit\s+restore\b(?=.*(--worktree|\s-W\b)).*\s\.(?![\w/.-])/,
  /\bgit\s+checkout\b.*\s\.(?![\w/.-])/,
  /\bgit\s+stash\s+(drop|clear)\b/,
  /\bkubectl\s+delete\b/,
  /\b(drop|truncate)\s+(table|database)\b/i,
]

// Commands whose arguments are text, and filters that only pass text on.
const TEXT_ONLY = /^\s*(\w+=\S*\s+)*(echo|printf|grep|egrep|fgrep|rg|git\s+(commit|log|tag|grep))(\s|$)/
// sort, uniq and less can write a file through an argument, so only plain flags pass for them
const FILTER = /^\s*((head|tail|grep|rg|wc|cat)(\s|$)|(sort|uniq|less)(\s+-[a-np-zA-NP-Z0-9]+)*\s*($|\d*>|&>))/
const REDIRECT = />(?!\s*\/dev\/null|&[\d-])/
// a group's or loop's output can be piped or redirected after its closing word
const COMPOUND = /^\s*(\{|if|for|while|until|case)(\s|$)/
// `git -C dir -c k=v push` -> `git push`
const GIT_OPTIONS = /\bgit\s+(?:(?:(?:-[Cc]|--git-dir|--work-tree)(?:\s+|=)(?:"[^"]*"|'[^']*'|[^\s"';&|])+|--?[a-zA-Z][\w-]*)\s+)+/g

// Split into commands; `bare` is `raw` with quoted text blanked. `$(..)` and backticks are commands too.
function parse(src, i, close, out) {
  let start = i, bare = '', quote = '', depth = 0
  const cut = (end, sep) => {
    out.push({ raw: src.slice(start, end), bare, sep })
    start = end + 1
    bare = ''
  }
  for (; i < src.length; i++) {
    const c = src[i]
    if (c === '\\' && quote !== "'") {
      if (!quote) bare += src.slice(i, i + 2)
      i++
    } else if (quote !== "'" && (src.startsWith('$(', i) || (c === '`' && close !== '`'))) {
      i = parse(src, i + (c === '`' ? 1 : 2), c === '`' ? '`' : ')', out)
    } else if (quote) {
      if (c === quote) quote = '', bare += c
    } else if (c === '"' || c === "'") {
      quote = c
      bare += c
    } else if (c === close && !depth) {
      cut(i, '')
      return i
    } else if (c === '#' && /(^|\s)$/.test(src.slice(0, i))) {
      while (i + 1 < src.length && src[i + 1] !== '\n') i++
    } else if (';|\n()'.includes(c) || (c === '&' && src[i - 1] !== '>' && src[i + 1] !== '>')) {
      if (c === '(') depth++, out.grouped = true
      if (c === ')') depth--
      cut(i, c === '|' && src[i + 1] !== '|' && src[i - 1] !== '|' ? '|' : '')
    } else {
      bare += c
    }
  }
  if (quote || close) out.unbalanced = true
  cut(i, '')
  return i
}

// The strings to match: what can run, not what is only mentioned. Anything unclear stays as written.
function runnable(command) {
  // the usual multi-line commit message: a quoted heredoc is literal text
  const src = command.replace(/(\bgit\b[^\n;&|]*\bcommit\b[^\n;&|]*\s(?:-\w*m|--message)[\s=]*)"\$\(cat <<'(\w+)'\n[\s\S]*?\n\2\s*\)"/g, '$1""')
  if (/<<|[<>]\(/.test(src)) return [src]
  const parts = []
  parse(src, 0, '', parts)
  const grouped = parts.grouped || parts.some((part) => COMPOUND.test(part.bare))
  if (parts.unbalanced || (grouped && parts.some((part) => part.sep === '|' || REDIRECT.test(part.bare)))) return [src]
  return parts.map((part, i) => {
    const bare = part.bare.replace(GIT_OPTIONS, 'git ')
    let textOnly = TEXT_ONLY.test(bare) && !REDIRECT.test(bare)
    for (let j = i; textOnly && parts[j].sep === '|'; j++) {
      textOnly = FILTER.test(parts[j + 1].bare) && !REDIRECT.test(parts[j + 1].bare)
    }
    return textOnly ? bare : part.raw.replace(GIT_OPTIONS, 'git ')
  })
}

export function register(on) {
  on('tool.call', { tool: 'Bash' }, async ($, e, next) => {
    if (!runnable(e.command).some((text) => RISKY.some((re) => re.test(text)))) return next(e)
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

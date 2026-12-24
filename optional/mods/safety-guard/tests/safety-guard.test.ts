import { expect, test } from 'claude-code/testing'

// $.ui.ask reaches the test as an AskUserQuestion tool call; any other tool call is the real Bash
const stub = (choice: string, asked: string[] = []) => ($: unknown, e: any) => {
  if (e.tool !== 'AskUserQuestion') return { result: 'ran' }
  asked.push(e.questions[0].question)
  return { result: { answers: { [e.questions[0].question]: choice } } }
}

test('refuses a risky command when the user picks Refuse', async ($, on) => {
  on('tool.call', stub('Refuse'))
  const r = await $.tool.call({ tool: 'Bash', command: 'rm -rf build' })
  expect(r.deny).toContain('declined')
})

test('runs a risky command when the user picks Run it', async ($, on) => {
  on('tool.call', stub('Run it'))
  const r = await $.tool.call({ tool: 'Bash', command: 'git push origin x --force' })
  expect(r.deny).toBeUndefined()
})

test('lets a safe command through without asking', async ($, on) => {
  const asked: string[] = []
  on('tool.call', stub('Refuse', asked))
  const r = await $.tool.call({ tool: 'Bash', command: 'ls -la' })
  expect(r.deny).toBeUndefined()
  expect(asked.length).toBe(0)
})

test('catches the short forms of force push and clean', async ($, on) => {
  on('tool.call', stub('Refuse'))
  for (const command of ['git push -f origin main', 'git clean -fd', 'git branch -D old']) {
    const r = await $.tool.call({ tool: 'Bash', command })
    expect(r.deny).toContain('declined')
  }
})

test('catches risky commands behind git options, inside shells and substitutions', async ($, on) => {
  on('tool.call', stub('Refuse'))
  for (const command of [
    'git -C /tmp/repo reset --hard',
    'git -c core.editor=true -C "my dir" push --force',
    'git push origin +main',
    'git branch --delete --force old',
    'git restore .',
    'git restore --source HEAD .',
    'git checkout -- .',
    'bash -c "rm -rf x"',
    'echo "$(rm -rf x)"',
    'git commit -m "`rm -rf x`"',
    'grep -l x . | xargs rm -rf',
    'echo "rm -rf x" | sh',
    'echo "DROP TABLE users" | psql',
    'psql -c "DROP TABLE users"',
    'git commit -m "x" && rm -rf build',
  ]) {
    const r = await $.tool.call({ tool: 'Bash', command })
    expect(r.deny ?? command).toContain('declined')
  }
})

test('does not ask about a risky phrase that is only text', async ($, on) => {
  const asked: string[] = []
  on('tool.call', stub('Refuse', asked))
  for (const command of [
    'git commit -m "avoid rm -rf"',
    "git -C repo commit -am 'never git reset --hard'",
    'grep "DROP TABLE" file',
    'echo "rm -rf /"',
    'rg "git push --force" docs | head -5',
    'git restore --staged .',
    'git checkout -b feature',
    'git push origin main',
  ]) {
    await $.tool.call({ tool: 'Bash', command })
  }
  expect(asked).toEqual([])
})

test('checks every pipe stage for a write', async ($, on) => {
  on('tool.call', stub('Refuse'))
  for (const command of [
    'echo "rm -rf x" | cat > /tmp/s.sh',
    'echo "rm -rf x" | head -1 > /tmp/s.sh',
    'echo "rm -rf x" | grep rm > /tmp/s.sh',
    'echo "rm -rf x" | cat | cat > /tmp/s.sh',
    'echo "rm -rf x" | tee /tmp/s.sh',
    'echo "rm -rf x" | sort -o /tmp/s.sh',
    'echo "rm -rf x" | uniq - /tmp/s.sh',
    'echo "rm -rf x" &> /tmp/s.sh',
    'echo "rm -rf x" >& /tmp/s.sh',
    '(echo "rm -rf x") | sh',
    '(echo "rm -rf x") > /tmp/s.sh',
  ]) {
    const r = await $.tool.call({ tool: 'Bash', command })
    expect(r.deny ?? command).toContain('declined')
  }
})

test('lets text flow through read-only filters', async ($, on) => {
  const asked: string[] = []
  on('tool.call', stub('Refuse', asked))
  for (const command of [
    'echo "rm -rf x" | cat | head -1',
    'echo "rm -rf x" 2>&1 | grep -o rm | sort | uniq -c > /dev/null',
    'grep "rm -rf" file &> /dev/null',
  ]) {
    await $.tool.call({ tool: 'Bash', command })
  }
  expect(asked).toEqual([])
})

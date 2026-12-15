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

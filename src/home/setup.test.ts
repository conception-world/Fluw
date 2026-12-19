import { describe, expect, it } from 'vitest'
import { needsSetup, setupItems, type SetupState } from './setup'

const on = { installed: true, signedIn: true }
const off = { installed: false, signedIn: false }
const ready: SetupState = { claude: on, codex: on, git: true, studio: { launcher: true, claude: 'installed', codex: 'installed' } }
const item = (s: SetupState, id: string) => setupItems(s).find((i) => i.id === id)!

describe('home setup', () => {
  it('hides itself when everything is in place', () => {
    expect(needsSetup(setupItems(ready))).toBe(false)
  })

  it('needs one agent, not both', () => {
    const onlyClaude = { ...ready, codex: off, studio: { ...ready.studio, codex: 'noCli' as const } }
    expect(needsSetup(setupItems(onlyClaude))).toBe(false)
    expect(item(onlyClaude, 'codex').text).toMatch(/^Optional/)
    const none = { ...ready, claude: off, codex: off, studio: { launcher: true, claude: 'noCli' as const, codex: 'noCli' as const } }
    expect(needsSetup(setupItems(none))).toBe(true)
    expect(item(none, 'claude').needed).toBe(true)
  })

  it('asks to sign in when an agent is installed but signed out', () => {
    const signedOut = { ...ready, claude: { installed: true, signedIn: false }, codex: off }
    expect(needsSetup(setupItems(signedOut))).toBe(true)
    expect(item(signedOut, 'claude')).toMatchObject({ done: false, needed: true, signIn: true, url: undefined, text: 'Sign in to use your plan' })
    expect(item(signedOut, 'codex')).toMatchObject({ signIn: false, url: 'https://developers.openai.com/codex/cli' })
    const codexReady = { ...signedOut, codex: on }
    expect(needsSetup(setupItems(codexReady))).toBe(false)
    expect(item(codexReady, 'claude')).toMatchObject({ signIn: true, text: 'Optional. Sign in to use your plan' })
    expect(item(ready, 'claude')).toMatchObject({ done: true, signIn: false, text: 'Signed in' })
  })

  it('asks to turn on the Studio MCP, then to connect the agents', () => {
    const off = { ...ready, studio: { launcher: false, claude: 'missing' as const, codex: 'missing' as const } }
    expect(item(off, 'studio')).toMatchObject({ needed: true, connect: false, url: 'https://create.roblox.com/docs/studio/mcp' })
    const unlinked = { ...ready, studio: { launcher: true, claude: 'installed' as const, codex: 'missing' as const } }
    expect(item(unlinked, 'studio')).toMatchObject({ needed: true, connect: true, url: undefined })
  })

  it('flags a missing Git', () => {
    expect(needsSetup(setupItems({ ...ready, git: false }))).toBe(true)
  })
})

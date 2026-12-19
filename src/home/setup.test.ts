import { describe, expect, it } from 'vitest'
import { agentStep, needsSetup, setupItems, setupLeft, type SetupState } from './setup'

const on = { installed: true, signedIn: true, canInstall: true }
const off = { installed: false, signedIn: false, canInstall: true }
const ready: SetupState = { claude: on, codex: on, git: true, studio: { launcher: true, claude: 'installed', codex: 'installed' }, yeet: true }
const item = (s: SetupState, id: string) => setupItems(s).find((i) => i.id === id)!

describe('home setup', () => {
  it('hides itself when everything is in place', () => {
    expect(needsSetup(setupItems(ready))).toBe(false)
    expect(setupLeft(setupItems(ready))).toBe(false)
  })

  it('needs one agent, not both', () => {
    const onlyClaude = { ...ready, codex: off, studio: { ...ready.studio, codex: 'noCli' as const } }
    expect(needsSetup(setupItems(onlyClaude))).toBe(false)
    expect(setupLeft(setupItems(onlyClaude))).toBe(true)
    expect(item(onlyClaude, 'codex').text).toMatch(/^Optional/)
    const none = { ...ready, claude: off, codex: off, studio: { launcher: true, claude: 'noCli' as const, codex: 'noCli' as const } }
    expect(needsSetup(setupItems(none))).toBe(true)
    expect(item(none, 'claude').needed).toBe(true)
  })

  it('walks both agents through the same steps', () => {
    for (const p of ['claude', 'codex'] as const) {
      const account = p === 'claude' ? 'Claude account' : 'ChatGPT account'
      expect(agentStep(off, p)).toEqual({ text: `Install, then sign in with your ${account}`, action: { kind: 'install' } })
      expect(agentStep({ ...off, installed: true }, p)).toEqual({ text: `Sign in with your ${account}`, action: { kind: 'signIn' } })
      expect(agentStep(on, p)).toEqual({ text: 'Signed in' })
      expect(agentStep({ ...on, who: 'ma•••@x.com · Max' }, p).text).toBe('Signed in · ma•••@x.com · Max')
    }
  })

  it('points to Node.js when Codex has no npm to install with', () => {
    expect(agentStep({ ...off, canInstall: false }, 'codex').action).toEqual({ kind: 'link', url: 'https://nodejs.org/en/download', label: 'Get Node.js' })
  })

  it('asks to sign in when an agent is installed but signed out', () => {
    const signedOut = { ...ready, claude: { ...on, signedIn: false }, codex: off }
    expect(needsSetup(setupItems(signedOut))).toBe(true)
    expect(item(signedOut, 'claude')).toMatchObject({ done: false, needed: true, action: { kind: 'signIn' } })
    expect(item(signedOut, 'codex')).toMatchObject({ action: { kind: 'install' } })
    const codexReady = { ...signedOut, codex: on }
    expect(needsSetup(setupItems(codexReady))).toBe(false)
    expect(item(codexReady, 'claude')).toMatchObject({ action: { kind: 'signIn' }, text: 'Optional. Sign in with your Claude account' })
    expect(item(ready, 'claude')).toMatchObject({ done: true, action: undefined, text: 'Signed in' })
  })

  it('asks to turn on the Studio MCP, then to connect the agents', () => {
    const off = { ...ready, studio: { launcher: false, claude: 'missing' as const, codex: 'missing' as const } }
    expect(item(off, 'studio')).toMatchObject({ needed: true, action: { kind: 'link', url: 'https://create.roblox.com/docs/studio/mcp' } })
    const unlinked = { ...ready, studio: { launcher: true, claude: 'installed' as const, codex: 'missing' as const } }
    expect(item(unlinked, 'studio')).toMatchObject({ needed: true, action: { kind: 'connect' } })
  })

  it('offers the Yeet plugin without requiring it', () => {
    const noYeet = { ...ready, yeet: false }
    expect(needsSetup(setupItems(noYeet))).toBe(false)
    expect(item(noYeet, 'yeet')).toMatchObject({ done: false, needed: false, action: { kind: 'plugin' } })
  })

  it('flags a missing Git', () => {
    expect(needsSetup(setupItems({ ...ready, git: false }))).toBe(true)
  })
})

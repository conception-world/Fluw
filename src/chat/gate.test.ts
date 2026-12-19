import { describe, expect, it } from 'vitest'
import type { Account, Cli, Provider } from '../accounts/ipc'
import { agentGate, startGates } from './gate'

const cli = (provider: Provider, installed: boolean, installCall = 'x'): Cli => ({ provider, installed, version: null, latest: null, installCall, updateCall: null })
const account = (provider: Provider, loggedIn: boolean): Account => ({ id: provider, provider, label: 'Personal', email: null, plan: null, primary: true, loggedIn, windows: [], readAt: 0, limitedUntil: null })
const both = [cli('claude', true), cli('codex', true)]

describe('chat agent gate', () => {
  it('stays out of the way once the chat agent is signed in', () => {
    expect(agentGate({ operator: 'claude' }, both, [account('claude', true)])).toBeNull()
    expect(agentGate({ operator: 'codex' }, both, [account('codex', true)])).toBeNull()
    expect(agentGate(null, [], [])).toBeNull()
  })

  it('asks to sign in to the agent the chat uses, the same way for both', () => {
    expect(agentGate({ operator: 'claude' }, both, [account('claude', false)])).toMatchObject({ provider: 'claude', title: "Claude Code isn't signed in", text: 'Sign in with your Claude account', action: { kind: 'signIn' } })
    expect(agentGate({ operator: 'codex' }, both, [account('codex', false)])).toMatchObject({ provider: 'codex', title: "Codex isn't signed in", text: 'Sign in with your ChatGPT account', action: { kind: 'signIn' } })
  })

  it('offers to install a missing agent and names the other one when it is ready', () => {
    const gate = agentGate({ operator: 'codex' }, [cli('claude', true), cli('codex', false)], [account('claude', true)])
    expect(gate).toMatchObject({ title: "Codex isn't installed", action: { kind: 'install' } })
    expect(gate?.text).toBe('Install, then sign in with your ChatGPT account. Claude Code is ready: pick it in the agent menu below')
  })

  it('lets Free run without a sign-in but not without Claude Code', () => {
    expect(agentGate({ operator: 'free' }, both, [])).toBeNull()
    expect(agentGate({ operator: 'free' }, [cli('claude', false), cli('codex', true)], [])).toMatchObject({ title: "Claude Code isn't installed", action: { kind: 'install' } })
  })

  it('trusts Auto while any agent is ready', () => {
    expect(agentGate({ operator: 'claude', auto: {} }, both, [account('codex', true)])).toBeNull()
    expect(agentGate({ operator: 'claude', auto: {} }, both, [])).toMatchObject({ provider: 'claude' })
  })

  it('shows both agents side by side on the start screen until one is ready', () => {
    const none = startGates(both, [account('claude', false), account('codex', false)])
    expect(none.map((g) => [g.provider, g.text])).toEqual([
      ['claude', 'Sign in with your Claude account'],
      ['codex', 'Sign in with your ChatGPT account'],
    ])
    expect(startGates(both, [account('codex', true)])).toEqual([])
    expect(startGates([], [])).toEqual([])
  })
})

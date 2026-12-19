import { STUDIO_MCP_OFF, type RobloxMcp } from '../settings/ipc'
import { ACCOUNT_KINDS } from '../accounts/format'

export type AgentSetup = { installed: boolean; signedIn: boolean; canInstall: boolean; who?: string }

export type SetupState = { claude: AgentSetup; codex: AgentSetup; git: boolean; studio: RobloxMcp; yeet: boolean }

export type SetupAction = { kind: 'install' | 'signIn' | 'connect' | 'plugin' } | { kind: 'link'; url: string; label: string }

export type SetupItem = { id: 'claude' | 'codex' | 'git' | 'studio' | 'yeet'; name: string; done: boolean; needed: boolean; text: string; action?: SetupAction }

export const SETUP_LINKS = {
  claude: 'https://code.claude.com/docs/en/setup',
  codex: 'https://developers.openai.com/codex/cli',
  git: 'https://git-scm.com/downloads/win',
  studio: 'https://create.roblox.com/docs/studio/mcp',
  node: 'https://nodejs.org/en/download',
}

const guide = (url: string): SetupAction => ({ kind: 'link', url, label: 'Guide' })

export function agentStep(a: AgentSetup, provider: 'claude' | 'codex'): { text: string; action?: SetupAction } {
  const account = ACCOUNT_KINDS[provider]
  if (a.installed && a.signedIn) return { text: a.who ? `Signed in · ${a.who}` : 'Signed in' }
  if (a.installed) return { text: `Sign in with your ${account}`, action: { kind: 'signIn' } }
  if (a.canInstall) return { text: `Install, then sign in with your ${account}`, action: { kind: 'install' } }
  return { text: 'Needs Node.js. Install it, then restart Fluw', action: { kind: 'link', url: SETUP_LINKS.node, label: 'Get Node.js' } }
}

export function setupItems(s: SetupState): SetupItem[] {
  const ready = (a: AgentSetup) => a.installed && a.signedIn
  const agent = ready(s.claude) || ready(s.codex)
  const unlinked = s.studio.launcher && (s.studio.claude === 'missing' || s.studio.codex === 'missing')
  const agentItem = (id: 'claude' | 'codex', name: string, a: AgentSetup): SetupItem => {
    const step = agentStep(a, id)
    return { id, name, done: ready(a), needed: !agent, text: !ready(a) && agent ? `Optional. ${step.text}` : step.text, action: step.action }
  }
  return [
    agentItem('claude', 'Claude Code', s.claude),
    agentItem('codex', 'Codex', s.codex),
    { id: 'git', name: 'Git', done: s.git, needed: !s.git, text: s.git ? 'Installed' : 'Needed for the Git panel and for cloning', action: s.git ? undefined : guide(SETUP_LINKS.git) },
    {
      id: 'studio',
      name: 'Roblox Studio MCP',
      done: s.studio.launcher && !unlinked,
      needed: !s.studio.launcher || unlinked,
      text: !s.studio.launcher ? STUDIO_MCP_OFF : unlinked ? 'Lets the agents work inside Studio. Connect it to each agent' : 'Connected. The agents can work inside Studio',
      action: !s.studio.launcher ? guide(SETUP_LINKS.studio) : unlinked ? { kind: 'connect' } : undefined,
    },
    {
      id: 'yeet',
      name: 'Yeet plugin',
      done: s.yeet,
      needed: false,
      text: s.yeet ? 'Installed in Studio. In a project, set it up from the Studio button at the top left' : "Optional. Keeps the place's scripts in sync with files on disk",
      action: s.yeet ? undefined : { kind: 'plugin' },
    },
  ]
}

export const needsSetup = (items: SetupItem[]) => items.some((i) => i.needed)

export const setupLeft = (items: SetupItem[]) => items.some((i) => !i.done)

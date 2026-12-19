import { STUDIO_MCP_OFF, type RobloxMcp } from '../settings/ipc'

export type AgentSetup = { installed: boolean; signedIn: boolean }

export type SetupState = { claude: AgentSetup; codex: AgentSetup; git: boolean; studio: RobloxMcp }

export type SetupItem = { id: 'claude' | 'codex' | 'git' | 'studio'; name: string; done: boolean; needed: boolean; text: string; url?: string; connect?: boolean; signIn?: boolean }

export const SETUP_LINKS = {
  claude: 'https://code.claude.com/docs/en/setup',
  codex: 'https://developers.openai.com/codex/cli',
  git: 'https://git-scm.com/downloads/win',
  studio: 'https://create.roblox.com/docs/studio/mcp',
}

export function setupItems(s: SetupState): SetupItem[] {
  const ready = (a: AgentSetup) => a.installed && a.signedIn
  const agent = ready(s.claude) || ready(s.codex)
  const unlinked = s.studio.launcher && (s.studio.claude === 'missing' || s.studio.codex === 'missing')
  const agentItem = (id: 'claude' | 'codex', name: string, a: AgentSetup, what: string): SetupItem => {
    const todo = a.installed ? 'Sign in to use your plan' : what
    return {
      id,
      name,
      done: ready(a),
      needed: !agent,
      text: ready(a) ? 'Signed in' : agent ? `Optional. ${todo}` : todo,
      url: a.installed ? undefined : SETUP_LINKS[id],
      signIn: a.installed && !a.signedIn,
    }
  }
  return [
    agentItem('claude', 'Claude Code', s.claude, 'Runs Claude and the free models'),
    agentItem('codex', 'Codex', s.codex, 'Runs OpenAI models'),
    { id: 'git', name: 'Git', done: s.git, needed: !s.git, text: s.git ? 'Installed' : 'Needed for the Git panel and for cloning', url: SETUP_LINKS.git },
    {
      id: 'studio',
      name: 'Roblox Studio MCP',
      done: s.studio.launcher && !unlinked,
      needed: !s.studio.launcher || unlinked,
      text: !s.studio.launcher ? STUDIO_MCP_OFF : unlinked ? 'On, but not connected to every agent yet' : 'Connected',
      url: s.studio.launcher ? undefined : SETUP_LINKS.studio,
      connect: unlinked,
    },
  ]
}

export const needsSetup = (items: SetupItem[]) => items.some((i) => i.needed)

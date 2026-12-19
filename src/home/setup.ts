import { STUDIO_MCP_OFF, type RobloxMcp } from '../settings/ipc'

export type SetupState = { claude: boolean; codex: boolean; git: boolean; studio: RobloxMcp }

export type SetupItem = { id: 'claude' | 'codex' | 'git' | 'studio'; name: string; done: boolean; needed: boolean; text: string; url?: string; connect?: boolean }

export const SETUP_LINKS = {
  claude: 'https://code.claude.com/docs/en/setup',
  codex: 'https://developers.openai.com/codex/cli',
  git: 'https://git-scm.com/downloads/win',
  studio: 'https://create.roblox.com/docs/studio/mcp',
}

export function setupItems(s: SetupState): SetupItem[] {
  const agent = s.claude || s.codex
  const unlinked = s.studio.launcher && (s.studio.claude === 'missing' || s.studio.codex === 'missing')
  const agentText = (done: boolean, what: string) => (done ? 'Installed' : agent ? `Optional. ${what}` : what)
  return [
    { id: 'claude', name: 'Claude Code', done: s.claude, needed: !agent, text: agentText(s.claude, 'Runs Claude and the free models'), url: SETUP_LINKS.claude },
    { id: 'codex', name: 'Codex', done: s.codex, needed: !agent, text: agentText(s.codex, 'Runs OpenAI models'), url: SETUP_LINKS.codex },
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

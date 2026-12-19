import { accounts, runInTerminal } from '../accounts/accounts.svelte'
import { accountMcpLogin, accountMcpSignedIn } from '../accounts/ipc'
import { register } from '../lib/commands.svelte'
import { project } from '../lib/ipc'
import type { MenuItem } from '../lib/menu'
import { toast } from '../ui/toast.svelte'
import { mcpTest, type McpServer, type McpTest } from './ipc'
import { signInChoices, type SignInChoice } from './mcp'

export const SIGNED_IN = 'Signed in'

export const mcpTests = $state<Record<string, McpTest | 'testing'>>({})
export const mcpSignedIn = $state<Record<string, string[]>>({})

let offered: (() => void)[] = []
let known: McpServer[] = []

const signedIn = (s: McpServer, c: SignInChoice): Promise<boolean | null> =>
  project ? accountMcpSignedIn(c.id, s.name, project).catch(() => null) : Promise.resolve(null)

export async function testMcp(s: McpServer): Promise<void> {
  if (!project) return
  mcpTests[s.name] = 'testing'
  const result = await mcpTest(project, s.name).catch((e) => ({ ok: false, text: String(e) }))
  const choices = signInChoices(s, result, accounts.list)
  const states = await Promise.all(choices.map((c) => signedIn(s, c)))
  mcpSignedIn[s.name] = choices.filter((_, i) => states[i] === true).map((c) => c.id)
  mcpTests[s.name] = choices.length && states.every((x) => x === true) ? { ok: true, text: SIGNED_IN } : result
  offerSignIn(known)
}

async function confirmSignIn(s: McpServer, choice: SignInChoice): Promise<void> {
  const ok = await signedIn(s, choice)
  if (ok === null) return
  if (!ok) return toast(`${s.title} still needs sign-in`)
  toast(`Signed in to ${s.title}`)
  await testMcp(s)
}

export async function signInMcp(s: McpServer, choice: SignInChoice): Promise<void> {
  try {
    const login = await accountMcpLogin(choice.id, s.name, s.title)
    runInTerminal(login.title, login.line, () => void confirmSignIn(s, choice))
  } catch (e) {
    toast(String(e))
  }
}

const choicesOf = (s: McpServer) => signInChoices(s, mcpTests[s.name], accounts.list).filter((c) => !mcpSignedIn[s.name]?.includes(c.id))

export const signInItems = (s: McpServer): MenuItem[] => choicesOf(s).map((c) => ({ label: `Sign in with ${c.label}`, run: () => void signInMcp(s, c) }))

export function offerSignIn(servers: McpServer[]): void {
  known = servers
  for (const off of offered) off()
  offered = servers.flatMap((s) => {
    const many = signInChoices(s, mcpTests[s.name], accounts.list).length > 1
    return choicesOf(s).map((c) =>
      register({ id: `mcp.signIn.${c.id}.${s.name}`, label: many ? `MCP: Sign in to ${s.title} with ${c.label}` : `MCP: Sign in to ${s.title}`, run: () => void signInMcp(s, c) }),
    )
  })
}

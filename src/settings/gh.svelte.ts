import { runInTerminal } from '../accounts/accounts.svelte'
import { openUrl } from '../chat/ipc'
import type { MenuItem } from '../lib/menu'
import { toast } from '../ui/toast.svelte'
import { ghStatus, type GhState } from './ipc'

export const GH_TEXT: Record<GhState, string> = { missing: 'Not installed', signedIn: 'Signed in', signedOut: 'Not signed in', unknown: "Couldn't check. gh didn't answer" }

export const gh = $state<{ state: GhState | null; checking: boolean }>({ state: null, checking: false })

export async function checkGh(): Promise<void> {
  gh.checking = true
  try {
    gh.state = await ghStatus()
  } catch (e) {
    toast(String(e))
  } finally {
    gh.checking = false
  }
}

export const signInGh = () => runInTerminal('GitHub sign in', 'gh auth login', () => void checkGh())

export const getGh = () => void openUrl('https://cli.github.com').catch((e) => toast(String(e)))

export const canSignIn = (state: GhState | null) => state !== 'missing' && state !== 'signedIn'

export const ghActions = (state: GhState | null): MenuItem[] => [
  ...(canSignIn(state) ? [{ label: 'Sign in', run: signInGh }] : []),
  ...(state === 'missing' ? [{ label: 'Get GitHub CLI', run: getGh }] : []),
  { label: 'Check again', run: () => void checkGh() },
]

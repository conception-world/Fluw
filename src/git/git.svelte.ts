import { inTauri } from '../lib/ipc'
import { register } from '../lib/commands.svelte'
import { onFsChanged, onGitChanged } from '../files/fs'
import { confirm } from '../ui/confirm.svelte'
import { toast } from '../ui/toast.svelte'
import { gitKnownMissing, refreshGit } from '../chat/state.svelte'
import { openUrl } from '../chat/ipc'
import { showSide } from '../frame/layout.svelte'
import { baseName } from '../editor/tabs'
import * as ipc from './ipc'
import type { GitFile, GitStatus, RepoStatus } from './ipc'
import { fail } from './fail'

export type Section = 'conflicts' | 'staged' | 'changes'

export const SECTION_TITLES: Record<Section, string> = { conflicts: 'Conflicts', staged: 'Staged', changes: 'Changes' }

const LETTERS: Record<GitStatus, string> = { modified: 'M', added: 'A', deleted: 'D', renamed: 'R', untracked: 'U', conflicted: '!' }

export const statusLetter = (status: GitStatus) => LETTERS[status]

export const commitLabel = (status: RepoStatus | null) => (status && status.staged.length === 0 ? 'Commit all' : 'Commit')

export const counts = (status: RepoStatus | null) => {
  const conflicts = status?.conflicts.length ?? 0
  const staged = status?.staged.length ?? 0
  const changes = status?.changes.length ?? 0
  return { conflicts, staged, changes, total: conflicts + staged + changes }
}

export const sections = (status: RepoStatus | null): { id: Section; title: string; files: GitFile[] }[] =>
  (['conflicts', 'staged', 'changes'] as Section[])
    .map((id) => ({ id, title: SECTION_TITLES[id], files: status?.[id] ?? [] }))
    .filter((s) => s.files.length > 0)

export const canCommit = (status: RepoStatus | null, message: string) => {
  const c = counts(status)
  return !!message.trim() && c.conflicts === 0 && (c.staged > 0 || c.changes > 0)
}

const BINARY = /\.(png|jpe?g|gif|webp|ico|bmp|psd|glb|fbx|obj|rbxm|rbxl|rbxlx|rbxmx|zip|7z|gz|exe|dll|mp3|ogg|wav|mp4|ttf|otf|woff2?|pdf)$/i

export const binaryMessage = (path: string) => (BINARY.test(path) ? 'Binary file' : 'File is too large to compare')

export const git = $state<{ status: RepoStatus | null; repo: boolean | null; busy: boolean; message: string; rev: number; ui: 'branch' | 'publish' | null }>({
  status: null,
  repo: null,
  busy: false,
  message: '',
  rev: 0,
  ui: null,
})

let loading = 0

export async function load(): Promise<void> {
  const mine = ++loading
  try {
    await refreshGit()
    if (gitKnownMissing()) {
      if (mine === loading) Object.assign(git, { repo: false, status: null })
      return
    }
    const status = await ipc.repoStatus()
    if (mine === loading) Object.assign(git, { repo: true, status })
  } catch (e) {
    if (mine === loading) toast(String(e))
  } finally {
    if (mine === loading) git.rev++
  }
}

async function act(task: () => Promise<unknown>): Promise<boolean> {
  if (git.busy) return false
  git.busy = true
  try {
    await task()
    return true
  } catch (e) {
    toast(String(e))
    return false
  } finally {
    git.busy = false
    await load()
  }
}

export const stage = (paths: string[]) => act(() => ipc.repoStage(paths))

export const unstage = (paths: string[]) => act(() => ipc.repoUnstage(paths))

export const resolve = (paths: string[]) => act(async () => {
    for (const p of paths) await ipc.repoResolve(p)
  })

export async function discard(files: GitFile[]): Promise<boolean> {
  const what = files.length === 1 ? baseName(files[0].path) : `${files.length} files`
  if (!(await confirm({ title: `Discard changes to ${what}?`, text: 'This cannot be undone', ok: 'Discard' }))) return false
  return act(() => ipc.repoDiscard(files.map((f) => f.path)))
}

export async function commit(): Promise<boolean> {
  if (!canCommit(git.status, git.message)) return false
  const all = git.status!.staged.length === 0
  const done = await act(() => ipc.repoCommit(git.message.trim(), all))
  if (done) git.message = ''
  return done
}

async function net(task: () => Promise<unknown>): Promise<boolean> {
  if (git.busy) return false
  git.busy = true
  try {
    await task()
    return true
  } catch (e) {
    fail(e)
    return false
  } finally {
    git.busy = false
    await load()
  }
}

export const pull = () => net(() => ipc.repoPull())

export const push = () => net(() => ipc.repoPush())

export const sync = () => net(() => (git.status?.upstream ? ipc.repoSync() : ipc.repoPush()))

export const publish = (name: string, isPrivate: boolean) =>
  net(async () => {
    const url = await ipc.repoPublish(name, isPrivate)
    toast('Published', 8000, { label: 'Open', run: () => void openUrl(url).catch(fail) })
  })

export const switchTo = (name: string) => net(() => ipc.repoSwitch(name))

export const createBranch = (name: string) => net(() => ipc.repoCreateBranch(name, null))

export const resume = () => act(() => ipc.repoContinue())

export const abort = () => act(() => ipc.repoAbort())

function show(ui: 'branch' | 'publish') {
  showSide('git')
  git.ui = ui
}

export function startGit(): () => void {
  let timer: ReturnType<typeof setTimeout> | undefined
  const schedule = () => {
    clearTimeout(timer)
    timer = setTimeout(() => void load(), 300)
  }
  const watching = onFsChanged(schedule)
  const watchingGit = onGitChanged(schedule)
  const stops = [
    register({ id: 'git.refresh', label: 'Git: Refresh', run: () => void load() }),
    register({ id: 'git.pull', label: 'Git: Pull', when: () => git.repo === true, run: () => void pull() }),
    register({ id: 'git.push', label: 'Git: Push', when: () => git.repo === true, run: () => void push() }),
    register({ id: 'git.sync', label: 'Git: Sync', when: () => git.repo === true, run: () => void sync() }),
    register({ id: 'git.publish', label: 'Git: Publish to GitHub', when: () => git.repo === true, run: () => show('publish') }),
    register({ id: 'git.switch', label: 'Git: Switch branch', when: () => git.repo === true, run: () => show('branch') }),
    register({ id: 'git.commit', label: 'Git: Commit', when: () => git.repo === true && canCommit(git.status, git.message), run: () => void commit() }),
  ]
  if (inTauri) void load()
  return () => {
    clearTimeout(timer)
    void watching.then((stop) => stop())
    void watchingGit.then((stop) => stop())
    stops.forEach((s) => s())
  }
}

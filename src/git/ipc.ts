import { invoke } from '@tauri-apps/api/core'
import { inTauri, project } from '../lib/ipc'

export type GitStatus = 'modified' | 'added' | 'deleted' | 'renamed' | 'untracked' | 'conflicted'
export type GitFile = { path: string; from: string | null; status: GitStatus }
export type RepoStatus = {
  branch: string | null
  upstream: string | null
  ahead: number
  behind: number
  operation: 'merge' | 'rebase' | null
  staged: GitFile[]
  changes: GitFile[]
  conflicts: GitFile[]
}
export type Branch = { name: string; current: boolean; remote: boolean; upstream: string | null }
export type LogEntry = { sha: string; short: string; subject: string; author: string; time: number }
export type DiffTexts = { left: string; right: string; binary: boolean }

const proj = project ?? ''

const now = Math.floor(Date.now() / 1000)

const SAMPLE_STATUS: RepoStatus = {
  branch: 'main',
  upstream: 'origin/main',
  ahead: 2,
  behind: 1,
  operation: 'merge',
  staged: [
    { path: 'src/ui/shop.luau', from: null, status: 'added' },
    { path: 'src/pets.luau', from: 'src/a.luau', status: 'renamed' },
  ],
  changes: [
    { path: 'src/b.luau', from: null, status: 'modified' },
    { path: 'src/old/legacy.luau', from: null, status: 'deleted' },
    { path: 'notes/todo.md', from: null, status: 'untracked' },
  ],
  conflicts: [{ path: 'src/dash.luau', from: null, status: 'conflicted' }],
}

const SAMPLE_BRANCHES: Branch[] = [
  { name: 'feature/shop', current: false, remote: false, upstream: null },
  { name: 'fix/dash', current: false, remote: false, upstream: 'origin/fix/dash' },
  { name: 'main', current: true, remote: false, upstream: 'origin/main' },
  { name: 'origin/main', current: false, remote: true, upstream: null },
  { name: 'origin/release', current: false, remote: true, upstream: null },
]

const SAMPLE_LOG: LogEntry[] = [
  ['Add shop screen', 'Ana', 0.2],
  ['Fix dash velocity reset', 'Bruno', 5],
  ['Rename pet service', 'Ana', 26],
  ['Load pets from the data store', 'Bruno', 50],
  ['Add default pet on join', 'Ana', 120],
  ['Initial commit', 'Ana', 400],
].map(([subject, author, hours], i) => {
  const sha = `${(0xa1b2c3d + i * 0x1111111).toString(16).padStart(7, '0')}${'0'.repeat(33)}`
  return { sha, short: sha.slice(0, 7), subject: subject as string, author: author as string, time: now - Math.round((hours as number) * 3600) }
})

const SAMPLE_DIFF: DiffTexts = {
  left: 'local Dash = {}\n\nfunction Dash.start(root: BasePart)\n\troot.AssemblyLinearVelocity = root.CFrame.LookVector * 40\nend\n\nreturn Dash\n',
  right: 'local Dash = {}\n\nfunction Dash.start(root: BasePart)\n\tlocal velocity = root.CFrame.LookVector * 60\n\troot.AssemblyLinearVelocity = velocity\n\ttask.delay(0.2, function()\n\t\troot.AssemblyLinearVelocity = Vector3.zero\n\tend)\nend\n\nreturn Dash\n',
  binary: false,
}

const call = <T>(command: string, args: Record<string, unknown>, sample: T): Promise<T> =>
  inTauri ? invoke<T>(command, { project: proj, ...args }) : Promise.resolve(sample)

export const repoStatus = (): Promise<RepoStatus> => call('repo_status', {}, SAMPLE_STATUS)

export const repoStage = (paths: string[]): Promise<void> => call('repo_stage', { paths }, undefined)

export const repoUnstage = (paths: string[]): Promise<void> => call('repo_unstage', { paths }, undefined)

export const repoDiscard = (paths: string[]): Promise<void> => call('repo_discard', { paths }, undefined)

export const repoResolve = (path: string): Promise<void> => call('repo_resolve', { path }, undefined)

export const repoCommit = (message: string, all: boolean): Promise<string> => call('repo_commit', { message, all }, SAMPLE_LOG[0].sha)

export const repoDiff = (path: string, staged: boolean): Promise<DiffTexts> => call('repo_diff', { path, staged }, SAMPLE_DIFF)

export const repoBranches = (): Promise<Branch[]> => call('repo_branches', {}, SAMPLE_BRANCHES)

export const repoSwitch = (name: string): Promise<void> => call('repo_switch', { name }, undefined)

export const repoCreateBranch = (name: string, from: string | null = null): Promise<void> =>
  call('repo_create_branch', { name, from }, undefined)

export const repoPull = (): Promise<string> => call('repo_pull', {}, 'Already up to date')

export const repoPush = (): Promise<string> => call('repo_push', {}, 'Pushed')

export const repoSync = (): Promise<string> => call('repo_sync', {}, 'Pushed')

export const repoContinue = (): Promise<void> => call('repo_continue', {}, undefined)

export const repoAbort = (): Promise<void> => call('repo_abort', {}, undefined)

export const repoLog = (skip: number, limit: number): Promise<LogEntry[]> =>
  call('repo_log', { skip, limit }, SAMPLE_LOG.slice(skip, skip + limit))

export const repoCommitFiles = (sha: string): Promise<GitFile[]> =>
  call('repo_commit_files', { sha }, [
    { path: 'src/ui/shop.luau', from: null, status: 'added' },
    { path: 'src/b.luau', from: null, status: 'modified' },
  ])

export const repoCommitDiff = (sha: string, path: string): Promise<DiffTexts> => call('repo_commit_diff', { sha, path }, SAMPLE_DIFF)

export const repoPublish = (name: string, isPrivate: boolean): Promise<string> =>
  call('repo_publish', { name, private: isPrivate }, `https://github.com/you/${name}`)

export const repoClone = (url: string, parent: string): Promise<string> =>
  inTauri ? invoke('repo_clone', { url, parent }) : Promise.resolve(`${parent}/${url.split('/').pop()?.replace(/\.git$/, '') ?? 'repo'}`)

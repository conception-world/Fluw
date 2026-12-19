import { sample } from '../lib/ipc'
import { many, stress, stressText, stressTitle } from '../lib/stress'
import type { ChatMeta } from './types'

const ROOT = 'D:/Games/ObbyRun'

const DASH = `local Players = game:GetService("Players")
local RunService = game:GetService("RunService")

local DASH_SPEED = 80
local DASH_TIME = 0.18
local COOLDOWN = 0.4

local Dash = {}
Dash.__index = Dash

function Dash.new(character: Model)
	local self = setmetatable({}, Dash)
	self.character = character
	self.root = character:WaitForChild("HumanoidRootPart") :: BasePart
	self.humanoid = character:WaitForChild("Humanoid") :: Humanoid
	self.lastDash = 0
	return self
end

function Dash.canDash(self): boolean
	if self.humanoid.Health <= 0 then
		return false
	end
	return os.clock() - self.lastDash >= COOLDOWN
end

function Dash.perform(self)
	if not self:canDash() then
		return false
	end
	self.lastDash = os.clock()
	local direction = self.humanoid.MoveDirection
	if direction.Magnitude < 0.1 then
		direction = self.root.CFrame.LookVector
	end
	local velocity = Instance.new("BodyVelocity")
	velocity.MaxForce = Vector3.new(1e5, 0, 1e5)
	velocity.Velocity = direction.Unit * DASH_SPEED
	velocity.Parent = self.root
	task.delay(DASH_TIME, function()
		velocity:Destroy()
	end)
	return true
end

return Dash
`

const todo = (content: string, status: string, activeForm: string) => ({ content, status, activeForm })

let n = 0
const id = () => `toolu_${++n}`
const use = (name: string, input: object) => {
  const toolId = id()
  return {
    toolId,
    line: { type: 'assistant', message: { id: `msg_${toolId}`, content: [{ type: 'tool_use', id: toolId, name, input }] } },
  }
}
const result = (toolId: string, content: unknown, is_error = false) => ({
  type: 'user',
  message: { role: 'user', content: [{ type: 'tool_result', tool_use_id: toolId, content, is_error }] },
})
const say = (text: string) => ({ type: 'assistant', message: { id: `msg_t${++n}`, content: [{ type: 'text', text }] } })
const step = (name: string, input: object, out: unknown) => {
  const t = use(name, input)
  return [t.line, result(t.toolId, out)]
}

const FLUW_STEPS = () => [
  ...step('mcp__fluw__note_read', { path: 'Notes/Shop UI.md' }, '# Shop UI\n\nDash pass in the shop'),
  ...step('mcp__fluw__board_read', { path: 'Kanban/Update 3.md' }, '# Update 3\n\n## To do\n- [ ] Dash ^k3f9a2'),
  ...step('mcp__fluw__board_move_card', { path: 'Kanban/Update 3.md', card: 'k3f9a2', column: 'Doing' }, 'Moved card "Dash" to Doing'),
  ...step('mcp__fluw__board_add_card', { path: 'Kanban/Update 3.md', column: 'To do', text: 'Dash button art' }, 'Added card "Dash button art" to Update 3 / To do'),
  ...step('mcp__fluw__canvas_add_node', { path: 'Canvas/Shop flow.canvas', type: 'text', text: 'Dash', color: '3' }, 'Added sticky note 4be1 to Shop flow'),
]

const DASH_LINES: object[] = [
  {
    type: 'fluw_user',
    text: 'Add a dash to the character. Q on keyboard, a button on mobile, 0.4 s cooldown',
    attachments: [],
    checkpoint: 'a1b2c3d4e5f60718293a4b5c6d7e8f9012345678',
  },
  { type: 'system', subtype: 'init', session_id: 'sample-session', permissionMode: 'acceptEdits' },
  { type: 'stream_event', event: { type: 'message_start' } },
  {
    type: 'stream_event',
    event: { type: 'content_block_delta', index: 0, delta: { type: 'text_delta', text: "I'll put the dash in its own module" } },
  },
  { type: 'stream_event', event: { type: 'message_stop' } },
  {
    type: 'assistant',
    message: {
      id: 'msg_intro',
      content: [
        { type: 'thinking', thinking: '', signature: 'sig' },
        {
          type: 'text',
          text:
            "I'll put the dash in its own module and bind it through an `InputAction`, so the same action works with keyboard, gamepad and touch without separate code for each.\n\n" +
            'The module exposes one call:\n\n```lua\nlocal Dash = require(ReplicatedStorage.Shared.Dash)\nlocal dash = Dash.new(character)\ndash:perform()\n```',
        },
      ],
    },
  },
  ...(() => {
    const plan = use('TodoWrite', {
      todos: [
        todo('Read the current controls', 'completed', 'Reading the current controls'),
        todo('Write the Dash module', 'in_progress', 'Writing the Dash module'),
        todo('Bind Q and the mobile button', 'pending', 'Binding Q and the mobile button'),
      ],
    })
    return [plan.line, result(plan.toolId, 'Todos have been modified successfully')]
  })(),
  ...step('Read', { file_path: `${ROOT}/src/client/Controls.client.luau` }, '1\tlocal UserInputService = game:GetService("UserInputService")\n2\t-- jump and sprint only'),
  ...step('Read', { file_path: `${ROOT}/src/shared/Config.luau` }, '1\treturn {\n2\t\tWalkSpeed = 16,\n3\t}'),
  ...step('Read', { file_path: `${ROOT}/default.project.json` }, '{"name":"ObbyRun","tree":{"$className":"DataModel"}}'),
  ...step(
    'Grep',
    { pattern: 'InputContext', path: `${ROOT}/src` },
    `${ROOT}/src/client/Controls.client.luau:4:local context = Instance.new("InputContext")`,
  ),
  ...step('Write', { file_path: `${ROOT}/src/shared/Dash.luau`, content: DASH }, `File created successfully at: ${ROOT}/src/shared/Dash.luau`),
  ...step(
    'Edit',
    {
      file_path: `${ROOT}/src/client/Controls.client.luau`,
      old_string: 'local sprint = Instance.new("InputAction")',
      new_string:
        'local dash = Instance.new("InputAction")\ndash.Type = Enum.InputActionType.Bool\nlocal sprint = Instance.new("InputAction")',
    },
    'The file has been updated successfully.',
  ),
  ...step('Bash', { command: 'stylua src/shared/Dash.luau', description: 'Format the new module' }, ''),
  ...step(
    'mcp__roblox__execute_luau',
    { code: 'local gui = Instance.new("TextButton")\ngui.Name = "DashButton"\ngui.Parent = game.StarterGui.Controls' },
    'ok',
  ),
  ...step(
    'Agent',
    { description: 'Check the mobile layout', subagent_type: 'general-purpose', prompt: 'Look for overlap with the jump button' },
    'No overlap found in the 3 device presets',
  ),
  ...(sample('tools') ? FLUW_STEPS() : []),
  {
    type: 'control_request',
    request_id: 'ask-1',
    request: {
      subtype: 'can_use_tool',
      tool_name: 'Bash',
      input: { command: 'selene src/shared src/client', description: 'Checks the new files for lint errors' },
      tool_use_id: 'toolu_ask',
    },
  },
  ...(sample('lead') === 'stopped' ? [{ type: 'fluw_stopped' }] : []),
]

const ART = 'C:/Art/ObbyRun'

const PRESENT_LINES = (mode: string): object[] => {
  const model = mode === 'model'
  const name = model ? 'mcp__fluw__present_model' : 'mcp__fluw__present_images'
  const paths = [1, 2, 3].map((k) => `${ART}/Icons/gold-pack-${k}.png`)
  const input = model ? { title: 'Gold chest', path: `${ART}/Models/chest.glb` } : { title: 'Gold pack icon', paths, note: 'transparent' }
  const shown = use(name, input)
  const answer = { action: 'keep', picked: paths[0] }
  return [
    { type: 'fluw_user', text: model ? 'Model a gold chest for the shop, same style as the pack icons' : 'Make the icon for the Gold pack, cartoon style like our other icons', attachments: [] },
    say(model ? "Here's the chest. Pick it or ask for another take" : 'Three options, all on a transparent background'),
    shown.line,
    { type: 'control_request', request_id: 'fluw-tool-1', request: { subtype: 'can_use_tool', tool_name: name, input } },
    ...(mode === 'kept'
      ? [
          { type: 'fluw_reply', requestId: 'fluw-tool-1', allow: true, answer },
          result(shown.toolId, JSON.stringify(answer)),
          say("Using that one on the Gold pack tile. Next I'll do the Speed boost icon in the same style."),
        ]
      : []),
  ]
}

const BASE_LINES: object[] = sample('present') ? PRESENT_LINES(sample('present') ?? '') : DASH_LINES

export const SAMPLE_LINES: object[] = stress ? [BASE_LINES[0], say(stressText()), ...BASE_LINES.slice(1)] : BASE_LINES

const now = Date.now()
const day = 24 * 60 * 60 * 1000

const chat = (p: Partial<ChatMeta> & Pick<ChatMeta, 'id' | 'title' | 'created'>): ChatMeta => ({
  sessionId: null,
  status: 'idle',
  unread: false,
  model: 'opus',
  activeModel: 'opus',
  mode: 'acceptEdits',
  effort: 'high',
  ultracode: false,
  operator: 'claude',
  added: 0,
  removed: 0,
  contextTokens: 0,
  contextWindow: 200000,
  costUsd: 0,
  remoteUrl: null,
  reviewBase: null,
  studioFree: false,
  auto: null,
  account: null,
  fallback: false,
  lead: false,
  summary: '',
  ...p,
})

export const SAMPLE_CHATS: ChatMeta[] = [
  chat({
    id: 'c-sample-1',
    title: 'Character dash',
    created: now - 20 * 60 * 1000,
    status: 'waiting',
    added: 48,
    removed: 1,
    summary: sample('present') === 'model' ? 'chest.glb ready to review' : sample('present') ? '3 images ready to pick' : 'Asks to run selene on the new files',
    contextTokens: 36000,
    costUsd: 0.42,
    ...(sample('operator') === 'free' ? { operator: 'free' as const, model: sample('model') ?? '' } : {}),
    ...(sample('lead') ? { lead: true, mode: 'plan' as const } : {}),
    ...(sample('lead') === 'stopped' ? { status: 'idle' as const } : {}),
  }),
  chat({
    id: 'c-sample-2',
    title: 'Shop window prices',
    created: now - 60 * 60 * 1000,
    status: 'running',
    added: 120,
    removed: 14,
    contextTokens: 52000,
    costUsd: 0.88,
  }),
  chat({
    id: 'c-sample-3',
    title: 'Fix leaderboard sort',
    created: now - 3 * 60 * 60 * 1000,
    unread: true,
    added: 9,
    removed: 6,
    summary: 'Sorts by score, then by join time; ties fixed',
    contextTokens: 12000,
    costUsd: 0.11,
  }),
  chat({
    id: 'c-sample-4',
    title: 'Daily rewards streak',
    created: now - day - 2 * 60 * 60 * 1000,
    added: 212,
    summary: 'Streak resets at midnight; reward table left to fill',
    contextTokens: 64000,
    costUsd: 1.37,
  }),
  chat({ id: 'c-sample-5', title: 'Why is the pet stuck', created: now - day - 5 * 60 * 60 * 1000, contextTokens: 8000, costUsd: 0.05 }),
  ...(stress
    ? many(80, (i) =>
        chat({ id: `c-stress-${i}`, title: stressTitle(i), created: now - (i + 2) * day, operator: (['claude', 'codex', 'free'] as const)[i % 3], status: i % 7 === 0 ? 'running' : 'idle', unread: i % 5 === 0, added: i * 3, removed: i, summary: stressTitle(i) }),
      )
    : []),
]

export const CODEX_SAMPLE_ID = 'c-sample-codex'

export const SAMPLE_CODEX_CHAT: ChatMeta = chat({
  id: CODEX_SAMPLE_ID,
  title: 'Cooldown on the dash',
  created: now - 10 * 60 * 1000,
  operator: 'codex',
  model: 'gpt-falso-sol',
  activeModel: 'gpt-falso-sol',
  effort: 'medium',
  added: 6,
  removed: 2,
  contextTokens: 41000,
  contextWindow: 272000,
})

export const SAMPLE_CODEX_LINES: object[] = [
  { type: 'fluw_user', text: 'Make the dash cooldown 0.6 s and show it on the button', attachments: [] },
  { type: 'system', subtype: 'init', session_id: 'thread-sample', model: 'gpt-falso-sol' },
  ...(() => {
    const plan = use('TodoWrite', {
      todos: [todo('Find the cooldown constant', 'completed', ''), todo('Update the button label', 'in_progress', ''), todo('Check the touch layout', 'pending', '')],
    })
    return [plan.line]
  })(),
  ...step('Bash', { command: 'rg -n COOLDOWN src' }, 'src/shared/Dash.luau:5:local COOLDOWN = 0.4'),
  say('The cooldown lives in `Dash.luau`. I changed it to 0.6 and the button now greys out while it counts down.'),
  ...step(
    'ApplyPatch',
    {
      changes: [
        { path: `${ROOT}/src/shared/Dash.luau`, kind: { type: 'update' }, diff: '-local COOLDOWN = 0.4\n+local COOLDOWN = 0.6' },
        { path: `${ROOT}/src/client/DashButton.luau`, kind: { type: 'update' }, diff: '-button.Text = "Dash"\n+button.Text = if onCooldown then "..." else "Dash"' },
      ],
    },
    'Applied.',
  ),
  say('Done. Both files are saved in the project.'),
  { type: 'result', subtype: 'completed', is_error: false, session_id: 'thread-sample' },
]

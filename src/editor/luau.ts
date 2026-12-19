import type * as Monaco from 'monaco-editor'

const KEYWORDS = [
  'and', 'break', 'continue', 'do', 'else', 'elseif', 'end', 'export', 'for', 'function', 'if', 'in',
  'local', 'not', 'or', 'repeat', 'return', 'then', 'type', 'typeof', 'until', 'while',
]

const BUILTINS = [
  'game', 'workspace', 'script', 'plugin', 'shared', 'self', 'true', 'false', 'nil', 'Enum', 'Instance',
  'Vector3', 'Vector2', 'CFrame', 'Color3', 'UDim', 'UDim2', 'BrickColor', 'Ray', 'TweenInfo',
  'NumberRange', 'NumberSequence', 'ColorSequence', 'Rect', 'Region3', 'task', 'math', 'string', 'table',
  'coroutine', 'os', 'debug', 'buffer', 'utf8', 'bit32', 'print', 'warn', 'error', 'assert', 'require',
  'pairs', 'ipairs', 'next', 'select', 'tostring', 'tonumber', 'setmetatable', 'getmetatable', 'rawget',
  'rawset', 'rawequal', 'rawlen', 'pcall', 'xpcall', 'unpack', 'tick', 'time', 'wait', 'spawn', 'delay',
]

const language: Monaco.languages.IMonarchLanguage = {
  defaultToken: '',
  keywords: KEYWORDS,
  builtins: BUILTINS,
  tokenizer: {
    root: [
      [/--\[(=*)\[/, 'comment', '@comment.$1'],
      [/--.*$/, 'comment'],
      [/\[(=*)\[/, 'string', '@longString.$1'],
      [/"/, 'string', '@dq'],
      [/'/, 'string', '@sq'],
      [/`/, 'string', '@bt'],
      [/0[xX][0-9a-fA-F_]+/, 'number'],
      [/0[bB][01_]+/, 'number'],
      [/\d[\d_]*(\.[\d_]*)?([eE][+-]?\d+)?/, 'number'],
      [/\.\.\.?/, 'operator'],
      [/(\.|:)([a-zA-Z_]\w*)(?=\s*[({"'])/, ['delimiter', 'function']],
      [/(\.)([a-zA-Z_]\w*)/, ['delimiter', 'builtin']],
      [/[a-zA-Z_]\w*(?=\s*[({"'])/, { cases: { '@keywords': 'keyword', '@builtins': 'builtin', '@default': 'function' } }],
      [/[a-zA-Z_]\w*/, { cases: { '@keywords': 'keyword', '@builtins': 'builtin', '@default': 'identifier' } }],
      [/[{}()[\]]/, '@brackets'],
      [/[;,:]/, 'delimiter'],
      [/[=<>~+\-*/%^#&|?]+/, 'operator'],
      [/\s+/, 'white'],
    ],
    comment: [
      [/[^\]]+/, 'comment'],
      [/\](=*)\]/, { cases: { '$1==$S2': { token: 'comment', next: '@pop' }, '@default': 'comment' } }],
      [/./, 'comment'],
    ],
    longString: [
      [/[^\]]+/, 'string'],
      [/\](=*)\]/, { cases: { '$1==$S2': { token: 'string', next: '@pop' }, '@default': 'string' } }],
      [/./, 'string'],
    ],
    dq: [[/\\./, 'string.escape'], [/"/, 'string', '@pop'], [/[^\\"]+/, 'string']],
    sq: [[/\\./, 'string.escape'], [/'/, 'string', '@pop'], [/[^\\']+/, 'string']],
    bt: [[/\\./, 'string.escape'], [/`/, 'string', '@pop'], [/[^\\`]+/, 'string']],
  },
}

export function registerLuau(monaco: typeof Monaco) {
  monaco.languages.register({ id: 'luau', extensions: ['.luau'], aliases: ['Luau'] })
  monaco.languages.setMonarchTokensProvider('luau', language)
  monaco.languages.setLanguageConfiguration('luau', {
    comments: { lineComment: '--', blockComment: ['--[[', ']]'] },
    brackets: [['{', '}'], ['[', ']'], ['(', ')']],
    autoClosingPairs: [
      { open: '{', close: '}' },
      { open: '[', close: ']' },
      { open: '(', close: ')' },
      { open: '"', close: '"', notIn: ['string'] },
      { open: "'", close: "'", notIn: ['string'] },
      { open: '`', close: '`', notIn: ['string'] },
    ],
    surroundingPairs: [
      { open: '{', close: '}' },
      { open: '[', close: ']' },
      { open: '(', close: ')' },
      { open: '"', close: '"' },
      { open: "'", close: "'" },
    ],
    indentationRules: {
      increaseIndentPattern: /^((?!(--)).)*((\b(else|function|then|do|repeat)\b((?!\b(end|until)\b).)*)|(\{\s*))$/,
      decreaseIndentPattern: /^\s*((\b(elseif|else|end|until)\b)|(\})|(\)))/,
    },
  })
}
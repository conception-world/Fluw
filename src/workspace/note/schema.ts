import { Extension, InputRule, Node, mergeAttributes, type AnyExtension } from '@tiptap/core'
import StarterKit from '@tiptap/starter-kit'
import Paragraph from '@tiptap/extension-paragraph'
import { TaskItem, TaskList } from '@tiptap/extension-list'
import { Table, TableCell, TableHeader, TableRow, renderTableToMarkdown } from '@tiptap/extension-table'
import Image, { type ImageOptions } from '@tiptap/extension-image'
import { Placeholder } from '@tiptap/extensions'
import { Markdown } from '@tiptap/markdown'
import { NodeSelection, Plugin } from '@tiptap/pm/state'
import { Decoration, DecorationSet, type EditorView } from '@tiptap/pm/view'
import type { Node as PMNode } from '@tiptap/pm/model'
import { renderMarkdown, toggleTask, type RenderHost } from '../render/md'
import { applyFolds, handleMdClick, handleMdKey, mdAction, type MdHandlers } from '../render/click'

export type NoteHost = {
  image: (target: string) => Promise<string | null>
  open: (target: string) => void
  missing?: (target: string) => boolean
  render?: RenderHost
  read?: (target: string, heading: string) => Promise<string | null>
  url?: (url: string) => void
  tag?: (name: string) => void
  watch?: (fn: () => void) => () => void
}

export const WIKILINK = /^(!?)\[\[([^[\]\n]+?)\]\]/

export function linkParts(inner: string) {
  const bar = inner.indexOf('|')
  const target = (bar < 0 ? inner : inner.slice(0, bar)).replace(/\\+$/, '').trim()
  const alias = bar < 0 ? '' : inner.slice(bar + 1).trim()
  return { target: target.replace(/#.*$/, ''), label: alias || target }
}

export function tagRanges(text: string): { from: number; to: number; name: string }[] {
  return [...text.matchAll(/(^|[\s(])#([\p{L}\p{N}_/-]+)/gu)]
    .filter((m) => !/^\d+$/.test(m[2]))
    .map((m) => {
      const from = m.index + m[1].length
      return { from, to: from + 1 + m[2].length, name: m[2] }
    })
}

export const isImagePath = (path: string) => /\.(png|jpe?g|gif|webp|svg|bmp)$/i.test(path)
const FILE_EXT = new Set(['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg', 'bmp', 'ico', 'avif', 'mp4', 'webm', 'mov', 'mkv', 'avi', 'mp3', 'wav', 'ogg', 'flac', 'm4a', 'glb', 'gltf', 'fbx', 'obj', 'blend', 'pdf', 'docx', 'xlsx', 'pptx', 'txt', 'csv', 'json', 'lua', 'luau', 'ts', 'js', 'py', 'rs', 'toml', 'yaml', 'yml', 'canvas', 'rbxm', 'rbxl', 'rbxmx', 'rbxlx', 'psd', 'tga', 'tif', 'tiff', 'doc', 'xls', 'ppt', 'odt', 'rtf', 'xml', 'html', 'htm', 'css', 'scss', 'tsx', 'jsx', 'svelte', 'vue', 'mjs', 'cjs', 'sh', 'ps1', 'bat', 'c', 'cpp', 'h', 'cs', 'go', 'java', 'rb', 'php', 'sql', 'ini', 'cfg', 'env', 'lock', 'log', 'zip', 'rar', '7z', 'tar', 'gz'])

export const isFileTarget = (target: string) => FILE_EXT.has(/\.([A-Za-z0-9]+)$/.exec(target.trim())?.[1].toLowerCase() ?? '')
export const isNoteTarget = (target: string) => !!target.trim() && !isFileTarget(target)

const loadInto = (img: HTMLImageElement, target: string, host?: NoteHost) => {
  if (!host || /^(data:|https?:)/i.test(target)) return void (img.src = target)
  void host.image(target).then((url) => {
    if (url) img.src = url
    else img.classList.add('missing')
  })
}

export function reloadImages(root: HTMLElement, host: NoteHost, onlyMissing = false) {
  for (const img of root.querySelectorAll<HTMLImageElement>(onlyMissing ? 'img.embed.missing' : 'img.embed')) {
    const m = WIKILINK.exec(img.dataset.wikilink ?? '')
    if (!m) continue
    img.classList.remove('missing')
    loadInto(img, linkParts(m[2]).target, host)
  }
}

export function markMissing(root: HTMLElement, host: NoteHost) {
  for (const a of root.querySelectorAll<HTMLAnchorElement>('a.wl')) {
    const m = WIKILINK.exec(a.dataset.wikilink ?? '')
    a.classList.toggle('missing', !!m && !!host.missing?.(linkParts(m[2]).target))
  }
}

const NO_RENDER: RenderHost = { image: () => null, exists: () => true }

const BOOK = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 19.5v-15A2.5 2.5 0 0 1 6.5 2H19a1 1 0 0 1 1 1v18a1 1 0 0 1-1 1H6.5a1 1 0 0 1 0-5H20"/></svg>'

const isTag = (e: Event) => (e.target as HTMLElement).closest<HTMLElement>('[data-tag]')

function mdBox(host?: NoteHost, check?: (line: number) => void) {
  const el = document.createElement('div')
  el.className = 'md'
  const folds: Record<number, string> = {}
  const h: MdHandlers = { check, open: (t) => host?.open(t), url: (u) => host?.url?.(u), fold: (i, state) => (folds[i] = state) }
  el.addEventListener('click', (e) => {
    const tag = isTag(e)
    if (tag) host?.tag?.(tag.dataset.tag ?? '')
    else handleMdClick(e, h)
  })
  el.addEventListener('keydown', (e) => handleMdKey(e, h))
  const show = (src: string, readonly = false) => {
    el.innerHTML = renderMarkdown(src, host?.render ?? NO_RENDER, { readonly })
    applyFolds(el, folds)
  }
  return { el, show }
}

export const CALLOUT = /^>\s?\[!/

export const isCallout = (raw: string) => CALLOUT.test(raw)

const inside = (e: Event) => !/^drag|^drop$/.test(e.type) && !!(e.target as HTMLElement).closest?.('.md, textarea, .eh')

function calloutView(node: PMNode, view: EditorView, getPos: () => number | undefined, host?: NoteHost) {
  let current = node
  let field: HTMLTextAreaElement | null = null
  const dom = document.createElement('div')
  dom.className = 'callout-view'
  dom.contentEditable = 'false'
  const commit = (raw: string) => {
    const pos = getPos()
    if (pos === undefined || view.isDestroyed || raw === current.attrs.raw) return
    view.dispatch(raw.trim() ? view.state.tr.setNodeMarkup(pos, undefined, { ...current.attrs, raw }) : view.state.tr.delete(pos, pos + current.nodeSize))
  }
  const box = mdBox(host, (line) => commit(toggleTask(current.attrs.raw, line)))
  const show = () => {
    field = null
    box.show(current.attrs.raw)
    dom.replaceChildren(box.el)
  }
  const edit = () => {
    const f = document.createElement('textarea')
    f.className = 'callout-src'
    f.spellcheck = false
    f.value = current.attrs.raw
    f.setAttribute('aria-label', 'Callout source')
    f.addEventListener('input', () => f.value.trim() && commit(f.value))
    f.addEventListener('blur', () => {
      commit(f.value)
      if (field === f) show()
    })
    f.addEventListener('keydown', (e) => {
      if (e.key !== 'Escape') return
      e.preventDefault()
      f.blur()
    })
    field = f
    dom.replaceChildren(f)
    f.focus()
  }
  dom.addEventListener('click', (e) => {
    if (!field && !mdAction(e.target) && !isTag(e)) edit()
  })
  dom.addEventListener('callout-edit', () => !field && edit())
  show()
  const off = host?.watch?.(() => !field && show())
  return {
    dom,
    update: (next: PMNode) => {
      if (next.type !== current.type || (!field && !isCallout(next.attrs.raw))) return false
      current = next
      if (!field) show()
      return true
    },
    stopEvent: inside,
    ignoreMutation: () => true,
    destroy: () => off?.(),
  }
}

function embedView(raw: string, host: NoteHost) {
  const inner = WIKILINK.exec(raw)?.[2] ?? ''
  const bar = inner.indexOf('|')
  const ref = (bar < 0 ? inner : inner.slice(0, bar)).trim()
  const hash = ref.indexOf('#')
  const target = (hash < 0 ? ref : ref.slice(0, hash)).trim()
  const heading = hash < 0 ? '' : ref.slice(hash + 1).trim()
  const dom = document.createElement('div')
  dom.className = 'note-embed'
  dom.contentEditable = 'false'
  dom.dataset.wikilink = raw
  const head = document.createElement('div')
  head.className = 'eh'
  head.innerHTML = BOOK
  const name = document.createElement('a')
  name.textContent = target.slice(target.lastIndexOf('/') + 1).replace(/\.md$/i, '')
  name.tabIndex = 0
  name.setAttribute('role', 'link')
  const state = document.createElement('small')
  head.append(name, ...(heading ? [Object.assign(document.createElement('span'), { textContent: `#${heading}` })] : []), state)
  const box = mdBox(host)
  dom.append(head, box.el)
  const go = (e: Event) => {
    e.preventDefault()
    host.open(target)
  }
  name.addEventListener('click', go)
  name.addEventListener('keydown', (e) => e.key === 'Enter' && go(e))
  let seq = 0
  const load = () => {
    const mine = ++seq
    void (host.read?.(target, heading) ?? Promise.resolve(null)).catch(() => null).then((text) => {
      if (mine !== seq) return
      dom.classList.toggle('missing', text === null)
      state.textContent = text === null ? 'Not created' : ''
      box.show(text ?? '', true)
    })
  }
  load()
  const off = host.watch?.(load)
  return { dom, stopEvent: inside, ignoreMutation: () => true, destroy: () => off?.() }
}

const Wikilink = Node.create<{ host?: NoteHost }>({
  name: 'wikilink',
  inline: true,
  group: 'inline',
  atom: true,
  selectable: true,
  addOptions: () => ({ host: undefined }),
  addAttributes: () => ({ raw: { default: '' } }),
  parseHTML: () => [{ tag: 'span[data-wikilink]', getAttrs: (el) => ({ raw: (el as HTMLElement).dataset.wikilink }) }],
  renderHTML: ({ node, HTMLAttributes }) => ['span', mergeAttributes(HTMLAttributes, { 'data-wikilink': node.attrs.raw, class: 'wl' }), node.attrs.raw],
  addNodeView() {
    const host = this.options.host
    return ({ node }) => {
      const m = WIKILINK.exec(node.attrs.raw)
      const { target, label } = linkParts(m?.[2] ?? '')
      if (m?.[1] && host?.read && isNoteTarget(target)) return embedView(node.attrs.raw, host)
      if (m?.[1] && isImagePath(target)) {
        const img = document.createElement('img')
        img.className = 'embed'
        img.alt = label
        img.dataset.wikilink = node.attrs.raw
        loadInto(img, target, host)
        return { dom: img }
      }
      const a = document.createElement('a')
      a.className = 'wl'
      a.textContent = label
      a.dataset.wikilink = node.attrs.raw
      a.classList.toggle('missing', !!host?.missing?.(target))
      a.addEventListener('mousedown', (e) => {
        e.preventDefault()
        host?.open(target)
      })
      return { dom: a }
    }
  },
  addInputRules() {
    return [
      new InputRule({
        find: /(!?\[\[[^[\]\n]+?\]\])$/,
        handler: ({ state, range, match }) => void state.tr.replaceWith(range.from, range.to, this.type.create({ raw: match[1] })),
      }),
    ]
  },
  markdownTokenizer: {
    name: 'wikilink',
    level: 'inline',
    start: (src) => {
      const i = src.indexOf('[[')
      return i > 0 && src[i - 1] === '!' ? i - 1 : i
    },
    tokenize: (src) => {
      const m = WIKILINK.exec(src)
      return m ? { type: 'wikilink', raw: m[0] } : undefined
    },
  },
  parseMarkdown: (token, h) => h.createNode('wikilink', { raw: token.raw }),
  renderMarkdown: (node) => node.attrs?.raw ?? '',
})

const NoteImage = Image.extend<ImageOptions & { host?: NoteHost }>({
  addOptions() {
    return { ...this.parent!(), host: undefined }
  },
  addNodeView() {
    const host = this.options.host
    return ({ node }) => {
      const img = document.createElement('img')
      img.className = 'embed'
      img.alt = node.attrs.alt ?? ''
      loadInto(img, decodeURI(node.attrs.src ?? ''), host)
      return { dom: img }
    }
  },
})

const RawBlock = Node.create<{ host?: NoteHost }>({
  name: 'rawBlock',
  group: 'block',
  atom: true,
  addOptions: () => ({ host: undefined }),
  addAttributes: () => ({ raw: { default: '' } }),
  parseHTML: () => [{ tag: 'pre[data-raw]', getAttrs: (el) => ({ raw: (el as HTMLElement).dataset.raw }) }],
  renderHTML: ({ node }) => ['pre', { 'data-raw': node.attrs.raw, class: 'raw' }, node.attrs.raw],
  renderMarkdown: (node) => node.attrs?.raw ?? '',
  addKeyboardShortcuts: () => ({
    Enter: ({ editor }) => {
      const sel = editor.state.selection
      if (!(sel instanceof NodeSelection) || sel.node.type.name !== 'rawBlock' || !isCallout(sel.node.attrs.raw)) return false
      editor.view.nodeDOM(sel.from)?.dispatchEvent(new Event('callout-edit'))
      return true
    },
  }),
  addNodeView() {
    const host = this.options.host
    return ({ node, view, getPos }) => {
      if (isCallout(node.attrs.raw)) return calloutView(node, view, getPos, host)
      const pre = document.createElement('pre')
      pre.className = 'raw'
      pre.textContent = node.attrs.raw
      return { dom: pre }
    }
  },
})

const Tags = Extension.create<{ host?: NoteHost }>({
  name: 'tags',
  addOptions: () => ({ host: undefined }),
  addProseMirrorPlugins() {
    const host = this.options.host
    const build = (doc: PMNode) => {
      const found: Decoration[] = []
      doc.descendants((node, pos) => {
        if (!node.isTextblock) return true
        if (node.type.spec.code) return false
        const text = node.textBetween(0, node.content.size, undefined, '\ufffc')
        for (const t of tagRanges(text)) {
          const from = pos + 1 + t.from
          if (doc.resolve(from + 1).marks().some((m) => m.type.name === 'code')) continue
          found.push(Decoration.inline(from, pos + 1 + t.to, { class: 'tag', 'data-tag': t.name }))
        }
        return false
      })
      return DecorationSet.create(doc, found)
    }
    const tags: Plugin<DecorationSet> = new Plugin<DecorationSet>({
      state: { init: (_, state) => build(state.doc), apply: (tr, old) => (tr.docChanged ? build(tr.doc) : old) },
      props: {
        decorations: (state): DecorationSet | undefined => tags.getState(state),
        handleClick: (_view, _pos, e) => {
          const tag = isTag(e)
          if (!tag || !host?.tag) return false
          host.tag(tag.dataset.tag ?? '')
          return true
        },
      },
    })
    return [tags]
  },
})

export const BLOCKS = ['paragraph', 'heading', 'blockquote', 'bulletList', 'orderedList', 'taskList', 'codeBlock', 'horizontalRule', 'table', 'rawBlock']

const Source = Extension.create({
  name: 'source',
  addGlobalAttributes: () => [
    {
      types: BLOCKS,
      attributes: Object.fromEntries(['src', 'ser', 'gap', 'idx'].map((k) => [k, { default: null, keepOnSplit: false, rendered: false }])),
    },
  ],
})

export const noteExtensions = (host?: NoteHost, placeholder = 'Type / for blocks'): AnyExtension[] => [
  StarterKit.configure({ underline: false, paragraph: false, link: { openOnClick: false, autolink: false } }),
  Paragraph.extend({ renderMarkdown: (node, h) => (node.content?.length ? h.renderChildren(node.content) : '') }),
  TaskList,
  TaskItem.configure({ nested: true }),
  Table.extend({ renderMarkdown: (node, h) => renderTableToMarkdown(node, h).replace(/^\n+|\n+$/g, '') }).configure({ resizable: false }),
  TableRow,
  TableHeader,
  TableCell,
  NoteImage.configure({ host, inline: true }),
  Wikilink.configure({ host }),
  RawBlock.configure({ host }),
  Tags.configure({ host }),
  Source,
  Placeholder.configure({ placeholder }),
  Markdown.configure({ indentation: { style: 'space', size: 2 } }),
]

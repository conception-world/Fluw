import { Extension, type Editor, type Range } from '@tiptap/core'
import { PluginKey } from '@tiptap/pm/state'
import Suggestion, { type SuggestionOptions, type SuggestionProps, type SuggestionKeyDownProps } from '@tiptap/suggestion'

export type Block = { label: string; run: (editor: Editor) => void }

export const blocks = (pickImage: () => void): Block[] => [
  { label: 'Text', run: (e) => e.chain().focus().setParagraph().run() },
  { label: 'Heading 1', run: (e) => e.chain().focus().setHeading({ level: 1 }).run() },
  { label: 'Heading 2', run: (e) => e.chain().focus().setHeading({ level: 2 }).run() },
  { label: 'Heading 3', run: (e) => e.chain().focus().setHeading({ level: 3 }).run() },
  { label: 'Bulleted list', run: (e) => e.chain().focus().toggleBulletList().run() },
  { label: 'Numbered list', run: (e) => e.chain().focus().toggleOrderedList().run() },
  { label: 'To-do list', run: (e) => e.chain().focus().toggleTaskList().run() },
  { label: 'Table', run: (e) => e.chain().focus().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run() },
  { label: 'Image', run: () => pickImage() },
  { label: 'Quote', run: (e) => e.chain().focus().toggleBlockquote().run() },
  { label: 'Code', run: (e) => e.chain().focus().toggleCodeBlock().run() },
]

export const matchBlocks = <T extends { label: string }>(all: T[], query: string) => {
  const q = query.trim().toLowerCase()
  return all.filter((b) => b.label.toLowerCase().split(/[\s-]+/).some((w) => w.startsWith(q)))
}

export type SuggestView<T> = {
  show: (props: SuggestionProps<T, T>) => void
  hide: () => void
  key: (e: KeyboardEvent) => boolean
}

const suggest = <T>(name: string, char: string, items: (query: string) => T[], run: (editor: Editor, range: Range, item: T) => void, view: SuggestView<T>, extra: Partial<SuggestionOptions<T, T>> = {}) =>
  Extension.create({
    name,
    addProseMirrorPlugins() {
      return [
        Suggestion<T, T>({
          pluginKey: new PluginKey(name),
          editor: this.editor,
          char,
          items: ({ query }) => items(query),
          command: ({ editor, range, props }) => run(editor, range, props),
          render: () => ({
            onStart: view.show,
            onUpdate: view.show,
            onExit: view.hide,
            onKeyDown: ({ event }: SuggestionKeyDownProps) => view.key(event),
          }),
          ...extra,
        }),
      ]
    },
  })

export const Slash = (all: () => Block[], view: SuggestView<Block>) =>
  suggest('slash', '/', (q) => matchBlocks(all(), q), (editor, range, b) => {
    editor.chain().focus().deleteRange(range).run()
    b.run(editor)
  }, view)

export type LinkPick = { label: string; path: string; hit: number[]; folder: string; image: boolean; alias: string }

export const linkQuery = (query: string) => {
  const bar = query.indexOf('|')
  return bar < 0 ? { name: query, alias: '' } : { name: query.slice(0, bar), alias: query.slice(bar) }
}

export function linkInsert(range: Range, before: string, text: string, alias: string) {
  const bang = before === '!'
  return { from: bang ? range.from - 1 : range.from, to: range.to, raw: `${bang ? '!' : ''}[[${text}${alias}]]` }
}

export const WikiSuggest = (items: (query: string) => LinkPick[], text: (pick: LinkPick) => string, view: SuggestView<LinkPick>) =>
  suggest('wikiSuggest', '[[', items, (editor, range, pick) => {
    const before = range.from > 1 ? editor.state.doc.textBetween(range.from - 1, range.from) : ''
    const { from, to, raw } = linkInsert(range, before, text(pick), pick.alias)
    editor.chain().focus().deleteRange({ from, to }).insertContent({ type: 'wikilink', attrs: { raw } }).run()
  }, view, { allowSpaces: true, allowedPrefixes: null })

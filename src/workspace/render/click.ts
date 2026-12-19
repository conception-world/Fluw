export const MD_INTERACTIVE = 'input[data-line], a[data-wikilink], a[data-href], .callout[data-fold] > .callout-title'

export type MdAction = { kind: 'check'; line: number } | { kind: 'open'; target: string } | { kind: 'url'; url: string } | { kind: 'fold'; callout: HTMLElement }

export type MdHandlers = {
  check?: (line: number) => void
  open: (target: string) => void
  url: (url: string) => void
  fold?: (index: number, state: string) => void
}

export function mdAction(target: EventTarget | null): MdAction | null {
  const el = target as HTMLElement | null
  const box = el?.closest<HTMLInputElement>('input[data-line]')
  if (box) return { kind: 'check', line: Number(box.dataset.line) }
  const wiki = el?.closest<HTMLElement>('a[data-wikilink]')
  if (wiki) return { kind: 'open', target: wiki.dataset.wikilink ?? '' }
  const href = el?.closest<HTMLElement>('a[data-href]')
  if (href) return { kind: 'url', url: href.dataset.href ?? '' }
  const callout = el?.closest<HTMLElement>('.callout-title')?.parentElement
  if (callout?.dataset.fold) return { kind: 'fold', callout }
  return null
}

export function toggleFold(callout: HTMLElement, root: HTMLElement, fold?: MdHandlers['fold']) {
  const next = callout.dataset.fold === 'closed' ? 'open' : 'closed'
  callout.dataset.fold = next
  fold?.([...root.querySelectorAll('.callout[data-fold]')].indexOf(callout), next)
}

export function applyFolds(root: HTMLElement, folds: Record<number, string>) {
  root.querySelectorAll<HTMLElement>('.callout[data-fold]').forEach((c, i) => {
    if (folds[i]) c.dataset.fold = folds[i]
  })
}

export function runMdAction(action: MdAction, root: HTMLElement, h: MdHandlers) {
  if (action.kind === 'check') h.check?.(action.line)
  else if (action.kind === 'open') h.open(action.target)
  else if (action.kind === 'url') h.url(action.url)
  else toggleFold(action.callout, root, h.fold)
}

export function guardMd(e: Event) {
  if ((e.target as HTMLElement).closest(MD_INTERACTIVE)) e.stopPropagation()
}

export function handleMdClick(e: MouseEvent, h: MdHandlers) {
  const action = mdAction(e.target)
  if (!action) return
  if (action.kind === 'check') {
    e.preventDefault()
    if (e.detail > 1) return
  }
  runMdAction(action, e.currentTarget as HTMLElement, h)
}

export function handleMdKey(e: KeyboardEvent, h: MdHandlers) {
  if (e.key !== 'Enter' && e.key !== ' ') return
  const action = mdAction(e.target)
  if (!action || (action.kind === 'check' && e.key === ' ')) return
  e.preventDefault()
  runMdAction(action, e.currentTarget as HTMLElement, h)
}

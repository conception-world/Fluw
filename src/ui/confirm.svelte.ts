export type Ask = { title: string; text: string; ok: string; alt?: string; info?: boolean }
export type Choice = 'ok' | 'alt' | 'cancel'

export const confirmState = $state<{ open: (Ask & { resolve: (choice: Choice) => void }) | null }>({ open: null })

export function choose(ask: Ask): Promise<Choice> {
  confirmState.open?.resolve('cancel')
  return new Promise((resolve) => {
    confirmState.open = { ...ask, resolve }
  })
}

export const confirm = (ask: Ask): Promise<boolean> => choose(ask).then((c) => c === 'ok')

export function settle(choice: Choice) {
  const open = confirmState.open
  confirmState.open = null
  open?.resolve(choice)
}

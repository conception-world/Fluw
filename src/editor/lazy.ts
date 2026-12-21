type Api = typeof import('./monaco')

let loading: Promise<Api> | null = null
const waiting: ((api: Api) => void)[] = []

export function loadMonaco(): Promise<Api> {
  return (loading ??= import('./monaco').then((api) => {
    for (const run of waiting.splice(0)) run(api)
    return api
  }))
}

export function onMonaco(run: (api: Api) => void): void {
  if (loading) void loading.then(run)
  else waiting.push(run)
}

export function sleeper(after: number, stop: () => void): (open: number) => void {
  let timer: ReturnType<typeof setTimeout> | undefined
  return (open) => {
    clearTimeout(timer)
    timer = open > 0 ? undefined : setTimeout(stop, after)
  }
}

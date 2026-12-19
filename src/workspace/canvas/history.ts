export class History<T> {
  private past: T[] = []
  private future: T[] = []

  constructor(private limit = 50) {}

  push(state: T) {
    this.past.push(state)
    if (this.past.length > this.limit) this.past.shift()
    this.future = []
  }

  undo(current: T): T | undefined {
    const prev = this.past.pop()
    if (prev !== undefined) this.future.push(current)
    return prev
  }

  clear() {
    this.past = []
    this.future = []
  }

  redo(current: T): T | undefined {
    const next = this.future.pop()
    if (next !== undefined) this.past.push(current)
    return next
  }
}

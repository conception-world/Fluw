import type { NightSettings } from './ipc'

type Field<K extends keyof NightSettings> = {
  key: K
  label: string
  help: string
  hint: string
  show: (n: NightSettings) => string
  parse: (text: string) => NightSettings[K] | null
}

export type NightField = Field<'start'> | Field<'ceiling'> | Field<'hours'>

const whole = (text: string, unit: string, min: number, max: number): number | null => {
  const match = new RegExp(`^(\\d+)\\s*${unit}?$`, 'i').exec(text.trim())
  const value = match ? Number(match[1]) : NaN
  return value >= min && value <= max ? value : null
}

const time = (text: string): string | null => {
  const match = /^(\d{1,2}):(\d{2})$/.exec(text.trim())
  if (!match || Number(match[1]) > 23 || Number(match[2]) > 59) return null
  return `${match[1].padStart(2, '0')}:${match[2]}`
}

export const NIGHT_FIELDS: NightField[] = [
  { key: 'start', label: 'Start at', help: 'Queued messages start at this time', hint: 'Enter a time like 23:00', show: (n) => n.start, parse: time },
  {
    key: 'ceiling',
    label: 'Stop at usage',
    help: 'No new message starts once the account in use passes this much of its 5h or weekly limit',
    hint: 'Enter a share from 1% to 100%',
    show: (n) => `${n.ceiling}%`,
    parse: (t) => whole(t, '%', 1, 100),
  },
  {
    key: 'hours',
    label: 'Run for at most',
    help: 'Whatever is still queued after this waits for the next night',
    hint: 'Enter from 1h to 12h',
    show: (n) => `${n.hours}h`,
    parse: (t) => whole(t, 'h', 1, 12),
  },
]

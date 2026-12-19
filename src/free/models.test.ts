import { describe, expect, it } from 'vitest'
import type { FreeModel } from './ipc'
import { addFavorite, favoriteModels, freeModelLabel, menuModels, missingHint, removeFavorite, searchModels } from './models'

const models: FreeModel[] = [
  { id: 'deepseek-v4.1-flash', name: 'DeepSeek V4.1 Flash', available: false, platforms: ['Zro'] },
  { id: 'glm-5.3', name: 'GLM 5.3', available: true, platforms: ['Router9'] },
  { id: 'glm-5.3-flash', name: 'GLM 5.3 Flash', available: true, platforms: ['NVIDIA NIM', 'BlazeAPI'] },
  { id: 'qwen3.5-max', name: 'Qwen3.5 Max', available: false, platforms: [] },
]

describe('free models', () => {
  it('lists favorites in file order and keeps a vanished one as unavailable', () => {
    const list = favoriteModels(['glm-5.3-flash', 'gone-model', 'deepseek-v4.1-flash'], models)
    expect(list.map((m) => [m.id, m.name, m.available])).toEqual([
      ['glm-5.3-flash', 'GLM 5.3 Flash', true],
      ['gone-model', 'gone-model', false],
      ['deepseek-v4.1-flash', 'DeepSeek V4.1 Flash', false],
    ])
  })
  it('tells which key is missing', () => {
    expect(missingHint(models[0])).toBe('Add a Zro key in Settings → Free models')
    expect(missingHint(models[3])).toBe('Not available right now')
  })
  it('adds the current model to the menu when it is not a favorite', () => {
    expect(menuModels(['glm-5.3-flash'], models, 'glm-5.3-flash').map((m) => m.id)).toEqual(['glm-5.3-flash'])
    expect(menuModels(['glm-5.3-flash'], models, 'glm-5.3').map((m) => m.id)).toEqual(['glm-5.3-flash', 'glm-5.3'])
    expect(menuModels(['glm-5.3-flash'], models, '').map((m) => m.id)).toEqual(['glm-5.3-flash'])
  })
  it('labels auto and unknown ids', () => {
    expect(freeModelLabel('', models)).toBe('Auto')
    expect(freeModelLabel('glm-5.3', models)).toBe('GLM 5.3')
    expect(freeModelLabel('x-1', models)).toBe('x-1')
  })
  it('searches by name and keeps every model for an empty query', () => {
    expect(searchModels('', models).map((h) => h.model.id)).toEqual(models.map((m) => m.id))
    expect(searchModels('flash', models).map((h) => h.model.id)).toEqual(['glm-5.3-flash', 'deepseek-v4.1-flash'])
    expect(searchModels('glm', models)[0].indices).toEqual([0, 1, 2])
    expect(searchModels('zzz', models)).toEqual([])
  })
  it('adds once and removes', () => {
    expect(addFavorite(['a'], 'b')).toEqual(['a', 'b'])
    expect(addFavorite(['a', 'b'], 'a')).toEqual(['a', 'b'])
    expect(removeFavorite(['a', 'b'], 'a')).toEqual(['b'])
  })
})

import { filterBy } from '../palette/fuzzy'
import type { FreeModel } from './ipc'

export const missingHint = (model: FreeModel): string =>
  model.platforms.length ? `Add a ${model.platforms[0]} key in Settings → Free models` : 'Not available right now'

const find = (id: string, models: FreeModel[]): FreeModel => models.find((m) => m.id === id) ?? { id, name: id, available: false, platforms: [] }

export const favoriteModels = (favorites: string[], models: FreeModel[]): FreeModel[] => favorites.map((id) => find(id, models))

export const menuModels = (favorites: string[], models: FreeModel[], current: string): FreeModel[] =>
  current && !favorites.includes(current) ? [...favoriteModels(favorites, models), find(current, models)] : favoriteModels(favorites, models)

export const freeModelLabel = (id: string, models: FreeModel[]): string => (id ? find(id, models).name : 'Auto')

export const searchModels = (query: string, models: FreeModel[]): { model: FreeModel; indices: number[] }[] =>
  filterBy(query.trim(), models, (m) => m.name, models.length).map(({ item, indices }) => ({ model: item, indices }))

export const addFavorite = (favorites: string[], id: string): string[] => (favorites.includes(id) ? favorites : [...favorites, id])

export const removeFavorite = (favorites: string[], id: string): string[] => favorites.filter((f) => f !== id)

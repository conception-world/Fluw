export type Tool = 'vault' | 'notes' | 'kanban' | 'canvas'
export type SpaceInfo = { root: string | null; tools: Record<Tool, boolean> }
export type SpaceItem = { tool: Tool; path: string; name: string; dir: boolean; modified: number }

export type IndexLink = { target: string; line: number; embed: boolean }
export type IndexNote = { path: string; name: string; links: IndexLink[]; tags: string[] }
export type Hit = { path: string; line: number; text: string }
export type Renamed = { path: string; links: number; failed: string[] }

export const TOOLS: Tool[] = ['vault', 'notes', 'kanban', 'canvas']

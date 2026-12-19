import { Folder, GitBranch, Layers, MessageSquare, Moon, Search } from '@lucide/svelte'
import type { View } from '../lib/layout'
import type { IconComponent } from '../ui/types'

export const VIEWS: { id: View; label: string; icon: IconComponent; empty?: string }[] = [
  { id: 'chats', label: 'Chats', icon: MessageSquare },
  { id: 'files', label: 'Files', icon: Folder },
  { id: 'search', label: 'Search', icon: Search },
  { id: 'git', label: 'Git', icon: GitBranch },
  { id: 'night', label: 'Tonight', icon: Moon },
  { id: 'work', label: 'Workspace', icon: Layers },
]


import { toast } from '../ui/toast.svelte'
import { yeetPluginInstall } from './ipc'

export async function installPlugin(): Promise<boolean> {
  try {
    await yeetPluginInstall()
    toast("Yeet plugin installed. Restart Studio if it's open")
    return true
  } catch (e) {
    toast(String(e))
    return false
  }
}

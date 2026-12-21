import '@fontsource/ibm-plex-sans/400.css'
import '@fontsource/ibm-plex-sans/500.css'
import '@fontsource/ibm-plex-sans/600.css'
import '@fontsource/ibm-plex-mono/400.css'
import '@fontsource/ibm-plex-mono/500.css'
import './styles/tokens.css'
import './styles/base.css'
import { mount } from 'svelte'
import App from './App.svelte'
import { loadLayout } from './frame/layout.svelte'
import { windowFocus } from './lib/ipc'

addEventListener('focus', () => void windowFocus(true))
addEventListener('blur', () => void windowFocus(false))

loadLayout().finally(() => mount(App, { target: document.getElementById('app')! }))

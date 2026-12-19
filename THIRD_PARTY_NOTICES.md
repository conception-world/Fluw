# Third-party notices

Fluw is MIT licensed. The installer also carries, or downloads on first use, the software below.
Each part keeps its own license. The full dependency lists, with versions, are in
`package-lock.json` and `src-tauri/Cargo.lock`.

## Shipped in the installer

| Software | License | Source |
|----------|---------|--------|
| FreeLLMAPI 0.16.75 (Free models router) | MIT, copyright 2026 Tashfeen Ahmed. The license file ships next to the router | https://github.com/tashfeenahmed/freellmapi |
| Node.js 26.15.1 (`node.exe`, runs the router) | MIT, plus the licenses of the libraries it bundles | https://github.com/nodejs/node/blob/main/LICENSE |
| Yeet daemon 0.7.0 | MIT | https://github.com/conception-world/Yeet |
| Tauri and its plugins | MIT or Apache-2.0 | https://github.com/tauri-apps/tauri |
| Monaco Editor | MIT | https://github.com/microsoft/monaco-editor |
| xterm.js | MIT | https://github.com/xtermjs/xterm.js |
| three.js | MIT | https://github.com/mrdoob/three.js |
| Tiptap | MIT | https://github.com/ueberdosis/tiptap |
| markdown-it | MIT | https://github.com/markdown-it/markdown-it |
| Lucide icons | ISC | https://github.com/lucide-icons/lucide |
| IBM Plex Sans and IBM Plex Mono (through Fontsource) | SIL Open Font License 1.1 | https://github.com/IBM/plex |
| Rust crates compiled into `fluw.exe`, listed in `src-tauri/Cargo.lock` | Mostly MIT or Apache-2.0. `cssparser`, `cssparser-macros`, `selectors`, `dtoa-short` and `option-ext` are MPL-2.0 and used unmodified | https://crates.io |

## Downloaded on first use

| Software | License | Source |
|----------|---------|--------|
| luau-lsp 1.70.1 (checked against a fixed SHA-256) and its Roblox type definitions | MIT | https://github.com/JohnnyMorganz/luau-lsp |
| Roblox API documentation (`api-docs/en-us.json`) | The repository states no license. Fluw downloads the file from there and doesn't ship it | https://github.com/MaximumADHD/Roblox-Client-Tracker |

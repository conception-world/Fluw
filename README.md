# Fluw

Fluw is a desktop IDE for making Roblox games with AI agents. You write and review code next to
Claude Code or Codex, and Fluw keeps the agents connected to your place in Roblox Studio.

- **Editor:** file tree, tabs and splits, Luau checks through luau-lsp, search, terminals, Git,
  Markdown and 3D previews.
- **Agents:** chats with Claude Code, Codex or free models, with review and undo for every change
  an agent makes. Auto picks the agent for you.
- **Roblox Studio:** agents read and edit the open place through the Studio MCP. Studio output
  and Test in Studio work from inside Fluw.
- **Planning:** a lead agent, an inbox, a night queue that works while you're away, notes, a
  kanban board and a canvas.

Fluw runs on Windows 10 and 11 (x64). Every feature is explained on the site:
https://conception-world.github.io/Fluw/

## What you need

- **Claude Code or Codex**, signed in with your own account: Claude Code with your Claude
  account, Codex with your ChatGPT account. Fluw's home screen installs either one and signs you
  in. Fluw starts the official CLI. It doesn't proxy or store your conversations anywhere else.
  - Claude Code: https://code.claude.com/docs/en/setup
  - Codex: https://developers.openai.com/codex/cli
- **Roblox Studio** with the Studio MCP turned on. In Studio, open Assistant, choose … › Manage MCP
  Servers and turn on Enable Studio as MCP server. Then press Connect under Get set up on Fluw's
  home screen.
- **Git**, for the Git panel and for cloning projects: https://git-scm.com/downloads/win

Optional:

- **Free models.** Fluw ships the [FreeLLMAPI](https://github.com/tashfeenahmed/freellmapi)
  router. Add keys from the free tiers you want to use under Settings › Free models. The keys stay
  in the Windows Credential Manager, and requests go from your computer straight to each provider.
- **The Yeet plugin** keeps files on disk and the place in sync, so you can work on scripts as
  files. Fluw works without it. Install it from Fluw's home screen, or open a project and choose
  Set up Yeet from the Studio chip, which walks you through the steps.

## Install

1. Download `Fluw_<version>_x64-setup.exe` from the
   [latest release](https://github.com/conception-world/Fluw/releases/latest).
2. Run it. The installer is not code-signed yet, so Windows SmartScreen may say "Windows protected
   your PC". Choose **More info**, then **Run anyway**.

Fluw checks for a new version each time it opens and asks before installing it. Updates are
signed, and Fluw refuses an update whose signature doesn't match.

## Your data

- Fluw keeps its settings, chats and notes in `%APPDATA%\io.github.conception-world.fluw`.
- Your first Claude Code and Codex sign-ins stay in their usual folders. Each extra account you
  add gets its own folder inside Fluw's data folder.
- If you sign in to more than one account of the same provider, Fluw moves to the next one when
  one hits its limit. Check your provider's terms before you add several accounts.

Besides the agents and the providers you choose, Fluw goes online to check GitHub for its own
updates, to download luau-lsp and the Roblox type definitions from GitHub, and to ask npm for the
latest Codex version.

## Build from source

You need Node.js 22 or newer, stable Rust, and a checkout of Yeet next to this one (Fluw bundles
its daemon).

```sh
git clone https://github.com/conception-world/Fluw
git clone --branch v0.7.0 https://github.com/conception-world/Yeet
cd Fluw
npm ci
npm run freellm
npm run yeet-daemon
npm run tauri dev
```

`npm run freellm` builds the Free models router with a pinned Node.js. `npm run yeet-daemon`
builds the Yeet daemon from `../Yeet`, or from `YEET_REPO` if you set it.

A local build keeps its data in `%APPDATA%\FluwNext` and doesn't update itself. Only the builds
published on the releases page do.

Tests:

```sh
npm test
npm run check
cd src-tauri && cargo test
```

## License

MIT. See [LICENSE](LICENSE). Fluw ships third-party software under its own licenses, listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Fluw is not affiliated with Roblox, Anthropic or OpenAI.

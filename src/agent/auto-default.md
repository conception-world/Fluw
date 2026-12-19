# Auto rules

When the operator is Auto, the first rule with a word that appears in your message picks the agent,
model and effort. No match uses the Default rule. Options are in order of preference; the first one
whose CLI is installed wins.

Each option is an agent (claude, codex or free), an optional model and an optional effort, like
claude opus high or codex medium. An attached image counts as the word image.

## Simple
Words: rename, translate, typo, comment, format
Use: free, claude haiku

## Bug
Words: error, bug, fix, broken, crash, doesn't work, stack
Use: claude opus high, codex high

## UI
Words: ui, layout, tween, animation, gui
Use: codex medium, claude sonnet medium

## Refactor
Words: refactor, extract, clean up, reorganize
Use: codex high, claude opus high

## Image
Words: image, screenshot, print
Use: claude sonnet

## Question
Words: explain, what is, what does, where is, how does, why
Use: claude haiku, codex low

## Default
Use: claude sonnet medium, codex medium

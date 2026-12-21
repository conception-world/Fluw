import type { editor } from 'monaco-editor'

export function fluwTheme(): editor.IStandaloneThemeData {
  const css = getComputedStyle(document.documentElement)
  const c = (name: string) => {
    const value = css.getPropertyValue(`--${name}`).trim()
    return /^#[0-9a-f]{3}$/i.test(value) ? `#${[...value.slice(1)].map((d) => d + d).join('')}` : value
  }
  const bare = (name: string) => c(name).slice(1)
  return {
    base: 'vs-dark',
    inherit: true,
    rules: [
      { token: '', foreground: bare('t1') },
      { token: 'identifier', foreground: bare('t1') },
      { token: 'keyword', foreground: bare('syn-kw') },
      { token: 'operator', foreground: bare('syn-kw') },
      { token: 'function', foreground: bare('syn-fn') },
      { token: 'builtin', foreground: bare('syn-bi') },
      { token: 'type', foreground: bare('syn-bi') },
      { token: 'string', foreground: bare('syn-str') },
      { token: 'string.escape', foreground: bare('syn-bi') },
      { token: 'number', foreground: bare('syn-num') },
      { token: 'comment', foreground: bare('syn-cm') },
      { token: 'delimiter', foreground: bare('t2') },
    ],
    colors: {
      'editor.background': c('surface'),
      'editorGutter.background': c('surface'),
      'editor.foreground': c('t1'),
      'editorLineNumber.foreground': c('t3'),
      'editorLineNumber.activeForeground': c('t1'),
      'editor.lineHighlightBackground': `${c('fill')}66`,
      'editor.lineHighlightBorder': '#00000000',
      'editor.selectionBackground': `${c('acc')}66`,
      'editor.inactiveSelectionBackground': `${c('acc')}33`,
      'editorCursor.foreground': c('acc-t'),
      'editorIndentGuide.background1': c('fill'),
      'editorIndentGuide.activeBackground1': c('fill-hover'),
      'editorWidget.background': c('raised'),
      'editorWidget.border': c('raised'),
      'editorSuggestWidget.background': c('raised'),
      'editorSuggestWidget.border': c('raised'),
      'editorSuggestWidget.selectedBackground': c('fill-hover'),
      'editorHoverWidget.background': c('raised'),
      'editorHoverWidget.border': c('raised'),
      'editorStickyScroll.background': c('surface'),
      'editorStickyScrollHover.background': c('fill'),
      'editorError.foreground': c('bad'),
      'editorWarning.foreground': c('warn'),
      'scrollbarSlider.background': `${c('t3')}40`,
      'scrollbarSlider.hoverBackground': `${c('t3')}66`,
      'diffEditor.insertedLineBackground': `${c('good')}14`,
      'diffEditor.removedLineBackground': `${c('bad')}14`,
      'diffEditor.insertedTextBackground': `${c('good')}2e`,
      'diffEditor.removedTextBackground': `${c('bad')}2e`,
      'diffEditorGutter.insertedLineBackground': `${c('good')}1f`,
      'diffEditorGutter.removedLineBackground': `${c('bad')}1f`,
      'diffEditor.diagonalFill': c('fill'),
      'diffEditor.border': '#00000000',
      'diffEditor.unchangedRegionBackground': c('raised'),
      'diffEditor.unchangedRegionForeground': c('t2'),
      focusBorder: '#00000000',
    },
  }
}

declare module 'monaco-editor/platform/actions/common/actions.js' {
  export const MenuId: { EditorContext: unknown }
  export const MenuRegistry: { getMenuItems(id: unknown): { submenu?: unknown; title?: unknown; command?: { id: string }; when?: unknown }[] }
}

declare module 'monaco-editor/platform/contextkey/common/contextkey.js' {
  export const ContextKeyExpr: { false(): unknown }
}

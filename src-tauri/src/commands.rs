use crate::store::{DataDir, Layout, Recent};
use crate::windows;
use std::path::Path;
use tauri::{AppHandle, State};

#[tauri::command]
pub fn recent_list(data: State<'_, DataDir>) -> Vec<Recent> {
    data.existing_recent()
}

#[tauri::command]
pub async fn project_open(app: AppHandle, path: String) -> Result<(), String> {
    windows::open_project(&app, Path::new(&path))
}

#[tauri::command]
pub fn layout_get(data: State<'_, DataDir>, path: String) -> Layout {
    data.layout(&windows::key(&path))
}

#[tauri::command]
pub fn layout_set(data: State<'_, DataDir>, path: String, layout: Layout) -> Result<(), String> {
    data.set_layout(&windows::key(&path), layout)
}

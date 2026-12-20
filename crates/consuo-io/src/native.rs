use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use consuo_core::Project;

/// Saves a project atomically (write to sibling temp file, then rename).
pub fn save_project(project: &Project, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create directory {}", parent.display()))?;
        }
    }
    let json = serde_json::to_vec_pretty(project).context("failed to serialize project")?;
    let tmp_path = path.with_extension("consuo.tmp");
    fs::write(&tmp_path, &json)
        .with_context(|| format!("failed to write temporary file {}", tmp_path.display()))?;
    // On Windows, fs::rename may fail if destination exists on older filesystems; remove first if needed.
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp_path, path)
        .with_context(|| format!("failed to move {} to {}", tmp_path.display(), path.display()))?;
    Ok(())
}

pub fn load_project(path: &Path) -> Result<Project> {
    let bytes =
        fs::read(path).with_context(|| format!("failed to read project {}", path.display()))?;
    let project: Project =
        serde_json::from_slice(&bytes).with_context(|| format!("invalid .consuo file {}", path.display()))?;
    Ok(project)
}

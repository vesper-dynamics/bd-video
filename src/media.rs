//! Local media selection. No URLs, recursive discovery, or file writes.
use std::path::{Path, PathBuf};

pub const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mkv", "webm", "mov", "avi", "mpeg", "mpg", "ts", "m2ts", "ogv", "wmv",
];

fn checked(path: &Path, types: &[&str]) -> Result<PathBuf, String> {
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .ok_or("Choose a supported local file")?;
    if !types.iter().any(|t| extension.eq_ignore_ascii_case(t)) {
        return Err("Unsupported file extension".into());
    }
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    if !path.metadata().is_ok_and(|m| m.is_file() && m.len() > 0) {
        return Err("Choose a nonempty regular local file".into());
    }
    Ok(path)
}
pub fn video(path: &Path) -> Result<PathBuf, String> {
    checked(path, VIDEO_EXTENSIONS)
}
pub fn subtitle(path: &Path) -> Result<PathBuf, String> {
    checked(path, &["srt", "ass", "ssa", "vtt"])
}
pub fn name(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Video".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_remote_and_special_selection() {
        assert!(video(Path::new("https://example.com/video.mp4")).is_err());
        assert!(video(Path::new("/dev/null")).is_err());
        assert!(video(Path::new("example.m3u")).is_err());
        assert!(subtitle(Path::new("video.mp4")).is_err());
    }
}

//! Pure file shelf path helpers and deduplication rules.

#![forbid(unsafe_code)]

use std::path::Path;

pub const MAX_SHELF_ITEMS: usize = 30;
pub const MAX_THUMB_BYTES: u64 = 25 * 1024 * 1024;

pub fn is_image_extension(path: &str) -> bool {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp" | "tif" | "tiff"
    )
}

pub fn shelf_display_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| path.to_string())
}

pub fn dedup_shelf_paths(existing: &[String], incoming: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in incoming {
        if existing.iter().any(|x| x.eq_ignore_ascii_case(p))
            || out.iter().any(|x| x.eq_ignore_ascii_case(p))
        {
            continue;
        }
        out.push(p.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_image_extensions_and_dedups_case_insensitively() {
        assert!(is_image_extension(r"C:\pics\photo.PNG"));
        assert!(!is_image_extension(r"C:\docs\notes.md"));
        assert_eq!(shelf_display_name(r"C:\docs\notes.md"), "notes.md");

        let existing = vec![r"C:\Docs\A.txt".to_string()];
        let incoming = vec![
            r"c:\docs\a.txt".to_string(),
            r"C:\Docs\B.txt".to_string(),
            r"C:\Docs\b.txt".to_string(),
        ];
        assert_eq!(
            dedup_shelf_paths(&existing, &incoming),
            vec![r"C:\Docs\B.txt".to_string()]
        );
    }

    #[test]
    fn display_name_falls_back_to_path_without_file_name() {
        // Arrange & Act & Assert: root/empty paths keep the path itself.
        assert_eq!(shelf_display_name(""), "");
        assert_eq!(shelf_display_name(r"C:\"), r"C:\");
        assert_eq!(shelf_display_name("file.txt"), "file.txt");
    }

    #[test]
    fn image_extension_rejects_missing_and_non_ascii_extensions() {
        // Arrange & Act & Assert
        assert!(!is_image_extension(r"C:\docs\noext"));
        assert!(!is_image_extension(r"C:\pics\photo.ṕng"));
        assert!(is_image_extension(r"C:\pics\photo.Jpeg"));
        assert!(is_image_extension("photo.WEBP"));
    }

    #[test]
    fn dedup_returns_empty_for_empty_incoming_and_copies_new_paths() {
        // Arrange
        let existing = vec![r"C:\a.txt".to_string()];

        // Act & Assert
        assert!(dedup_shelf_paths(&existing, &[]).is_empty());
        assert_eq!(
            dedup_shelf_paths(&[], &[r"C:\b.txt".to_string()]),
            vec![r"C:\b.txt".to_string()]
        );
    }
}

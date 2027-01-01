//! BoundaryWalker (U1 security-design §3, L2): the one walk policy shared by
//! the scanner and the stamper, so the two cannot drift apart.
//!
//! - Rooted at the canonical NOTES or PAGES path; never ascends.
//! - Never follows links. Any entry whose own metadata says it is a symbolic
//!   link, file or folder, is skipped and reported (NFR5.3, NFR5.6). A linked
//!   `.md` would otherwise pass an `is_file` test, which follows the link, and
//!   be published or stamped through.
//! - Skips entries whose name starts with `.` or equals `Drafts`, with their
//!   whole subtree, silently (BR1.4).
//! - Yields only regular `.md` files, sorted by path (BR1.7).
//!
//! A second walk, `draft_notes`, lists the notes that the first one skips
//! in `Drafts`, by name alone. It opens no file and feeds neither the scan
//! nor the stamper: the run asks it one question, whether a link that names
//! no published note names a draft.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;
use walkdir::{DirEntry, WalkDir};

use crate::types::DraftNote;

/// Walk `root` and return `(markdown files, skipped links)`, both sorted.
/// The caller decides whether to print the skipped links (they are printed
/// once per run, from the first scan).
pub fn walk_markdown(root: &Path) -> Result<(Vec<PathBuf>, Vec<PathBuf>)> {
    let root = std::fs::canonicalize(root)
        .with_context(|| format!("failed to read folder {}", root.display()))?;
    let mut files = Vec::new();
    let mut skipped_links = Vec::new();

    let walk = WalkDir::new(&root)
        .follow_links(false)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !is_excluded(e));

    for entry in walk {
        let entry = entry.context("failed to read directory entry")?;
        if entry.depth() == 0 {
            continue;
        }
        if entry.path_is_symlink() {
            skipped_links.push(entry.into_path());
            continue;
        }
        if entry.file_type().is_file() && entry.path().extension().is_some_and(|ext| ext == "md") {
            files.push(entry.into_path());
        }
    }

    files.sort();
    skipped_links.sort();
    Ok((files, skipped_links))
}

/// The exact warning line for one skipped link (observability-design §2).
pub fn skipped_link_warning(path: &Path) -> String {
    format!("warning: skipped symbolic link {}", path.display())
}

/// The notes that wait in `Drafts` folders under `root`, sorted by path:
/// the regular `.md` files that `walk_markdown` leaves out because a folder
/// above them is named `Drafts`.
///
/// Only directory entries are read. No file is opened, so nothing of a
/// draft but its name and its place can reach the run. The rest of the walk
/// policy holds here too: rooted at the canonical `root`, never following a
/// link, never entering a dot entry. A link is skipped without a word: what
/// lies behind it is not read, so a note there is not known as a draft.
///
/// An entry that cannot be read is passed over in the same way. This walk
/// only widens what a link may name, so it never stops a run: whatever the
/// run publishes is read by `walk_markdown`, which does stop on an entry it
/// cannot read.
pub fn draft_notes(root: &Path) -> Result<Vec<DraftNote>> {
    let root = std::fs::canonicalize(root)
        .with_context(|| format!("failed to read folder {}", root.display()))?;
    let mut drafts = Vec::new();

    let walk = WalkDir::new(&root)
        .follow_links(false)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !is_hidden(e));

    for entry in walk {
        let Ok(entry) = entry else {
            continue;
        };
        if entry.depth() == 0 || entry.path_is_symlink() || !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "md") {
            continue;
        }
        let in_drafts = path
            .strip_prefix(&root)
            .ok()
            .and_then(Path::parent)
            .is_some_and(|folders| folders.iter().any(|folder| folder == "Drafts"));
        if !in_drafts {
            continue;
        }
        let name: String = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .nfc()
            .collect();
        drafts.push(DraftNote {
            name,
            file_path: entry.into_path(),
        });
    }

    drafts.sort_by(|a, b| a.file_path.cmp(&b.file_path));
    Ok(drafts)
}

/// Hidden entries and `Drafts` folders are never published (BR1.4).
fn is_excluded(entry: &DirEntry) -> bool {
    is_hidden(entry) || entry.file_name() == "Drafts"
}

/// An entry whose name starts with a dot.
fn is_hidden(entry: &DirEntry) -> bool {
    entry
        .file_name()
        .to_str()
        .is_some_and(|s| s.starts_with('.'))
}

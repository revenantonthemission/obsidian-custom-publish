//! U1 BoundaryWalker (security-design §3, L2): one walk policy for the scan
//! and the stamper (BR1.4, BR1.5; NFR5.1, NFR5.3, NFR5.6). Real folders and
//! real symbolic links in a temporary tree, never mocks.

mod common;

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use common::put;
use obsidian_press::walker::{draft_notes, walk_markdown};
use tempfile::TempDir;

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap()
}

/// File names relative to the walked root, in walk order.
fn names(root: &Path, files: &[PathBuf]) -> Vec<String> {
    let root = canonical(root);
    files
        .iter()
        .map(|f| f.strip_prefix(&root).unwrap().to_string_lossy().to_string())
        .collect()
}

#[test]
fn dot_entries_and_drafts_are_skipped_in_both_roots() {
    let tmp = TempDir::new().unwrap();
    for root in ["Notes", "Pages"] {
        let dir = tmp.path().join(root);
        put(&dir, "Kept.md", "x");
        put(&dir, ".hidden.md", "x");
        put(&dir, ".obsidian/workspace.md", "x");
        put(&dir, "Drafts/Draft.md", "x");
        put(&dir, "Topic/Drafts/Nested.md", "x");
        put(&dir, "Topic/Kept Too.md", "x");

        let (files, skipped) = walk_markdown(&dir).unwrap();

        assert_eq!(
            names(&dir, &files),
            vec!["Kept.md", "Topic/Kept Too.md"],
            "{root}"
        );
        assert!(skipped.is_empty(), "{root}");
    }
}

#[test]
fn a_symlinked_markdown_file_is_skipped_and_reported() {
    let tmp = TempDir::new().unwrap();
    let notes = tmp.path().join("Notes");
    let target = put(&notes, "Real.md", "real");
    symlink(&target, notes.join("Linked.md")).unwrap();

    let (files, skipped) = walk_markdown(&notes).unwrap();

    assert_eq!(names(&notes, &files), vec!["Real.md"]);
    assert_eq!(skipped, vec![canonical(&notes).join("Linked.md")]);
}

#[test]
fn a_symlinked_folder_is_skipped_and_reported() {
    let tmp = TempDir::new().unwrap();
    let notes = tmp.path().join("Notes");
    put(&notes, "Topic/Inside.md", "x");
    symlink(notes.join("Topic"), notes.join("Mirror")).unwrap();

    let (files, skipped) = walk_markdown(&notes).unwrap();

    assert_eq!(names(&notes, &files), vec!["Topic/Inside.md"]);
    assert_eq!(skipped, vec![canonical(&notes).join("Mirror")]);
}

#[test]
fn a_link_to_outside_the_vault_is_never_yielded() {
    let tmp = TempDir::new().unwrap();
    let notes = tmp.path().join("Vault/Notes");
    put(&notes, "Post.md", "x");
    let outside = tmp.path().join("Outside");
    let secret = put(&outside, "Secret.md", "private");
    symlink(&secret, notes.join("Secret.md")).unwrap();
    symlink(&outside, notes.join("Elsewhere")).unwrap();

    let (files, skipped) = walk_markdown(&notes).unwrap();

    let root = canonical(&notes);
    for file in &files {
        assert!(canonical(file).starts_with(&root), "{file:?} left the root");
    }
    assert_eq!(names(&notes, &files), vec!["Post.md"]);
    assert_eq!(
        skipped,
        vec![root.join("Elsewhere"), root.join("Secret.md")]
    );
}

#[test]
fn walk_order_is_sorted_by_path() {
    let tmp = TempDir::new().unwrap();
    let notes = tmp.path().join("Notes");
    for name in ["b.md", "a/z.md", "a-b.md", "가.md", "A.md", "a/b/c.md"] {
        put(&notes, name, "x");
    }

    let (files, _) = walk_markdown(&notes).unwrap();

    let mut sorted = files.clone();
    sorted.sort();
    assert_eq!(files, sorted);
    assert_eq!(files.len(), 6);
}

#[test]
fn a_root_given_as_a_link_is_walked_from_its_canonical_path() {
    let tmp = TempDir::new().unwrap();
    let notes = tmp.path().join("Notes");
    put(&notes, "Post.md", "x");
    let alias = tmp.path().join("NotesAlias");
    symlink(&notes, &alias).unwrap();

    let (files, skipped) = walk_markdown(&alias).unwrap();

    assert_eq!(files, vec![canonical(&notes).join("Post.md")]);
    assert!(
        skipped.is_empty(),
        "the root itself is never a skipped link"
    );
}

#[test]
fn only_regular_markdown_files_are_yielded() {
    let tmp = TempDir::new().unwrap();
    let notes = tmp.path().join("Notes");
    put(&notes, "Post.md", "x");
    put(&notes, "notes.txt", "x");
    put(&notes, "attachment/image.png", "x");
    put(&notes, "Folder.md/Inside.md", "x");
    put(&notes, "README", "x");

    let (files, _) = walk_markdown(&notes).unwrap();

    assert_eq!(
        names(&notes, &files),
        vec!["Folder.md/Inside.md", "Post.md"]
    );
    for file in &files {
        assert!(
            std::fs::symlink_metadata(file)
                .unwrap()
                .file_type()
                .is_file()
        );
    }
}

// ------------------------------------------------------- draft_notes

/// Names and places of the drafts under `root`, relative to it.
fn drafts(root: &Path) -> Vec<(String, String)> {
    let canonical = canonical(root);
    draft_notes(root)
        .unwrap()
        .into_iter()
        .map(|draft| {
            let place = draft.file_path.strip_prefix(&canonical).unwrap();
            (draft.name, place.to_string_lossy().to_string())
        })
        .collect()
}

/// The second walk lists what the first one leaves out because of a
/// `Drafts` folder, and nothing else.
#[test]
fn the_drafts_are_the_notes_that_a_drafts_folder_keeps_from_the_walk() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("Notes");
    put(&dir, "Kept.md", "x");
    put(&dir, "Topic/Kept Too.md", "x");
    put(&dir, "Drafts/Draft.md", "x");
    put(&dir, "Drafts/Deep/Below.md", "x");
    put(&dir, "Topic/Drafts/Nested.md", "x");
    put(&dir, "Drafts/picture.png", "x");
    // A folder named in another case is no `Drafts` folder. It lies apart
    // from `Drafts`: side by side the two are one folder on a file system
    // that does not tell case apart, as on macOS.
    put(&dir, "Other/drafts/Lowercase.md", "x");

    assert_eq!(
        drafts(&dir),
        [
            ("Below", "Drafts/Deep/Below.md"),
            ("Draft", "Drafts/Draft.md"),
            ("Nested", "Topic/Drafts/Nested.md"),
        ]
        .map(|(name, place)| (name.to_string(), place.to_string()))
    );
    // The two walks share no file.
    let (files, _) = walk_markdown(&dir).unwrap();
    assert_eq!(
        names(&dir, &files),
        vec!["Kept.md", "Other/drafts/Lowercase.md", "Topic/Kept Too.md"]
    );
}

/// The walk policy holds in `Drafts` too: no dot entry, nothing behind a
/// link. A link is passed over without a word.
#[test]
fn the_draft_walk_enters_no_dot_entry_and_follows_no_link() {
    let tmp = TempDir::new().unwrap();
    let notes = tmp.path().join("Notes");
    let outside = put(tmp.path(), "Outside/Real.md", "real");
    put(tmp.path(), "Outside/Drafts/Far.md", "x");
    put(&notes, "Drafts/Draft.md", "x");
    put(&notes, "Drafts/.Dotted.md", "x");
    put(&notes, "Drafts/.hidden/Hidden.md", "x");
    put(&notes, ".obsidian/Drafts/Config.md", "x");
    symlink(&outside, notes.join("Drafts/Linked.md")).unwrap();
    symlink(tmp.path().join("Outside"), notes.join("Drafts/Mirror")).unwrap();
    symlink(tmp.path().join("Outside/Drafts"), notes.join("Topic")).unwrap();

    assert_eq!(
        drafts(&notes),
        [("Draft".to_string(), "Drafts/Draft.md".to_string())]
    );
}

/// A name that iCloud brought back decomposed is given composed, as a link
/// writes it.
#[test]
fn the_name_of_a_draft_is_composed() {
    use unicode_normalization::UnicodeNormalization;

    let tmp = TempDir::new().unwrap();
    let notes = tmp.path().join("Notes");
    let decomposed: String = "초안 글.md".nfd().collect();
    put(&notes.join("Drafts"), &decomposed, "x");

    let found = draft_notes(&notes).unwrap();

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "초안 글");
}

/// No file is opened: a draft that nobody may read is still listed.
#[test]
fn a_draft_is_listed_without_being_opened() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = TempDir::new().unwrap();
    let notes = tmp.path().join("Notes");
    let draft = put(&notes, "Drafts/Closed.md", "x");
    std::fs::set_permissions(&draft, std::fs::Permissions::from_mode(0o000)).unwrap();

    let found = draft_notes(&notes).unwrap();

    std::fs::set_permissions(&draft, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "Closed");
}

/// A folder that cannot be read is passed over: the walk that names drafts
/// never stops a run. Whoever runs this as the superuser reads the folder
/// all the same, so only the draft beside it is asked for.
#[cfg(unix)]
#[test]
fn a_folder_of_drafts_that_cannot_be_read_is_passed_over() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = TempDir::new().unwrap();
    let notes = tmp.path().join("Notes");
    put(&notes, "Drafts/Open.md", "x");
    put(&notes, "Drafts/Closed/Inside.md", "x");
    let closed = notes.join("Drafts/Closed");
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).unwrap();

    let found = draft_notes(&notes);

    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o700)).unwrap();
    let found = found.expect("the walk does not stop");
    assert!(found.iter().any(|draft| draft.name == "Open"));
}

#[test]
fn a_folder_without_drafts_has_none() {
    let tmp = TempDir::new().unwrap();
    let notes = tmp.path().join("Notes");
    put(&notes, "Kept.md", "x");

    assert_eq!(draft_notes(&notes).unwrap(), Vec::new());
}

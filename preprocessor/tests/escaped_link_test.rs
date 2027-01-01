//! A wikilink that a backslash turns into text: `\[[Note]]`.
//!
//! The backslash makes the bracket behind it a character, so what follows is
//! no link. Every reader of wikilinks has to agree on that: the transform
//! (no `<a>` tag), the link graph (no backlink), and the check that stops a
//! run for a link to a note that is not there. The cases scan a temporary
//! on-disk vault and ask each of them.

mod common;

use common::put;
use obsidian_press::linker::resolve_links;
use obsidian_press::scanner::scan_vault;
use obsidian_press::stops;
use obsidian_press::transform::transform_content;
use obsidian_press::types::VaultIndex;
use tempfile::TempDir;

const TARGET: (&str, &str) = ("Target.md", "대상 글.\n");

/// Write the notes to a temporary vault and scan it.
fn vault(notes: &[(&str, &str)]) -> (TempDir, VaultIndex) {
    let tmp = TempDir::new().unwrap();
    for (name, body) in notes {
        put(tmp.path(), name, body);
    }
    let index = scan_vault(tmp.path()).unwrap();
    (tmp, index)
}

fn body(index: &VaultIndex, slug: &str) -> String {
    transform_content(index, index.slug_map[slug])
}

#[test]
fn the_transform_leaves_it_as_written() {
    let note = r"앞 \[[Target]] 뒤, 이름을 붙인 \[[Target|이름]], 제목으로 \[[Target#제목]].
";
    let (_tmp, index) = vault(&[TARGET, ("Note.md", note)]);

    // The backslashes stay: the site's Markdown reader takes them out and
    // shows the brackets.
    assert_eq!(body(&index, "note"), note.trim_end());
}

#[test]
fn the_link_next_to_it_is_still_made() {
    let note = r"\[[Target]] 와 [[Target]] 와 \\[[Target]]
";
    let (_tmp, index) = vault(&[TARGET, ("Note.md", note)]);

    let link = r#"<a href="/posts/target">Target</a>"#;
    assert_eq!(
        body(&index, "note"),
        format!(r"\[[Target]] 와 {link} 와 \\{link}")
    );
}

#[test]
fn it_is_no_link_in_the_graph() {
    let (_tmp, index) = vault(&[
        TARGET,
        ("Escaped.md", "\\[[Target]]\n"),
        ("Linked.md", "[[Target]]\n"),
    ]);
    let graph = resolve_links(&index);

    assert_eq!(graph.backlinks[index.slug_map["target"]], ["linked"]);
    assert!(graph.forward_links[index.slug_map["escaped"]].is_empty());
}

#[test]
fn a_name_without_a_note_stops_nothing_behind_a_backslash() {
    let (_tmp, index) = vault(&[
        ("Escaped.md", "\\[[없는 노트]] 는 글자.\n"),
        ("Linked.md", "[[없는 노트]] 는 링크.\n"),
    ]);
    let raw = |slug: &str| index.posts[index.slug_map[slug]].raw_content.clone();

    assert!(stops::find(&index, &raw("escaped")).is_empty());
    let found = stops::find(&index, &raw("linked"));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].stop, stops::Stop::MissingLink);
}

#[test]
fn a_backslash_inside_code_turns_nothing_into_text() {
    // The backslash is the last character of the code span: it is code, and
    // the link behind the span is a link.
    let note = "`C:\\`[[Target]]\n";
    let (_tmp, index) = vault(&[TARGET, ("Note.md", note)]);

    assert_eq!(
        body(&index, "note"),
        "`C:\\`<a href=\"/posts/target\">Target</a>"
    );
}

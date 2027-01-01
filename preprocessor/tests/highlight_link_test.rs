//! A link inside a highlight: `==[[Note]] 강조==`.
//!
//! The highlight pass runs after the link passes and escapes its body for
//! HTML. A link in the body is a tag by then, and it has to stay one. The
//! cases run the whole transform over a temporary on-disk vault.

mod common;

use common::put;
use obsidian_press::scanner::scan_vault;
use obsidian_press::transform::transform_content;
use tempfile::TempDir;

const LINK: &str = r#"<a href="/posts/target">"#;

/// The body of `Note.md` with the text `note`, after the transform. The
/// vault holds the post `Target` beside it.
fn written(note: &str) -> String {
    let tmp = TempDir::new().unwrap();
    put(tmp.path(), "Target.md", "대상 글.\n");
    put(tmp.path(), "Note.md", &format!("{note}\n"));
    let index = scan_vault(tmp.path()).unwrap();
    transform_content(&index, index.slug_map["note"])
}

#[test]
fn a_wikilink_in_a_highlight_is_a_link() {
    assert_eq!(
        written("==[[Target]] 를 보세요=="),
        format!("<mark>{LINK}Target</a> 를 보세요</mark>")
    );
    assert_eq!(
        written("==🔵앞 [[Target|이름]] 뒤=="),
        format!(r#"<mark class="hl-blue">앞 {LINK}이름</a> 뒤</mark>"#)
    );
}

#[test]
fn a_markdown_link_to_a_note_in_a_highlight_is_a_link() {
    assert_eq!(
        written("==[글](Target.md) 도=="),
        format!("<mark>{LINK}글</a> 도</mark>")
    );
}

#[test]
fn a_link_to_a_place_in_the_note_itself_is_a_link() {
    assert_eq!(
        written("## 여기\n\n==[[#여기]] 로=="),
        "## 여기\n\n<mark><a href=\"#여기\">여기</a> 로</mark>"
    );
}

#[test]
fn the_text_of_the_link_is_escaped_once() {
    assert_eq!(
        written("==[[Target|a < b]] & 끝=="),
        format!("<mark>{LINK}a &lt; b</a> &amp; 끝</mark>")
    );
    // Code in the name goes out as written (`link_text`).
    assert_eq!(
        written("==[[Target|`a < b`]] 강조=="),
        format!("<mark>{LINK}`a < b`</a> 강조</mark>")
    );
}

#[test]
fn a_tag_written_in_the_note_is_escaped_as_before() {
    assert_eq!(
        written("==<b>굵게</b> 와 [[Target]]=="),
        format!("<mark>&lt;b&gt;굵게&lt;/b&gt; 와 {LINK}Target</a></mark>")
    );
}

#[test]
fn a_link_to_a_note_that_is_not_there_leaves_its_text() {
    // No tag is made, so there is nothing to keep.
    assert_eq!(
        written("==[[없는 노트|이름 < 값]] 끝=="),
        "<mark>이름 &lt; 값 끝</mark>"
    );
}

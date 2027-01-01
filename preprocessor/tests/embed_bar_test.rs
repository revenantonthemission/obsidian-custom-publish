//! An embed of a note with a bar and words behind it: `![[Note|words]]`.
//!
//! Obsidian brings the note whatever the words are. They name nothing: the
//! name and the part of the note stand in front of the bar, as the target
//! of a link does. So the site brings the same text as for `![[Note]]`, and
//! the words are shown only where the embed stays as words or as a link.
//!
//! The cases run the whole transform over a temporary on-disk vault. The
//! last ones hold the rule that nothing but a post is ever brought: a bar
//! is no way around it.

mod common;

use common::{make_index, make_post, put};
use obsidian_press::catalog::EntryKind;
use obsidian_press::scanner::scan_vault;
use obsidian_press::transform::{transform_content, transform_content_publication};
use obsidian_press::types::VaultIndex;
use tempfile::TempDir;

/// A note with a paragraph, a section and a block with an id.
const TARGET: (&str, &str) = (
    "Target.md",
    "대상의 첫 문단\n\n## 절 하나\n\n절의 글\n\n## 절 둘\n\n한 줄짜리 블록 ^b-1\n",
);

/// Write the notes to a temporary vault and scan it.
fn vault(notes: &[(&str, &str)]) -> (TempDir, VaultIndex) {
    let tmp = TempDir::new().unwrap();
    for (name, body) in notes {
        put(tmp.path(), name, body);
    }
    let index = scan_vault(tmp.path()).unwrap();
    (tmp, index)
}

/// The body of `Note.md`, which holds `body`, after the transform, in a
/// vault that also holds the target note.
fn written(body: &str) -> String {
    let (_tmp, index) = vault(&[TARGET, ("Note.md", body)]);
    transform_content(&index, index.slug_map["note"])
}

#[test]
fn a_whole_note_is_brought_as_without_the_bar() {
    let with = written("앞\n\n![[Target|다른 이름]]\n\n뒤\n");
    let without = written("앞\n\n![[Target]]\n\n뒤\n");
    assert_eq!(with, without);
    assert!(with.contains("대상의 첫 문단"), "{with}");
    assert!(with.contains("한 줄짜리 블록"), "{with}");
    // The words behind the bar name nothing and are not shown.
    assert!(!with.contains("다른 이름"), "{with}");
    assert!(!with.contains('|'), "{with}");
}

#[test]
fn a_section_and_a_block_are_brought_as_without_the_bar() {
    assert_eq!(
        written("![[Target#절 하나|이름]]\n"),
        written("![[Target#절 하나]]\n")
    );
    assert!(written("![[Target#절 하나|이름]]\n").contains("절의 글"));
    // A block of one line stands in its sentence.
    assert_eq!(
        written("앞 ![[Target#^b-1|이름]] 뒤\n"),
        "앞 한 줄짜리 블록 뒤"
    );
}

#[test]
fn the_name_is_looked_up_as_without_the_bar() {
    // Spaces around the name, another case, and the `.md` of the file.
    for embed in [
        "![[ Target |이름]]",
        "![[target|이름]]",
        "![[Target.md|이름]]",
        "![[Target| ]]",
        "![[Target|]]",
        "![[Target|이름|또 하나]]",
        "![[Target|이름#제목 아님]]",
    ] {
        assert_eq!(
            written(&format!("{embed}\n")),
            written("![[Target]]\n"),
            "{embed}"
        );
    }
}

#[test]
fn a_part_of_the_note_itself_is_brought_as_without_the_bar() {
    let body = |embed: &str| format!("## 내 절\n\n내 절의 글 ^mine\n\n## 다음\n\n{embed}\n");
    assert_eq!(
        written(&body("![[#내 절|이름]]")),
        written(&body("![[#내 절]]"))
    );
    assert_eq!(
        written(&body("앞 ![[#^mine|이름]] 뒤")),
        written(&body("앞 ![[#^mine]] 뒤"))
    );
    assert!(written(&body("앞 ![[#^mine|이름]] 뒤")).ends_with("앞 내 절의 글 뒤"));
}

#[test]
fn in_a_table_the_bar_carries_a_backslash() {
    // One line fits the cell.
    assert_eq!(
        written("| 열 |\n| --- |\n| ![[Target#^b-1\\|이름]] |\n"),
        "| 열 |\n| --- |\n| 한 줄짜리 블록 |"
    );
    // More than one line does not: the embed is left as a link, and the
    // words behind the bar are the text of that link.
    assert_eq!(
        written("| 열 |\n| --- |\n| ![[Target\\|이름]] |\n"),
        "| 열 |\n| --- |\n| <a href=\"/posts/target\">이름</a> |"
    );
}

#[test]
fn where_nothing_is_brought_the_words_stay_as_they_are_written() {
    // A part that the note does not have.
    assert_eq!(written("![[Target#없는 절|이름]]\n"), "Target#없는 절|이름");
    assert_eq!(written("![[Target#^none|이름]]\n"), "Target#^none|이름");
    // A file that is no note and no image: its name, as before.
    assert_eq!(written("![[소리.mp3|이름]]\n"), "소리.mp3|이름");
}

#[test]
fn what_stands_before_the_bar_and_names_nothing_is_read_as_before() {
    // No name and no part, or a `#` with nothing behind it.
    assert_eq!(written("![[|이름]] 끝\n"), "|이름 끝");
    assert_eq!(written("![[ |이름]] 끝\n"), "|이름 끝");
    assert_eq!(written("![[Target#|이름]] 끝\n"), "Target#|이름 끝");
}

#[test]
fn a_note_that_embeds_itself_with_a_bar_is_not_read_twice() {
    let (_tmp, index) = vault(&[("Loop.md", "고리의 글\n\n![[Loop|다시]]\n")]);
    let out = transform_content(&index, index.slug_map["loop"]);
    assert_eq!(out.matches("고리의 글").count(), 1, "{out}");
    // The embed is left as a link to the note, with the words as its text.
    assert!(out.contains(r#"<a href="/posts/loop">다시</a>"#), "{out}");
}

#[test]
fn an_image_with_a_bar_is_still_an_image() {
    let out = written("![[그림.png|300]]\n\n![[그림.png|설명 글]]\n");
    assert_eq!(
        out,
        "![\\|300](/assets/그림.png)\n\n![설명 글](/assets/그림.png)"
    );
}

#[test]
fn code_and_math_around_the_bar_stay_as_written() {
    // The words behind the bar are dropped with what they hold.
    assert_eq!(
        written("![[Target#^b-1|`a | b` 와 $x$]] 끝\n"),
        "한 줄짜리 블록 끝"
    );
    // An embed written as code is code.
    assert_eq!(written("`![[Target|이름]]`\n"), "`![[Target|이름]]`");
}

/// The rule of `embed_placement_test.rs`
/// (`a_note_that_is_no_post_is_never_brought`), for embeds with a bar: the
/// text of the retired homepage note and of a site page is never published
/// through an embed, whatever stands behind its name.
#[test]
fn a_note_that_is_no_post_is_never_brought_by_an_embed_with_a_bar() {
    let index = make_index(vec![
        make_post(
            "a-post",
            "A Post",
            None,
            concat!(
                "앞\n\n![[Home|집]]\n\n![[Page#소개|쪽]]\n\n![[Page#^p1|블록]]\n\n",
                "![[Mid|가운데]]\n\n| 열 |\n| --- |\n| ![[Home\\|칸]] |\n",
            ),
        ),
        make_post("home", "Home", None, "옛 첫 화면의 글\n"),
        make_post(
            "mid",
            "Mid",
            None,
            "가운데 글\n\n![[Home|집]]\n\n![[Page|쪽]]\n",
        ),
        make_post(
            "page",
            "Page",
            None,
            "## 소개\n\n사이트 쪽의 글\n\n쪽의 블록 ^p1\n",
        ),
    ]);
    let kinds = [
        EntryKind::Post,
        EntryKind::RetiredHomepage,
        EntryKind::Post,
        EntryKind::SitePage,
    ];
    let (out, _) =
        transform_content_publication(&index, index.slug_map["a-post"], Some(&kinds), None);

    assert!(out.contains("가운데 글"), "{out}");
    assert!(!out.contains("옛 첫 화면의 글"), "{out}");
    assert!(!out.contains("사이트 쪽의 글"), "{out}");
    assert!(!out.contains("쪽의 블록"), "{out}");
    // A link takes the place of each embed, with the words behind the bar
    // as its text: to `/` for the retired note, plain words for a page.
    assert_eq!(out.matches(r#"<a href="/">집</a>"#).count(), 2, "{out}");
    assert!(out.contains(r#"<a href="/">칸</a>"#), "{out}");
    assert!(!out.contains("[["), "{out}");
}

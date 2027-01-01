//! Embeds of notes: what an embedded note brings with it, and where its
//! lines stand in the note that embeds it.
//!
//! The text of an embedded note is read like the text of a note: its image
//! embeds become images and its own embeds are followed. When the text has
//! more than one line, all of them stay in the block the embed stands in.
//! `around` reads the published Markdown with a parser to say which blocks
//! those are.

mod common;

use common::{make_index, make_post, put, run_press, stderr_of};
use obsidian_press::catalog::EntryKind;
use obsidian_press::scanner::scan_vault;
use obsidian_press::transform::{
    transform_content, transform_content_publication, transform_content_with_assets,
};
use obsidian_press::types::VaultIndex;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use tempfile::TempDir;

/// A note of two paragraphs.
const TWO: &str = "첫 줄\n\n둘째 문단\n";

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

/// The published body of `Outer.md`, which holds `outer`, in a vault that
/// also holds `Two.md`.
fn with_two(outer: &str) -> String {
    let (_tmp, index) = vault(&[("Two.md", TWO), ("Outer.md", outer)]);
    body(&index, "outer")
}

/// The blocks around the text `needle` in `markdown`, outermost first.
fn around(markdown: &str, needle: &str) -> Vec<&'static str> {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_FOOTNOTES);
    let mut open = Vec::new();
    for event in Parser::new_ext(markdown, options) {
        match event {
            Event::Start(Tag::BlockQuote(_)) => open.push("quote"),
            Event::Start(Tag::Item) => open.push("item"),
            Event::Start(Tag::FootnoteDefinition(_)) => open.push("footnote"),
            Event::Start(Tag::TableCell) => open.push("cell"),
            Event::Start(Tag::Heading { .. }) => open.push("heading"),
            Event::Start(Tag::CodeBlock(_)) => open.push("code"),
            Event::End(
                TagEnd::BlockQuote(_)
                | TagEnd::Item
                | TagEnd::FootnoteDefinition
                | TagEnd::TableCell
                | TagEnd::Heading(_)
                | TagEnd::CodeBlock,
            ) => {
                open.pop();
            }
            Event::Text(text) if text.contains(needle) => return open,
            _ => {}
        }
    }
    panic!("{needle:?} is not in a text of {markdown:?}");
}

/// How many quotes `markdown` holds.
fn quotes_in(markdown: &str) -> usize {
    Parser::new_ext(markdown, Options::empty())
        .filter(|event| matches!(event, Event::Start(Tag::BlockQuote(_))))
        .count()
}

// ------------------------------------------- what an embedded note brings

#[test]
fn an_image_embed_inside_an_embedded_note_is_an_image() {
    let inner = "그림 ![[pic.png|100]] 과 ![[cap.png|설명]] 과 ![[bare.png]]\n";
    let (_tmp, index) = vault(&[("Inner.md", inner), ("Outer.md", "앞\n\n![[Inner]]\n")]);
    let out = body(&index, "outer");

    assert!(out.contains(r"![\|100](/assets/pic.png)"), "{out}");
    assert!(out.contains("![설명](/assets/cap.png)"), "{out}");
    assert!(out.contains("![](/assets/bare.png)"), "{out}");
    assert!(!out.contains("!100"), "{out}");
    assert!(!out.contains("[["), "{out}");
}

#[test]
fn the_images_of_an_embedded_note_are_named_for_copying() {
    let (_tmp, index) = vault(&[
        ("Deep.md", "![[deep.png]]\n"),
        ("Inner.md", "![[inner.png|100]]\n\n![[Deep]]\n"),
        ("Outer.md", "![[outer.png]]\n\n![[Inner]]\n"),
    ]);
    let (_, images) = transform_content_with_assets(&index, index.slug_map["outer"], None);

    assert_eq!(images, ["deep.png", "inner.png", "outer.png"]);
}

#[test]
fn an_embed_inside_an_embedded_note_is_brought_too() {
    let (_tmp, index) = vault(&[
        ("C.md", "## 제목\n\nC 글\n\n## 다른 제목\n\n오지 않는 글\n"),
        ("B.md", "B 글\n\n![[C#제목]]\n\nB 끝\n"),
        ("A.md", "A 앞\n\n![[B]]\n\nA 뒤\n"),
    ]);
    let out = body(&index, "a");

    for words in ["A 앞", "B 글", "## 제목", "C 글", "B 끝", "A 뒤"] {
        assert!(out.contains(words), "{words}: {out}");
    }
    assert!(!out.contains("오지 않는 글"), "{out}");
    assert!(!out.contains("![["), "{out}");
    assert!(!out.contains("!<a"), "{out}");
}

/// A block embed that is one line stays in its sentence, as before; what
/// that line embeds is brought all the same.
#[test]
fn a_block_of_one_line_stays_in_its_sentence() {
    let (_tmp, index) = vault(&[
        ("Leaf.md", "잎 한 줄 ^leaf\n"),
        ("Mid.md", "가운데 ![[Leaf#^leaf]] 글 ^mid\n"),
        ("Outer.md", "앞 ![[Mid#^mid]] 뒤\n"),
    ]);

    assert_eq!(body(&index, "outer"), "앞 가운데 잎 한 줄 글 뒤");
}

// ------------------------------------------------------ loops and depth

#[test]
fn two_notes_that_embed_each_other_end_with_a_link() {
    let (_tmp, index) = vault(&[("A.md", "A 글\n\n![[B]]\n"), ("B.md", "B 글\n\n![[A]]\n")]);
    let out = body(&index, "a");

    assert_eq!(out.matches("A 글").count(), 1, "{out}");
    assert_eq!(out.matches("B 글").count(), 1, "{out}");
    assert!(out.contains(r#"<a href="/posts/a">A</a>"#), "{out}");
    assert!(!out.contains("!<a"), "{out}");
    assert!(!out.contains("[["), "{out}");
}

#[test]
fn a_note_that_embeds_itself_shows_a_link() {
    let (_tmp, index) = vault(&[("A.md", "A 글\n\n![[A]]\n")]);
    let out = body(&index, "a");

    assert_eq!(out, "A 글\n\n<a href=\"/posts/a\">A</a>");
}

/// The same part of a note may come twice, side by side: only a part that
/// is still being read is not read again.
#[test]
fn the_same_note_twice_in_a_row_is_no_loop() {
    let (_tmp, index) = vault(&[
        ("One.md", "한 줄 노트\n"),
        ("Outer.md", "![[One]]\n\n![[One]]\n"),
    ]);
    let out = body(&index, "outer");

    assert_eq!(out.matches("한 줄 노트").count(), 2, "{out}");
}

#[test]
fn embeds_are_followed_five_notes_deep() {
    let notes: Vec<(String, String)> = (0..8)
        .map(|n| (format!("N{n}.md"), format!("글 {n}\n\n![[N{}]]\n", n + 1)))
        .collect();
    let notes: Vec<(&str, &str)> = notes
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let (_tmp, index) = vault(&notes);
    let out = body(&index, "n0");

    for n in 0..=5 {
        assert!(out.contains(&format!("글 {n}")), "{n}: {out}");
    }
    assert!(!out.contains("글 6"), "{out}");
    assert!(out.contains(r#"<a href="/posts/n6">N6</a>"#), "{out}");
}

// ------------------------------------- the block the embed stands in

#[test]
fn the_text_around_an_embed_stands_apart_from_it() {
    assert_eq!(
        with_two("앞 ![[Two]] 뒤\n"),
        "앞\n\n첫 줄\n\n둘째 문단\n\n뒤"
    );
    // Nothing before it in its paragraph: its first line starts where the
    // embed stood.
    assert_eq!(
        with_two("![[Two]]\n다음 줄\n"),
        "첫 줄\n\n둘째 문단\n\n다음 줄"
    );
    // On a later line of a paragraph it is still a block of its own.
    assert_eq!(with_two("윗줄\n![[Two]]\n"), "윗줄\n\n첫 줄\n\n둘째 문단");
}

/// What follows an embed on its line starts a line of its own. The spaces
/// in front of it mean nothing there: four of them would make it code, and
/// two would put it into a list item that the text ends with.
#[test]
fn the_words_after_an_embed_start_their_line_without_spaces() {
    let out = with_two("앞 ![[Two]]     뒤\n");
    assert_eq!(out, "앞\n\n첫 줄\n\n둘째 문단\n\n뒤");
    assert!(around(&out, "뒤").is_empty(), "{out}");

    let (_tmp, index) = vault(&[("List.md", "- 항목\n"), ("Outer.md", "앞 ![[List]]  뒤\n")]);
    let out = body(&index, "outer");
    assert_eq!(out, "앞\n\n- 항목\n\n뒤");
    assert_eq!(around(&out, "항목"), ["item"], "{out}");
    assert!(around(&out, "뒤").is_empty(), "{out}");
}

#[test]
fn a_note_embedded_in_a_quote_stays_in_the_quote() {
    let out = with_two("> 인용 ![[Two]] 끝\n\n밖\n");

    assert_eq!(out, "> 인용\n>\n> 첫 줄\n>\n> 둘째 문단\n>\n> 끝\n\n밖");
    for words in ["인용", "첫 줄", "둘째 문단", "끝"] {
        assert_eq!(around(&out, words), ["quote"], "{words}: {out}");
    }
    assert!(around(&out, "밖").is_empty(), "{out}");
}

#[test]
fn a_note_embedded_in_a_callout_stays_in_the_callout() {
    let out = with_two("> [!note] 제목\n> ![[Two]]\n> 콜아웃 끝\n\n밖\n");

    assert_eq!(
        out,
        "> [!note] 제목\n>\n> 첫 줄\n>\n> 둘째 문단\n>\n> 콜아웃 끝\n\n밖"
    );
    for words in ["첫 줄", "둘째 문단", "콜아웃 끝"] {
        assert_eq!(around(&out, words), ["quote"], "{words}: {out}");
    }
}

#[test]
fn a_note_embedded_in_a_list_item_stays_in_the_item() {
    let out = with_two("- 항목 ![[Two]]\n- 다음 항목\n\n밖\n");

    assert_eq!(out, "- 항목\n\n  첫 줄\n\n  둘째 문단\n\n- 다음 항목\n\n밖");
    for words in ["항목", "첫 줄", "둘째 문단", "다음 항목"] {
        assert_eq!(around(&out, words), ["item"], "{words}: {out}");
    }
    assert!(around(&out, "밖").is_empty(), "{out}");
}

/// An item that starts with the embed: no blank line may stand between the
/// marker and the first line, or the item would be empty.
#[test]
fn an_embed_that_starts_a_list_item_starts_on_the_line_of_the_marker() {
    let out = with_two("1. ![[Two]]\n2. 다음 항목\n");

    assert_eq!(out, "1. 첫 줄\n\n   둘째 문단\n\n2. 다음 항목");
    for words in ["첫 줄", "둘째 문단", "다음 항목"] {
        assert_eq!(around(&out, words), ["item"], "{words}: {out}");
    }
}

/// Obsidian indents a nested list with a tab. A tab stands for the columns
/// up to the next multiple of four, so the inner item's text starts at
/// column six.
#[test]
fn a_note_embedded_in_an_item_indented_with_a_tab_stays_in_the_item() {
    let out = with_two("- 바깥\n\t- 안 ![[Two]]\n\t- 안의 다음\n- 바깥의 다음\n");

    assert_eq!(
        out,
        "- 바깥\n\t- 안\n\n      첫 줄\n\n      둘째 문단\n\n\t- 안의 다음\n- 바깥의 다음"
    );
    for words in ["안", "첫 줄", "둘째 문단", "안의 다음"] {
        assert_eq!(around(&out, words), ["item", "item"], "{words}: {out}");
    }
    assert_eq!(around(&out, "바깥의 다음"), ["item"], "{out}");
}

#[test]
fn a_note_embedded_in_a_list_inside_a_quote_stays_there() {
    let out = with_two(">  - ![[Two]]\n> 인용의 글\n");

    assert_eq!(out, ">  - 첫 줄\n>\n>    둘째 문단\n>\n> 인용의 글");
    for words in ["첫 줄", "둘째 문단"] {
        assert_eq!(around(&out, words), ["quote", "item"], "{words}: {out}");
    }
}

/// A line of a quote's paragraph may leave the `>` out. The embed on such a
/// line stands in the quote all the same, and so does what it brings.
#[test]
fn a_note_embedded_on_a_line_without_the_quote_mark_stays_in_the_quote() {
    let out = with_two("> 인용\n표시 없는 줄 ![[Two]]\n");

    assert_eq!(out, "> 인용\n표시 없는 줄\n>\n> 첫 줄\n>\n> 둘째 문단\n>");
    for words in ["인용", "첫 줄", "둘째 문단"] {
        assert_eq!(around(&out, words), ["quote"], "{words}: {out}");
    }
}

/// The embed alone on such a line: an empty line in its place would end the
/// quote and start a second one.
#[test]
fn an_embed_alone_on_a_line_without_the_quote_mark_keeps_one_quote() {
    let out = with_two("> 인용\n![[Two]]\n아래 줄\n\n밖\n");

    assert_eq!(out, "> 인용\n>\n> 첫 줄\n>\n> 둘째 문단\n>\n아래 줄\n\n밖");
    assert_eq!(quotes_in(&out), 1, "{out}");
    for words in ["인용", "첫 줄", "둘째 문단"] {
        assert_eq!(around(&out, words), ["quote"], "{words}: {out}");
    }
}

/// Words can stand on the line of a task's box, a block cannot: the marker
/// of a list behind a box is text. Such a text starts below the box.
#[test]
fn a_block_that_an_embed_brings_starts_below_the_box_of_a_task() {
    let out = with_two("- [ ] ![[Two]]\n- [x] 다음\n");
    assert_eq!(out, "- [ ] 첫 줄\n\n  둘째 문단\n\n- [x] 다음");

    let (_tmp, index) = vault(&[
        ("List.md", "- 하나\n- 둘\n"),
        ("Outer.md", "- [ ] ![[List]]\n- [x] 다음\n"),
    ]);
    let out = body(&index, "outer");
    assert_eq!(out, "- [ ]\n\n  - 하나\n  - 둘\n\n- [x] 다음");
    for words in ["하나", "둘"] {
        assert_eq!(around(&out, words), ["item", "item"], "{words}: {out}");
    }
    assert_eq!(around(&out, "다음"), ["item"], "{out}");
}

#[test]
fn a_note_embedded_in_a_footnote_stays_in_the_footnote() {
    let out = with_two("글[^1]\n\n[^1]: 각주 ![[Two]]\n\n밖\n");

    assert_eq!(
        out,
        "글[^1]\n\n[^1]: 각주\n\n    첫 줄\n\n    둘째 문단\n\n\n밖"
    );
    for words in ["각주", "첫 줄", "둘째 문단"] {
        assert_eq!(around(&out, words), ["footnote"], "{words}: {out}");
    }
    assert!(around(&out, "밖").is_empty(), "{out}");
}

/// What the embedded note holds in a block of its own keeps that block
/// inside the block around the embed.
#[test]
fn the_blocks_of_an_embedded_note_stand_inside_the_block_around_it() {
    let (_tmp, index) = vault(&[
        ("Two.md", TWO),
        ("Mid.md", "가운데 글\n\n> 인용 안 ![[Two]]\n"),
        ("Outer.md", "- ![[Mid]]\n- 다음 항목\n"),
    ]);
    let out = body(&index, "outer");

    assert_eq!(
        out,
        "- 가운데 글\n\n  > 인용 안\n  >\n  > 첫 줄\n  >\n  > 둘째 문단\n  >\n\n- 다음 항목"
    );
    assert_eq!(around(&out, "가운데 글"), ["item"], "{out}");
    for words in ["인용 안", "첫 줄", "둘째 문단"] {
        assert_eq!(around(&out, words), ["item", "quote"], "{words}: {out}");
    }
    assert_eq!(around(&out, "다음 항목"), ["item"], "{out}");
}

/// Code of the embedded note is put back line by line, each behind what the
/// block around the embed starts its lines with.
#[test]
fn code_of_an_embedded_note_stays_in_the_block_around_it() {
    let code = "글\n\n```js\nconst a = '[[Two]]';\n\nconst b = 2;\n```\n";
    let (_tmp, index) = vault(&[("Code.md", code), ("Outer.md", "> ![[Code]]\n")]);
    let out = body(&index, "outer");

    assert_eq!(
        out,
        "> 글\n>\n> ```js\n> const a = '[[Two]]';\n>\n> const b = 2;\n> ```\n>"
    );
    assert_eq!(around(&out, "const b"), ["quote", "code"], "{out}");
}

/// Obsidian indents a nested list with a tab, and a tab stands for the
/// columns up to the next multiple of four. Behind the indentation of a
/// list item that is another number of columns than in the embedded note,
/// so the tabs in front of a brought line are written as spaces.
#[test]
fn a_nested_list_of_an_embedded_note_stays_nested_in_an_item() {
    let (_tmp, index) = vault(&[
        ("List.md", "- 하나\n\t- 안쪽\n- 둘\n"),
        ("Outer.md", "1. ![[List]]\n2. 다음\n"),
    ]);
    let out = body(&index, "outer");

    assert_eq!(out, "1. - 하나\n       - 안쪽\n   - 둘\n\n2. 다음");
    assert_eq!(around(&out, "하나"), ["item", "item"], "{out}");
    assert_eq!(around(&out, "안쪽"), ["item", "item", "item"], "{out}");
    assert_eq!(around(&out, "둘"), ["item", "item"], "{out}");
    assert_eq!(around(&out, "다음"), ["item"], "{out}");
}

/// Code that a tab makes code in its own note is code where it is brought.
/// Read as text it would be Markdown and HTML of the page.
#[test]
fn code_indented_with_a_tab_stays_code_where_it_is_brought() {
    let code = "글\n\n\t<b>코드</b>\n\n끝\n";
    for outer in ["- ![[Code]]\n", "1. 앞 ![[Code]]\n", "> - ![[Code]]\n"] {
        let (_tmp, index) = vault(&[("Code.md", code), ("Outer.md", outer)]);
        let out = body(&index, "outer");
        let blocks = around(&out, "<b>코드</b>");
        assert_eq!(blocks.last(), Some(&"code"), "{outer:?}: {out:?}");
    }
    // At the top level the lines stand as they are written.
    let (_tmp, index) = vault(&[("Code.md", code), ("Outer.md", "![[Code]]\n")]);
    assert_eq!(body(&index, "outer"), "글\n\n\t<b>코드</b>\n\n끝");
}

/// Behind the label of a footnote, spaces are only spaces. Code that its
/// indentation makes code starts below the label.
#[test]
fn indented_code_starts_below_the_label_of_a_footnote() {
    let (_tmp, index) = vault(&[
        ("Code.md", "    code\n\n글\n"),
        ("Outer.md", "본문[^1]\n\n[^1]: ![[Code]]\n"),
    ]);
    let out = body(&index, "outer");

    assert_eq!(out, "본문[^1]\n\n[^1]:\n\n        code\n\n    글");
    assert_eq!(around(&out, "code"), ["footnote", "code"], "{out}");
    assert_eq!(around(&out, "글"), ["footnote"], "{out}");
}

/// A rule that starts the text of an embed stays a rule of the item. Behind
/// a bullet of its own character it would be read with the bullet as one
/// rule (`- ---`), and the item with all it holds would be gone.
#[test]
fn a_rule_that_an_embed_brings_stays_in_the_item_behind_a_bullet() {
    for (bullet, rule) in [("-", "---"), ("*", "***"), ("-", "- - -"), ("- -", "-----")] {
        let ruled = format!("---\ntags: []\n---\n{rule}\n\n글\n");
        let outer = format!("{bullet} ![[Ruled]]\n\n밖\n");
        let (_tmp, index) = vault(&[("Ruled.md", &ruled), ("Outer.md", &outer)]);
        let out = body(&index, "outer");

        assert_eq!(around(&out, "글").first(), Some(&"item"), "{out}");
        let rules = Parser::new_ext(&out, Options::empty())
            .filter(|event| matches!(event, Event::Rule))
            .count();
        assert_eq!(rules, 1, "{out}");
    }
}

// -------------------------------------------- places that hold one line

#[test]
fn a_table_cell_holds_one_line_of_an_embed_and_a_link_to_more() {
    let (_tmp, index) = vault(&[
        ("Two.md", TWO),
        ("One.md", "한 줄 노트\n"),
        (
            "Outer.md",
            "| 열 | 둘 |\n| --- | --- |\n| ![[One]] | ![[Two]] |\n\n밖\n",
        ),
    ]);
    let out = body(&index, "outer");

    assert_eq!(
        out,
        "| 열 | 둘 |\n| --- | --- |\n| 한 줄 노트 | <a href=\"/posts/two\">Two</a> |\n\n밖"
    );
    assert_eq!(around(&out, "한 줄 노트"), ["cell"], "{out}");
}

#[test]
fn a_heading_holds_one_line_of_an_embed_and_a_link_to_more() {
    let (_tmp, index) = vault(&[
        ("Two.md", TWO),
        ("One.md", "한 줄 노트\n"),
        ("Outer.md", "## ![[One]]\n\n### ![[Two]]\n"),
    ]);
    let out = body(&index, "outer");

    assert_eq!(out, "## 한 줄 노트\n\n### <a href=\"/posts/two\">Two</a>");
}

// ------------------------------------------- a part of the note itself

#[test]
fn an_embed_of_a_part_of_the_note_it_is_written_in() {
    let note = "## 가\n\n가의 글 ^here\n\n## 나\n\n![[#가]]\n\n나의 끝 ![[#^here]]\n";
    let (_tmp, index) = vault(&[("Note.md", note)]);
    let out = body(&index, "note");

    assert_eq!(out.matches("## 가").count(), 2, "{out}");
    assert_eq!(out.matches("가의 글").count(), 3, "{out}");
    assert!(out.contains("나의 끝 가의 글"), "{out}");
    assert!(!out.contains("[["), "{out}");
    assert!(!out.contains("!<a"), "{out}");
}

#[test]
fn a_section_that_embeds_itself_shows_a_link() {
    let (_tmp, index) = vault(&[("Note.md", "## 가\n\n가의 글\n\n![[#가]]\n")]);
    let out = body(&index, "note");

    assert_eq!(out.matches("가의 글").count(), 2, "{out}");
    assert_eq!(out.matches("<a href=").count(), 1, "{out}");
    assert!(!out.contains("!<a"), "{out}");
    assert!(!out.contains("[["), "{out}");
}

/// Embedded in another note, such an embed means a part of the note it
/// came from.
#[test]
fn an_embed_of_its_own_part_still_names_its_note_when_the_note_is_embedded() {
    let inner = "## 가\n\n가의 글\n\n## 나\n\n![[#가]]\n";
    let (_tmp, index) = vault(&[("Inner.md", inner), ("Outer.md", "![[Inner#나]]\n")]);
    let out = body(&index, "outer");

    assert_eq!(out, "## 나\n\n## 가\n\n가의 글");
}

/// An embed of a heading that the note does not have is left as a link to
/// it, and the build names the heading once.
#[test]
fn a_heading_that_the_note_does_not_have_is_named_once() {
    let tmp = TempDir::new().unwrap();
    let notes = tmp.path().join("Notes");
    let output = tmp.path().join("out");
    put(
        &notes,
        "Own.md",
        "---\npublished: 2024-02-02\n---\n## 있는 제목\n\n앞 ![[#없는 제목]] 뒤\n",
    );

    let run = run_press(&[notes.as_os_str(), output.as_os_str()]);
    let stderr = stderr_of(&run);
    assert_eq!(run.status.code(), Some(0), "stderr: {stderr}");

    let body = std::fs::read_to_string(output.join("posts/own.md")).unwrap();
    assert!(body.ends_with("앞 없는 제목 뒤"), "{body}");
    let said: Vec<&str> = stderr
        .lines()
        .filter(|line| line.contains("not found"))
        .collect();
    assert_eq!(said, ["warning: heading '없는 제목' not found in 'Own'"]);
}

// ------------------------------------------------- only posts are brought

/// The catalog stops a run whose notes embed a site page or the retired
/// homepage note. The transform does not bring such a note either, whatever
/// the catalog saw: the text of the retired note is never published.
#[test]
fn a_note_that_is_no_post_is_never_brought() {
    let index = make_index(vec![
        make_post(
            "a-post",
            "A Post",
            None,
            "앞\n\n![[Home]]\n\n![[Page#소개]]\n\n![[Mid]]\n",
        ),
        make_post("home", "Home", None, "옛 첫 화면의 글\n"),
        make_post("mid", "Mid", None, "가운데 글\n\n![[Home]]\n\n![[Page]]\n"),
        make_post("page", "Page", None, "## 소개\n\n사이트 쪽의 글\n"),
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
    // A link takes the place of the embed, written as a link to such a note
    // is written: to `/` for the retired note, as plain words for a page.
    assert_eq!(out.matches(r#"<a href="/">Home</a>"#).count(), 2, "{out}");
    assert!(!out.contains("[["), "{out}");
}

// ------------------------------------------ the images of an embedded note

/// A post names the images of the posts it embeds. Such an image lies in the
/// folder of the embedded post and is copied when that post is written,
/// before or after the post that embeds it: the build does not call it
/// missing. An image that no post brings is still named, once for each post
/// that shows it.
#[test]
fn an_image_of_an_embedded_post_in_another_folder_is_not_called_missing() {
    let tmp = TempDir::new().unwrap();
    let notes = tmp.path().join("Notes");
    let output = tmp.path().join("out");
    let dated = |body: &str| format!("---\npublished: 2024-02-02\n---\n{body}");

    put(
        &notes,
        "Shown/Middle.md",
        &dated("![[pic.png|40]]\n\n![[gone.png]]\n"),
    );
    put(&notes, "Shown/attachment/pic.png", "the picture");
    // One post that is written before the embedded post, one after it.
    put(&notes, "Other/Ahead.md", &dated("![[Middle]]\n"));
    put(&notes, "Other/Zebra.md", &dated("![[Middle]]\n"));

    let run = run_press(&[notes.as_os_str(), output.as_os_str()]);
    let stderr = stderr_of(&run);
    assert_eq!(run.status.code(), Some(0), "stderr: {stderr}");

    let picture = std::fs::read_to_string(output.join("assets/pic.png")).unwrap();
    assert_eq!(picture, "the picture");
    for post in ["ahead", "middle", "zebra"] {
        let body = std::fs::read_to_string(output.join(format!("posts/{post}.md"))).unwrap();
        assert!(body.contains("](/assets/pic.png)"), "{post}: {body}");
    }
    let said: Vec<&str> = stderr
        .lines()
        .filter(|line| line.contains("attachment not found"))
        .collect();
    assert_eq!(said, ["warning: attachment not found: gone.png"; 3]);
}

/// The file of an image is looked up from the folder of the note that the
/// image is written in, not from the folder of the post that embeds that
/// note. A file of the same name beside the embedding post, which no note
/// names, is not published in its place.
#[test]
fn an_image_of_an_embedded_post_is_the_file_beside_that_post() {
    let tmp = TempDir::new().unwrap();
    let notes = tmp.path().join("Notes");
    let output = tmp.path().join("out");
    let dated = |body: &str| format!("---\npublished: 2024-02-02\n---\n{body}");

    put(
        &notes,
        "Shown/Middle.md",
        &dated("![[pic.png]]\n\n![도표](chart.png)\n"),
    );
    put(&notes, "Shown/attachment/pic.png", "the picture");
    put(&notes, "Shown/attachment/chart.png", "the chart");
    // One post that is written before the embedded post, one after it. No
    // note names the files beside them.
    put(&notes, "Other/Ahead.md", &dated("![[Middle]]\n"));
    put(&notes, "Other/Zebra.md", &dated("![[Middle]]\n"));
    put(
        &notes,
        "Other/attachment/pic.png",
        "a file that no note names",
    );
    put(
        &notes,
        "Other/attachment/chart.png",
        "a file that no note names",
    );

    let run = run_press(&[notes.as_os_str(), output.as_os_str()]);
    let stderr = stderr_of(&run);
    assert_eq!(run.status.code(), Some(0), "stderr: {stderr}");

    let published = |name: &str| std::fs::read_to_string(output.join("assets").join(name)).unwrap();
    assert_eq!(published("pic.png"), "the picture");
    assert_eq!(published("chart.png"), "the chart");
    assert!(!stderr.contains("attachment not found"), "{stderr}");
}

// --------------------------------------------------- what the build says

/// The build names every embed that it leaves as a link: the embed, the note
/// that is being published, and why. Each is said once.
#[test]
fn the_build_names_each_embed_that_it_leaves_as_a_link() {
    let tmp = TempDir::new().unwrap();
    let notes = tmp.path().join("Notes");
    let output = tmp.path().join("out");
    let dated = |body: &str| format!("---\npublished: 2024-02-02\n---\n{body}");

    put(&notes, "Two.md", &dated(TWO));
    put(&notes, "Loop.md", &dated("고리\n\n![[Loop]]\n"));
    put(&notes, "Cell.md", &dated("| 열 |\n| --- |\n| ![[Two]] |\n"));
    for depth in 1..=5 {
        let body = format!("겹 {depth}\n\n![[D{}]]\n", depth + 1);
        put(&notes, &format!("D{depth}.md"), &dated(&body));
    }
    put(&notes, "D6.md", &dated("겹 6\n"));
    put(&notes, "Deep.md", &dated("![[D1]]\n"));

    let run = run_press(&[notes.as_os_str(), output.as_os_str()]);
    let stderr = stderr_of(&run);
    assert_eq!(run.status.code(), Some(0), "stderr: {stderr}");

    let mut said: Vec<&str> = stderr
        .lines()
        .filter(|line| line.contains("left as a link"))
        .collect();
    said.sort_unstable();
    assert_eq!(
        said,
        [
            "warning: ![[D6]] in 'Deep' is more than 5 embeds deep; left as a link",
            "warning: ![[Loop]] in 'Loop' embeds text that it stands in; left as a link",
            "warning: ![[Two]] in 'Cell' brings more than one line into a table cell or a heading; left as a link",
        ]
    );
}

// ------------------------------------------- any note in any place

/// The cases of the check below: the blocks a generated note is made of and
/// the places an embed is written at (`fixtures/embed-placement.json`). The
/// site's tests read the same file and hold the site's renderer to the same
/// cases (`site/tests/unit/embed-readers.test.ts`).
#[derive(serde::Deserialize)]
struct Cases {
    /// `W` stands for a word; every word of a note is a different one.
    blocks: Vec<String>,
    /// `@` stands for the embed, `W` for a word of the note around it.
    places: Vec<String>,
}

fn cases() -> Cases {
    serde_json::from_str(include_str!("../../fixtures/embed-placement.json"))
        .expect("fixtures/embed-placement.json holds the blocks and the places")
}

/// The word that stands where the embed stands when a place is read alone.
const EMBED_WORD: &str = "ZQEMBEDW";

/// The frontmatter of a note of the checks.
const FRONT: &str = "---\ntags: []\n---\n";

/// `pattern` with each `W` replaced by a new word that starts with `kind`.
fn with_words(pattern: &str, kind: char, next: &mut usize) -> String {
    let mut text = String::new();
    for ch in pattern.chars() {
        if ch == 'W' {
            text.push_str(&format!("{kind}{next}w"));
            *next += 1;
        } else {
            text.push(ch);
        }
    }
    text
}

/// Every generated word of `markdown` with the blocks around it, outermost
/// first. A word that stands twice is listed twice.
fn chains(markdown: &str) -> Vec<(String, Vec<&'static str>)> {
    static WORD: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"[io][0-9]+w|ZQEMBEDW").unwrap());
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_FOOTNOTES);
    let mut open: Vec<&'static str> = Vec::new();
    let mut found = Vec::new();
    for event in Parser::new_ext(markdown, options) {
        match event {
            Event::Start(Tag::BlockQuote(_)) => open.push("quote"),
            Event::Start(Tag::Item) => open.push("item"),
            Event::Start(Tag::FootnoteDefinition(_)) => open.push("footnote"),
            Event::Start(Tag::TableCell) => open.push("cell"),
            Event::Start(Tag::Heading { .. }) => open.push("heading"),
            Event::Start(Tag::CodeBlock(_)) => open.push("code"),
            Event::Start(Tag::HtmlBlock) => open.push("html"),
            Event::End(
                TagEnd::BlockQuote(_)
                | TagEnd::Item
                | TagEnd::FootnoteDefinition
                | TagEnd::TableCell
                | TagEnd::Heading(_)
                | TagEnd::CodeBlock
                | TagEnd::HtmlBlock,
            ) => {
                open.pop();
            }
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => {
                for word in WORD.find_iter(&text) {
                    found.push((word.as_str().to_string(), open.clone()));
                }
            }
            Event::Code(text) => {
                for word in WORD.find_iter(&text) {
                    let mut blocks = open.clone();
                    blocks.push("code span");
                    found.push((word.as_str().to_string(), blocks));
                }
            }
            _ => {}
        }
    }
    found
}

/// What is wrong with the published `out` of a note that embeds `inner` at
/// `place`. Empty when every word stands where it should:
///
/// - a word of the embedded note stands once, inside the blocks around the
///   embed, and inside the same blocks of its own as in its own note: a
///   nested item is still nested, code is still code;
/// - a word of the note around the embed stands in the blocks it stands in
///   when a plain word is written in place of the embed.
fn misplaced(place: &str, inner: &str, out: &str) -> Vec<String> {
    let alone = chains(inner);
    let reference = chains(&place.replace('@', EMBED_WORD));
    let published = chains(out);
    let blocks_of = |word: &str| -> Vec<&Vec<&'static str>> {
        published
            .iter()
            .filter(|(found, _)| found == word)
            .map(|(_, blocks)| blocks)
            .collect()
    };

    let mut wrong = Vec::new();
    let around_embed: Vec<&'static str> = reference
        .iter()
        .find(|(word, _)| word == EMBED_WORD)
        .map(|(_, blocks)| blocks.clone())
        .unwrap_or_else(|| panic!("no place for the embed in {place:?}"));
    for (word, own) in &alone {
        let mut expected = around_embed.clone();
        expected.extend(own);
        match blocks_of(word).as_slice() {
            [blocks] if **blocks == expected => {}
            [blocks] => wrong.push(format!("{word}: in {blocks:?}, not in {expected:?}")),
            [] => wrong.push(format!("{word}: not in the text")),
            _ => wrong.push(format!("{word}: more than once")),
        }
    }
    for (word, expected) in &reference {
        if word == EMBED_WORD {
            continue;
        }
        match blocks_of(word).as_slice() {
            [blocks] if *blocks == expected => {}
            [blocks] => wrong.push(format!("{word}: in {blocks:?}, not in {expected:?}")),
            [] => wrong.push(format!("{word}: not in the text")),
            _ => wrong.push(format!("{word}: more than once")),
        }
    }
    wrong
}

/// Every place with every note of one block and of two blocks. The parser
/// says where each word stands, in the note read alone and in the published
/// text.
#[test]
fn every_block_of_an_embedded_note_stands_in_every_place() {
    let Cases { blocks, places } = cases();
    let mut notes: Vec<Vec<&str>> = blocks.iter().map(|block| vec![block.as_str()]).collect();
    for first in &blocks {
        for second in &blocks {
            notes.push(vec![first.as_str(), second.as_str()]);
        }
    }

    let mut failures = Vec::new();
    let mut cases = 0;
    for place in &places {
        for note in &notes {
            let mut next = 0;
            let inner = note
                .iter()
                .map(|block| with_words(block, 'i', &mut next))
                .collect::<Vec<_>>()
                .join("\n\n");
            let before = with_words("W", 'o', &mut next);
            let place = with_words(place, 'o', &mut next);
            let after = with_words("W", 'o', &mut next);
            let place = format!("{before}\n\n{place}\n\n{after}\n");
            let outer = place.replace('@', "![[Inner]]");

            // The frontmatter keeps a body that starts with `---` a body.
            let index = make_index(vec![
                make_post("inner", "Inner", None, &format!("{FRONT}{inner}\n")),
                make_post("outer", "Outer", None, &format!("{FRONT}{outer}")),
            ]);
            let out = transform_content(&index, index.slug_map["outer"]);
            let wrong = misplaced(&place, &inner, &out);
            cases += 1;
            if !wrong.is_empty() {
                failures.push(format!(
                    "place {place:?}\n  embeds {inner:?}\n  published {out:?}\n  {}",
                    wrong.join("\n  ")
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {cases} cases:\n{}",
        failures.len(),
        failures
            .iter()
            .take(12)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

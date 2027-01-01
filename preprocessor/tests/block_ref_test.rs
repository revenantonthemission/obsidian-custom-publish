mod common;

use common::put;
use obsidian_press::scanner::scan_vault;
use obsidian_press::transform::transform_content;
use obsidian_press::types::VaultIndex;
use std::path::Path;
use tempfile::TempDir;

fn fixture_setup() -> obsidian_press::types::VaultIndex {
    scan_vault(Path::new("../fixtures/vault/Notes")).unwrap()
}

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
fn test_block_id_replaced_with_anchor() {
    let index = fixture_setup();
    let post_idx = index.slug_map["simple-post"];
    let result = transform_content(&index, post_idx);
    assert!(
        result.contains(r#"<span id="^intro"></span>"#),
        "Block ID should be replaced with invisible anchor. Got: {result}"
    );
    assert!(
        !result.contains(" ^intro\n"),
        "Block ID annotation should not appear as visible text"
    );
}

#[test]
fn test_block_ref_link() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-block-refs"];
    let result = transform_content(&index, post_idx);
    assert!(
        result.contains(r#"<a href="/posts/simple-post#^intro">Simple Post</a>"#),
        "Block ref should link with #^block-id fragment and show note title only. Got: {result}"
    );
}

#[test]
fn test_block_ref_with_alias() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-block-refs"];
    let result = transform_content(&index, post_idx);
    assert!(
        result.contains(r#"<a href="/posts/simple-post#^intro-text">intro text link</a>"#),
        "Block ref with alias should use alias text. Got: {result}"
    );
}

#[test]
fn test_block_transclusion() {
    let index = fixture_setup();
    let post_idx = index.slug_map["post-with-block-refs"];
    let result = transform_content(&index, post_idx);
    assert!(
        !result.contains("![[Simple Post#^intro]]"),
        "Block transclusion syntax should be replaced"
    );
    assert!(
        result.contains("simple post with no special syntax"),
        "Block transclusion should inline the referenced paragraph. Got: {result}"
    );
}

// A table, a list, a quote or a code block has no line that can end with an
// id. There the id stands on a line of its own after the block, and names
// the whole block (Obsidian's help, "Link to a block in a note").

const NAMED: &str = "\
앞 글

| 열 |
| --- |
| [[#제목]] 값 |

^table

- 하나

- 둘 ^item
  - 둘의 하나

^list

> 인용
> 둘째 줄

^quote

```js
const a = '[[Target]]';

const b = 2;
```

^code

$$
a == b

c
$$

^eq

## 제목

끝 글
";

#[test]
fn an_id_on_a_line_of_its_own_names_the_block_before_it() {
    let (_tmp, index) = vault(&[("Named.md", NAMED)]);
    let blocks = &index.block_map["Named"];

    assert_eq!(blocks["table"], "| 열 |\n| --- |\n| [[#제목]] 값 |");
    // A list keeps the blank lines between its items and what they hold.
    assert_eq!(blocks["list"], "- 하나\n\n- 둘 ^item\n  - 둘의 하나");
    assert_eq!(blocks["quote"], "> 인용\n> 둘째 줄");
    // Code and math are kept as written, blank lines and all.
    assert_eq!(
        blocks["code"],
        "```js\nconst a = '[[Target]]';\n\nconst b = 2;\n```"
    );
    assert_eq!(blocks["eq"], "$$\na == b\n\nc\n$$");
    // The id at the end of a line still names that line.
    assert_eq!(blocks["item"], "- 둘");
}

#[test]
fn such_a_block_gets_its_anchor_before_it_and_the_line_goes() {
    let (_tmp, index) = vault(&[("Named.md", NAMED)]);
    let out = body(&index, "named");

    for id in ["table", "list", "quote", "code", "eq"] {
        assert!(
            out.contains(&format!("<div id=\"^{id}\"></div>\n\n")),
            "{id}: {out}"
        );
        assert!(!out.contains(&format!("\n^{id}\n")), "{id}: {out}");
    }
    assert!(
        out.contains("앞 글\n\n<div id=\"^table\"></div>\n\n| 열 |\n"),
        "{out}"
    );
    assert!(
        out.contains("<div id=\"^quote\"></div>\n\n> 인용\n> 둘째 줄\n"),
        "{out}"
    );
    // The block is as it was: its code is code, its math is one block.
    assert!(
        out.contains(
            "<div id=\"^code\"></div>\n\n```js\nconst a = '[[Target]]';\n\nconst b = 2;\n```\n"
        ),
        "{out}"
    );
    assert!(
        out.contains("<div id=\"^eq\"></div>\n\n$$\na == b\n\nc\n$$\n"),
        "{out}"
    );
}

#[test]
fn an_embed_of_such_a_block_brings_the_whole_block() {
    let embedder = "\
앞 ![[Named#^table]] 뒤

![[Named#^quote]]

![[Named#^code]]

![[Named#^eq]]

![[Named#^list]]
";
    let (_tmp, index) = vault(&[("Named.md", NAMED), ("Embedder.md", embedder)]);
    let out = body(&index, "embedder");

    assert!(!out.contains("Named#^"), "{out}");
    // On lines of its own, though the embed shares its line with words: the
    // words before it and after it are paragraphs of their own, without the
    // spaces that stood between them and the embed. The link to a heading
    // "of this note" names the note the table came from.
    assert!(
        out.contains("앞\n\n| 열 |\n| --- |\n| <a href=\"/posts/named#제목\">"),
        "{out}"
    );
    assert!(out.contains(" 값 |\n\n뒤\n"), "{out}");
    assert!(out.contains("\n\n> 인용\n> 둘째 줄\n\n"), "{out}");
    assert!(
        out.contains("```js\nconst a = '[[Target]]';\n\nconst b = 2;\n```"),
        "{out}"
    );
    assert!(out.contains("$$\na == b\n\nc\n$$"), "{out}");
    assert!(out.contains("- 하나\n\n- 둘 "), "{out}");
    assert!(out.ends_with("\n  - 둘의 하나"), "{out}");
}

#[test]
fn a_note_embedded_whole_does_not_show_the_id_lines() {
    let (_tmp, index) = vault(&[("Named.md", NAMED), ("Whole.md", "![[Named]]\n")]);
    let out = body(&index, "whole");

    for id in ["table", "list", "quote", "code", "eq"] {
        assert!(!out.contains(&format!("\n^{id}\n")), "{id}: {out}");
    }
    assert!(out.contains("| 열 |\n| --- |\n"), "{out}");
}

#[test]
fn an_id_line_inside_code_or_with_nothing_before_it_stays() {
    let note = "^first\n\n글\n\n```\n표\n\n^in-code\n```\n";
    let (_tmp, index) = vault(&[("Note.md", note)]);
    let out = body(&index, "note");

    assert!(index.block_map["Note"].is_empty(), "{:?}", index.block_map);
    // As written, but for the line end after the last line.
    assert_eq!(out, note.trim_end());
}

/// The shape the published site showed as text: an id on a line of its own
/// right below a heading, with a blank line between or without. The heading
/// is the block before it. Obsidian's help names lists, quotations, callouts
/// and tables for this form and does not mention headings; a heading is read
/// the same way here.
#[test]
fn an_id_below_a_heading_names_the_heading() {
    let note = "글\n\n## 제목 하나\n\n^one\n\n본문\n\n### 제목 둘\n^two\n\n끝\n";
    let (_tmp, index) = vault(&[
        ("Note.md", note),
        ("Embedder.md", "앞\n\n![[Note#^one]]\n\n[[Note#^two]]\n"),
    ]);

    let blocks = &index.block_map["Note"];
    assert_eq!(blocks["one"], "## 제목 하나");
    assert_eq!(blocks["two"], "### 제목 둘");

    let out = body(&index, "note");
    assert!(
        out.contains("<div id=\"^one\"></div>\n\n## 제목 하나\n"),
        "{out}"
    );
    assert!(
        out.contains("<div id=\"^two\"></div>\n\n### 제목 둘\n"),
        "{out}"
    );
    assert!(!out.contains("\n^one"), "{out}");
    assert!(!out.contains("\n^two"), "{out}");

    // An embed brings the heading, a link goes to the anchor before it.
    let embedder = body(&index, "embedder");
    assert!(embedder.contains("\n## 제목 하나\n"), "{embedder}");
    assert!(
        embedder.contains(r#"<a href="/posts/note#^two">Note</a>"#),
        "{embedder}"
    );
}

/// An id line with text right below it is the first line of that paragraph,
/// not a line of its own. It stays as written.
#[test]
fn an_id_line_with_text_right_below_it_stays() {
    let note = "## 제목\n^id\n이어 쓴 문단\n";
    let (_tmp, index) = vault(&[("Note.md", note)]);

    assert!(index.block_map["Note"].is_empty(), "{:?}", index.block_map);
    assert_eq!(body(&index, "note"), note.trim_end());
}

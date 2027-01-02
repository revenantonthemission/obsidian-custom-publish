//! The display name of a wikilink, `[[Note|name]]`, when the name holds code
//! or a `$`.
//!
//! Code in the name is code on the site, with its characters as written. A
//! `$` in the name is a character: Obsidian sets no formula in a display
//! name. The cases run the whole transform over a temporary on-disk vault,
//! so the passes after the link pass and the last reading of the math go
//! over the name too.

mod common;

use common::put;
use obsidian_press::scanner::scan_vault;
use obsidian_press::transform::transform_content;
use obsidian_press::types::VaultIndex;
use tempfile::TempDir;

const TARGET: (&str, &str) = ("Target.md", "대상 글.\n");
const LINK: &str = r#"<a href="/posts/target">"#;

/// Write the notes to a temporary vault and scan it.
fn vault(notes: &[(&str, &str)]) -> (TempDir, VaultIndex) {
    let tmp = TempDir::new().unwrap();
    for (name, body) in notes {
        put(tmp.path(), name, body);
    }
    let index = scan_vault(tmp.path()).unwrap();
    (tmp, index)
}

/// The body of `Note.md` with the one line `line`, after the transform.
fn written(line: &str) -> String {
    let (_tmp, index) = vault(&[TARGET, ("Note.md", &format!("{line}\n"))]);
    transform_content(&index, index.slug_map["note"])
}

#[test]
fn code_in_the_name_reaches_the_site_as_code() {
    assert_eq!(
        written("[[Target|`a < b` 보기]] 끝"),
        format!("{LINK}`a < b` 보기</a> 끝")
    );
}

#[test]
fn a_formula_in_the_name_is_characters_and_the_one_next_to_it_is_math() {
    assert_eq!(
        written(r"[[Target|넓이 $\pi r^2$]] 를 보세요. 밖의 $x$ 는 수식."),
        format!(r"{LINK}넓이 \$\\pi r\^2\$</a> 를 보세요. 밖의 $$x$$ 는 수식.")
    );
}

#[test]
fn a_dollar_of_one_name_opens_no_formula_with_the_dollar_of_the_next() {
    // Without the backslashes the last reading of the math would take
    // `$b</a> 와 <a href="/posts/target">c$` for a formula.
    assert_eq!(
        written("[[Target|a$b]] 와 [[Target|c$d]]"),
        format!(r"{LINK}a\$b</a> 와 {LINK}c\$d</a>")
    );
    assert_eq!(
        written("[[Target|가격 $5]] 와 $x$"),
        format!(r"{LINK}가격 \$5</a> 와 $$x$$")
    );
}

#[test]
fn the_passes_after_the_link_pass_read_nothing_in_the_code_or_the_formula() {
    // `==` is a highlight anywhere else.
    assert_eq!(
        written("[[Target|`a == b == c`]]"),
        format!("{LINK}`a == b == c`</a>")
    );
    assert_eq!(
        written("[[Target|$a == b$ 와 $c == d$]]"),
        format!(r"{LINK}\$a \=\= b\$ 와 \$c \=\= d\$</a>")
    );
}

#[test]
fn a_line_of_a_hub_with_code_in_its_name_gets_its_date() {
    // The pass that dates the lines of a hub finds the tag by its shape,
    // with no `<` in the name: the code stands behind a mark then.
    let (_tmp, index) = vault(&[
        ("Target.md", "---\npublished: 2026-01-02\n---\n대상 글.\n"),
        (
            "Hub.md",
            "---\nis_hub: true\n---\n- [[Target|`a < b` 글]]\n",
        ),
    ]);
    let out = transform_content(&index, index.slug_map["hub"]);

    assert_eq!(
        out.trim_start(),
        format!(
            r#"- {LINK}`a < b` 글</a> <time class="hub-child-date" datetime="2026-01-02">2026년 1월 2일</time>"#
        )
    );
}

#[test]
fn a_name_in_an_embedded_note_is_written_the_same_way() {
    let (_tmp, index) = vault(&[
        TARGET,
        ("Part.md", "[[Target|`a < b` 와 $x$]]\n"),
        ("Note.md", "![[Part]]\n"),
    ]);
    let out = transform_content(&index, index.slug_map["note"]);

    assert!(
        out.contains(&format!(r"{LINK}`a < b` 와 \$x\$</a>")),
        "{out}"
    );
}

#[test]
fn a_formula_in_the_name_that_a_link_leaves_as_text_is_characters_too() {
    // A link to a note that is not there leaves its name in the line. The
    // last reading of the math would set the `$x$` of the name otherwise.
    assert_eq!(
        written("[[없는 노트|넓이 $x$]] 와 $y$"),
        r"넓이 \$x\$ 와 $$y$$"
    );
}

#[test]
fn a_name_in_a_table_keeps_its_cell() {
    // The bar of the alias carries a backslash inside a table.
    let note = "| 글 |\n| --- |\n| [[Target\\|`a < b`]] |";
    assert_eq!(
        written(note),
        format!("| 글 |\n| --- |\n| {LINK}`a < b`</a> |")
    );
}

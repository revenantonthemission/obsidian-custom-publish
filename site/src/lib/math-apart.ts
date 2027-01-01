// Display math inside a line: `글 $$x$$ 글`.
//
// Obsidian sets a formula written between `$$` apart from the words of its
// line: the words before it, the formula on a line of its own in the middle
// of the column, the words after it, all in one paragraph.
//
// The site's renderer reads whatever stands between `$$` inside a line as
// math of the line. It has to: the preprocessor writes every formula of a
// line that way, `$x$` included (`preprocessor/src/math.rs`), so two `$` say
// nothing about how the note wrote it. The preprocessor therefore writes the
// one that is to stand apart between three, `$$$x$$$`, and this step, over
// the Markdown tree, reads the third: such a formula gets the class the
// renderer's math step sets apart (`math-display`), and stays where it is in
// its paragraph.
//
// The Markdown reader takes two `$` or more for math inside a line, and the
// tree does not say how many there were. So the step looks at the note
// itself, at the place the formula stands.
//
// The preprocessor writes three only for display math in the running text
// of a paragraph or of a list item. In a heading, in a table cell and inside
// emphasis or a link it writes two, and the formula stays part of its line.

import type { Transformer } from 'unified';
import { visit } from 'unist-util-visit';

/** A node of the Markdown tree, as far as this step reads it. */
interface MarkdownNode {
  type: string;
  data?: { hProperties?: { className?: unknown } };
  position?: { start: { offset?: number } };
}

/** What a formula that is to stand apart starts with. */
const APART = '$$$';

/** The class the math step reads as "set apart" (rehype-katex). */
const DISPLAY_CLASS = 'math-display';

/**
 * Marks each formula of a line that the note has between three `$` as one to
 * set apart.
 *
 * A formula without a place in the note is left as it is: part of its line.
 */
export function remarkMathApart(): Transformer {
  return (tree, file) => {
    const note = String(file);
    visit(tree, 'inlineMath', (visited) => {
      const formula = visited as MarkdownNode;
      const at = formula.position?.start.offset;
      if (typeof at !== 'number' || !note.startsWith(APART, at)) return;

      const data = (formula.data ??= {});
      const properties = (data.hProperties ??= {});
      const classes = Array.isArray(properties.className) ? properties.className : [];
      if (!classes.includes(DISPLAY_CLASS)) properties.className = [...classes, DISPLAY_CLASS];
    });
  };
}

// A line ending in the text of a note is a line break.
//
// Markdown joins the lines of a paragraph: a line ending between two lines
// of text is a space on the page. Obsidian shows it as a line break unless
// its setting "Strict line breaks" is on, and the owner decided that the
// site shows it the same way (docs/authoring/obsidian-syntax.md, "소유자가
// 정한 것" 3).
//
// The step stands where the Markdown tree becomes HTML, as the handler of a
// text node. There a line ending in text is exactly what Markdown calls a
// soft break: the parser has already made code, math, HTML written in the
// note and hard breaks nodes of their own, and it has dropped the line
// endings between blocks. Later, in the HTML tree, the same character also
// stands between blocks and inside HTML that a note wrote, and could not be
// told apart.

import type { ElementContent, Text } from 'hast';

const LINE_ENDING = /\r\n|\n|\r/;

/** A text node of the Markdown tree, as far as this handler reads it. */
interface MarkdownText {
  value: string;
  /** What a plugin asks the node to become instead (`hName` and the like). */
  data?: Record<string, unknown>;
}

/** The part of the Markdown-to-HTML state that this handler uses. */
interface Converting {
  /** Copies where a node stood in the note onto what it became. */
  patch(from: never, to: never): void;
  /** Gives the node the element a plugin asked for, if one did. */
  applyData(from: never, to: never): ElementContent;
}

/**
 * What a text node of the Markdown tree becomes: its text, with a `<br>` at
 * every line ending. Spaces and tabs around a line ending go, as they do
 * when lines are joined.
 *
 * It replaces the handler that `remark-rehype` has for text. Text without a
 * line ending, and text that a plugin turns into an element of its own,
 * become what that handler makes of them.
 */
export function textWithLineBreaks(state: Converting, node: MarkdownText): ElementContent[] {
  const lines = String(node.value)
    .split(LINE_ENDING)
    .map((line, at, all) => {
      let value = line;
      if (at > 0) value = value.replace(/^[ \t]+/, '');
      if (at < all.length - 1) value = value.replace(/[ \t]+$/, '');
      return value;
    });

  if (lines.length === 1 || asksForAnElement(node)) {
    return [converted(state, node, lines.join('\n'), true)];
  }

  const result: ElementContent[] = [];
  lines.forEach((line, at) => {
    if (at > 0) {
      // The same two nodes a hard break becomes: the element, and the line
      // ending that keeps the HTML source readable.
      result.push({ type: 'element', tagName: 'br', properties: {}, children: [] });
      result.push({ type: 'text', value: '\n' });
    }
    if (line !== '') result.push(converted(state, node, line, false));
  });
  return result;
}

function asksForAnElement(node: MarkdownText): boolean {
  const data = node.data;
  return data !== undefined && ('hName' in data || 'hChildren' in data || 'hProperties' in data);
}

/** A text of the HTML tree that stands where `node` stood in the note. */
function converted(
  state: Converting,
  node: MarkdownText,
  value: string,
  whole: boolean
): ElementContent {
  const text: Text = { type: 'text', value };
  // `patch` and `applyData` want the node types of the two trees; the node
  // and the text are one of each.
  state.patch(node as never, text as never);
  return whole ? state.applyData(node as never, text as never) : text;
}

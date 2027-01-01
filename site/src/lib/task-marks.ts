// A task marked with another character: `- [?] 물음표`, `- [-] 취소한 일`.
//
// Markdown (GFM) knows two marks in the brackets of a task: a space for one
// that is open and `x` for one that is done. Obsidian's help ("Basic
// formatting syntax", Task lists) says that any character inside the
// brackets marks the task as complete, and shows `[?]` and `[-]`. The app
// shows such an item with a checked box, like `[x]`.
//
// The Markdown reader leaves such an item a plain list item whose text
// starts with `[?] `. This step, over the Markdown tree, makes it what the
// reader makes of `[x]`: an item that is checked, without the mark in its
// text. From there on the two are the same node, so the page shows the same
// box for both.
//
// What it reads is what the reader reads for `[x]`, with another character:
//
// - the first thing in the first paragraph of a list item,
// - one character between the brackets that is no white space and no bracket,
// - then a space or a tab with something behind it, or the end of the line
//   with something on the next.
//
// A bracket that the note wrote with a backslash (`\[?]`) or as a character
// reference is text, as it is for `[x]`. The tree no longer shows that: the
// text node holds `[` either way. So the step looks at the note itself, at
// the place the text node stands.
//
// The character is not carried to the page. The HTML allowlist lets no
// attribute through that could hold it (`html-allowlist.ts`), and a page
// without it shows what Obsidian's own box shows: done.

import type { Transformer } from 'unified';
import { visit } from 'unist-util-visit';

/** A node of the Markdown tree, as far as this step reads it. */
interface MarkdownNode {
  type: string;
  value?: string;
  children?: MarkdownNode[];
  /** `true` and `false` are tasks the reader found; anything else is none. */
  checked?: boolean | null;
  position?: { start: { offset?: number } };
}

/**
 * The mark and what must stand behind it. The character is one code point
 * (`u`), so `[🔥]` is a mark and `[??]` is none.
 */
const MARK = /^\[([^\s[\]])\](?:[ \t]+|\r\n|\n|\r)/u;

/**
 * Makes a list item whose text starts with `[c] ` a checked task and takes
 * the mark out of the text.
 *
 * Items the Markdown reader already read as tasks (`[ ]`, `[x]`, `[X]`) are
 * not touched.
 */
export function remarkTaskMarks(): Transformer {
  return (tree, file) => {
    const note = String(file);
    visit(tree, 'listItem', (visited) => {
      const item = visited as MarkdownNode;
      if (typeof item.checked === 'boolean') return;
      const paragraph = item.children?.[0];
      if (paragraph?.type !== 'paragraph' || paragraph.children === undefined) return;
      const text = paragraph.children[0];
      if (text?.type !== 'text' || typeof text.value !== 'string') return;

      const found = MARK.exec(text.value);
      if (found === null) return;
      const rest = text.value.slice(found[0].length);
      // `[?] ` at the end of an item marks nothing, as `[x] ` does not.
      if (rest === '' && paragraph.children.length === 1) return;
      if (!standsInTheNote(note, text, `[${found[1]}]`)) return;

      item.checked = true;
      if (rest === '') paragraph.children.shift();
      else text.value = rest;
    });
  };
}

/**
 * Whether the note has the mark, letter for letter, where the text node
 * starts. It has not when a bracket was written with a backslash or as a
 * character reference, and it is unknown when the node has no place: then
 * the answer is no, and the item stays text.
 */
function standsInTheNote(note: string, text: MarkdownNode, mark: string): boolean {
  const at = text.position?.start.offset;
  return typeof at === 'number' && note.startsWith(mark, at);
}

/**
 * Obsidian callouts.
 *
 * A callout is a block quote whose first line starts with `[!type]`:
 *
 *     > [!tip] A title
 *     > The body, which is Markdown like any other quote.
 *
 * The preprocessor leaves it as the quote it is. This rehype step turns the
 * quote into the callout box after the Markdown parser has read the note, so
 * the one parser that decides what belongs to a quote decides what belongs to
 * a callout. A callout in a list item, a callout inside a callout, a line
 * that goes on without its `>`, and the Markdown of a title come out the way
 * they would for a plain quote. Nothing is found by looking at lines.
 *
 * What Obsidian's help page "Callouts" says, and this step follows:
 * - without a title, the title is the type identifier in title case;
 * - a callout may hold a title and nothing else;
 * - `+` or `-` right after the identifier makes it foldable, open or closed;
 * - callouts nest;
 * - the identifier is read without regard to case, and a type that is not
 *   one of Obsidian's still makes a callout.
 *
 * What the help page does not say, and is decided here (the syntax contract
 * marks these rows): a title is read as inline Markdown; a `[!type]` whose
 * bracket is escaped (`\[!type]`) or written as a character reference is
 * text; a quote written as HTML (`<blockquote>`) is not a callout; what
 * follows a `|` inside the brackets is dropped.
 *
 * The markup is the one the stylesheet (styles/callouts.css) was written
 * for: `div.callout.callout-TYPE` holding `div.callout-title`, or
 * `details.callout.callout-TYPE` holding `summary.callout-title` when the
 * callout folds, and the body's blocks after the title. The title's content
 * sits in one `span`: the title row is a flex container, and without the
 * span each piece of a title that has a link or bold text in it would be
 * laid out as an item of its own.
 */
import type { Element, ElementContent, Root } from 'hast';
import type { Transformer } from 'unified';
import { visit } from 'unist-util-visit';

/** `[!type]`, then `+` or `-` when the callout folds. */
const MARKER = /^\[!([^\]\r\n]+)\]([+-]?)/;
const LINE_ENDING = /\r\n|\n|\r/;

interface Marker {
  /** The type identifier in lower case, without what follows a `|`. */
  readonly type: string;
  readonly fold: '' | '+' | '-';
  /** How many characters of the paragraph's text the marker takes. */
  readonly length: number;
}

function isElement(node: ElementContent | undefined, tagName: string): node is Element {
  return node?.type === 'element' && node.tagName === tagName;
}

function isBlank(node: ElementContent): boolean {
  return node.type === 'text' && node.value.trim() === '';
}

function textOf(node: ElementContent): string {
  if (node.type === 'text') return node.value;
  if (node.type === 'element') return node.children.map(textOf).join('');
  return '';
}

/**
 * The marker a paragraph starts with, read from the note as written.
 *
 * The text of the parsed paragraph is not enough: `\[!note]` and
 * `&#91;!note]` give the same text as `[!note]`, and both are ways to write
 * the characters without starting a callout. The paragraph's text must still
 * begin with the same characters, so the marker can be taken out of it; it
 * does not when the brackets were read as a link.
 */
function markerOf(paragraph: Element, source: string): Marker | null {
  const start = paragraph.position?.start.offset;
  if (start === undefined) return null;
  const found = MARKER.exec(source.slice(start, start + 256).replace(/^[ \t]+/, ''));
  if (found === null) return null;
  const [written, inside = '', fold = ''] = found;
  const type = (inside.split('|')[0] ?? '').trim().toLowerCase();
  if (type === '' || !textOf(paragraph).startsWith(written)) return null;
  return { type, fold: fold === '+' || fold === '-' ? fold : '', length: written.length };
}

/**
 * Takes the first `count` characters of text out of `nodes`. An element the
 * characters run through loses them too, and goes when nothing is left of it
 * (an abbreviation that the type identifier happens to spell).
 */
function dropLeadingText(nodes: ElementContent[], count: number): number {
  let left = count;
  while (left > 0 && nodes.length > 0) {
    const first = nodes[0];
    if (first?.type === 'text') {
      if (first.value.length > left) {
        first.value = first.value.slice(left);
        return 0;
      }
      left -= first.value.length;
      nodes.shift();
    } else if (first?.type === 'element' && first.children.length > 0) {
      left = dropLeadingText(first.children, left);
      if (first.children.length === 0) nodes.shift();
    } else {
      nodes.shift();
    }
  }
  return left;
}

interface Split {
  readonly before: ElementContent[];
  readonly after: ElementContent[];
}

/**
 * Splits inline content at its first line break: a line ending in the text,
 * or a `<br>`. The break itself is dropped. An element the break falls
 * inside, bold text that runs over two lines for one, is split in two. Code
 * and math are whole: the parser has already turned a line ending inside
 * them into a space or made it part of the formula.
 */
function splitAtLineBreak(nodes: readonly ElementContent[]): Split | null {
  for (const [index, node] of nodes.entries()) {
    if (node.type === 'text') {
      const found = LINE_ENDING.exec(node.value);
      if (found === null) continue;
      const before = nodes.slice(0, index);
      const after = nodes.slice(index + 1);
      const head = node.value.slice(0, found.index);
      const tail = node.value.slice(found.index + found[0].length);
      if (head !== '') before.push({ type: 'text', value: head });
      if (tail !== '') after.unshift({ type: 'text', value: tail });
      return { before, after };
    }
    if (node.type !== 'element' || node.tagName === 'code') continue;
    if (node.tagName === 'br') {
      return { before: nodes.slice(0, index), after: nodes.slice(index + 1) };
    }
    const inner = splitAtLineBreak(node.children);
    if (inner === null) continue;
    const before = nodes.slice(0, index);
    const after = nodes.slice(index + 1);
    if (inner.before.length > 0) before.push({ ...node, children: inner.before });
    if (inner.after.length > 0) after.unshift({ ...node, children: inner.after });
    return { before, after };
  }
  return null;
}

/** `nodes` without the white space at its two ends. */
function trimmed(nodes: readonly ElementContent[]): ElementContent[] {
  const result = [...nodes];
  while (result.length > 0) {
    const first = result[0];
    if (first?.type !== 'text') break;
    const value = first.value.trimStart();
    if (value !== '') {
      result[0] = { type: 'text', value };
      break;
    }
    result.shift();
  }
  while (result.length > 0) {
    const last = result[result.length - 1];
    if (last?.type !== 'text') break;
    const value = last.value.trimEnd();
    if (value !== '') {
      result[result.length - 1] = { type: 'text', value };
      break;
    }
    result.pop();
  }
  return result;
}

/** The title of a callout that gives none: its type, first letter in upper case. */
function defaultTitle(type: string): string {
  const [first = '', ...rest] = type;
  return first.toUpperCase() + rest.join('');
}

/** The class that names the type: the type as one class token. */
function typeClass(type: string): string | null {
  const token = type.replace(/[^\p{L}\p{N}_-]+/gu, '-').replace(/^-+|-+$/g, '');
  return token === '' ? null : `callout-${token}`;
}

/**
 * Turns `quote` into a callout when it is one. The node itself is changed,
 * so the walk that found it goes on into the callout's body and finds the
 * callouts inside it.
 */
function toCallout(quote: Element, source: string): void {
  // A quote written as Markdown starts with `>`; one written as HTML does not.
  const start = quote.position?.start.offset;
  if (start === undefined || source[start] !== '>') return;

  const at = quote.children.findIndex((child) => !isBlank(child));
  const paragraph = quote.children[at];
  if (!isElement(paragraph, 'p')) return;
  const marker = markerOf(paragraph, source);
  if (marker === null) return;

  const inline = [...paragraph.children];
  if (dropLeadingText(inline, marker.length) !== 0) return;
  const split = splitAtLineBreak(inline) ?? { before: inline, after: [] };
  const written = trimmed(split.before);
  const title: ElementContent[] =
    written.length > 0 ? written : [{ type: 'text', value: defaultTitle(marker.type) }];
  const rest = trimmed(split.after);

  const folds = marker.fold !== '';
  const titleRow: Element = {
    type: 'element',
    tagName: folds ? 'summary' : 'div',
    properties: { className: ['callout-title'] },
    children: [
      {
        type: 'element',
        tagName: 'span',
        properties: { className: ['callout-title-inner'] },
        children: title,
      },
    ],
  };
  const body: ElementContent[] =
    rest.length > 0
      ? [
          { type: 'text', value: '\n' },
          { ...paragraph, children: rest },
        ]
      : [];

  const named = typeClass(marker.type);
  quote.tagName = folds ? 'details' : 'div';
  quote.properties = {
    className: named === null ? ['callout'] : ['callout', named],
    ...(marker.fold === '+' ? { open: true } : {}),
  };
  quote.children = [titleRow, ...body, ...quote.children.slice(at + 1)];
}

/** The rehype plugin: every Markdown quote that starts with `[!type]` becomes a callout. */
export function rehypeCallouts(): Transformer<Root> {
  return (tree, file) => {
    const source = String(file.value);
    visit(tree, 'element', (node: Element) => {
      if (node.tagName === 'blockquote') toCallout(node, source);
    });
  };
}

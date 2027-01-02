// Two programs handle the math of a note. The preprocessor decides which `$`
// are math and writes every formula in the one form the site takes for math
// (`preprocessor/src/math.rs`): `$$…$$` inside a line, a block between two
// lines of `$$`. The site's renderer draws what it is given. If the second
// reads a written form otherwise than the first meant it, a formula shows as
// plain text, or a block of math takes the rest of the page.
//
// This test writes notes whose reading is known by the way they are made:
// formulas, amounts of money, addresses and code, each with a word of its own,
// inside paragraphs, quotes, list items, footnotes, callouts, tables and
// headings, and blocks of math in every form a note may write them in. It
// publishes the notes with the real preprocessor, renders them with the
// site's own renderMarkdown and holds each page to its note: every formula is
// drawn once, with its TeX as written and set apart or not as it should be,
// and everything else is text.
//
// What a note may hold follows the rules in docs/authoring/obsidian-syntax.md
// ("수식"). The notes are the same on every run (the seed is fixed), so a
// failure names a note that fails again. To look further:
//   MATH_READERS_SEED=7 MATH_READERS_NOTES=5000 npx vitest run \
//     --config vitest.config.ts tests/unit/math-readers.test.ts
//
// The preprocessor binary must exist; `just verify-fast` and the nightly
// pipeline build it before this suite runs.
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import type { Element, Nodes } from 'hast';
import rehypeParse from 'rehype-parse';
import { unified } from 'unified';
import { expect, test } from 'vitest';

import { renderMarkdown } from '../../src/lib/render.js';

const SITE_ROOT = resolve(import.meta.dirname, '..', '..');
const REPO_ROOT = resolve(SITE_ROOT, '..');
const PREPROCESSOR = join(REPO_ROOT, 'preprocessor', 'target', 'release', 'obsidian-press');

const SEED = Number(process.env.MATH_READERS_SEED ?? 20261226);
const NOTES = Number(process.env.MATH_READERS_NOTES ?? 600);

/** A small seeded generator (mulberry32): the same notes on every machine. */
function seeded(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let mixed = state;
    mixed = Math.imul(mixed ^ (mixed >>> 15), mixed | 1);
    mixed ^= mixed + Math.imul(mixed ^ (mixed >>> 7), mixed | 61);
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4294967296;
  };
}

interface Formula {
  /** The TeX between the `$` signs, as the note has it. */
  readonly tex: string;
  /** Set apart from the text, on lines of its own. */
  readonly display: boolean;
}

/** What the page of a note has to show. */
interface Expected {
  readonly math: Formula[];
  /** Shown as text, outside math and code. */
  readonly text: string[];
  /** Shown inside code. */
  readonly code: string[];
}

/** One note in the making. */
class Draft {
  readonly expected: Expected = { math: [], text: [], code: [] };
  /** How often each kind of piece was written, by name. */
  readonly kinds: Map<string, number>;
  /**
   * Whether what is being written is the running text of a paragraph. Display
   * math beside words is set apart there. In a table cell and in a heading it
   * stays part of its line.
   */
  inParagraph = true;
  private count = 0;

  constructor(
    readonly random: () => number,
    kinds: Map<string, number>
  ) {
    this.kinds = kinds;
  }

  /** A word no other piece of the note holds, not even inside a longer one. */
  word(letter: string): string {
    this.count += 1;
    return `${letter}${this.count}z`;
  }

  /** A number no other amount of the note has. */
  amount(): number {
    this.count += 1;
    return 1000 + this.count;
  }

  pick<T>(choices: readonly T[]): T {
    return choices[Math.floor(this.random() * choices.length)] as T;
  }

  chance(probability: number): boolean {
    return this.random() < probability;
  }

  used(kind: string): void {
    this.kinds.set(kind, (this.kinds.get(kind) ?? 0) + 1);
  }
}

/** TeX for a formula inside a line: no white space at either end, no bare `$`. */
const INLINE_TEX: readonly ((word: string) => string)[] = [
  (word) => word,
  (word) => `\\frac{${word}}{2}`,
  (word) => `${word} \\le n`,
  (word) => `\\{${word}\\}`,
  (word) => `${word}^{2} + 1`,
  (word) => `${word} \\$ c`,
  (word) => `[[${word}]]`,
  (word) => `${word} == n`,
  (word) => `a_{${word}} * b * c`,
  (word) => `${word} \\% c`,
  (word) => `${word} \`c\` n`,
];

/** TeX with a `$` of its own. Between two `$$` it is part of the math. */
const DISPLAY_TEX: readonly ((word: string) => string)[] = [
  (word) => `${word} \\text{ if $x > 0$ }`,
  (word) => `\\text{$a$ and $b$ } ${word}`,
];

/** The same, with what a table or a tag would trip over. */
const PARAGRAPH_ONLY_TEX: readonly ((word: string) => string)[] = [
  (word) => `|${word}|`,
  (word) => `${word} < n`,
];

/** The lines of a block of math. The first and the last hold something. */
const BLOCK_TEX: readonly ((word: string) => string[])[] = [
  (word) => [word],
  (word) => ['\\begin{cases}', `${word} & \\text{if $x > 0$} \\\\`, '0', '\\end{cases}'],
  (word) => [`${word} = b`, '\\text{if $x > 0$}'],
  (word) => [`\\text{$x$ is } ${word}`, 'c'],
  (word) => [`${word} = b`, 'c'],
  (word) => ['\\begin{aligned}', `${word} &= b \\\\`, 'c &= d', '\\end{aligned}'],
  (word) => [`${word} == b`, '[[c]] ^d'],
  (word) => [`${word} % 주석`, 'c'],
];

/** Lines that Markdown would read as something else outside a block. */
const BLOCK_ONLY_TEX: readonly ((word: string) => string[])[] = [
  (word) => [`${word} +`, '- b', '+ c'],
  (word) => [word, '> c', '* d', '1. e'],
  (word) => [word, '', 'c'],
  (word) => ['\\begin{aligned}', `${word} &= b \\\\`, '', '- c &= d', '\\end{aligned}'],
];

/**
 * Whether a `$` that could still open math stands before the place where the
 * next piece goes: an amount of money was written and nothing closed since.
 * The first `$` after such a one closes it unless white space stands before
 * that `$` or a digit after it, so only such a piece may follow.
 */
interface Line {
  text: string;
  pending: boolean;
}

/** One piece of a line. `tight` pieces start with a `$` that could close. */
type Piece = (draft: Draft, line: Line) => string;

/** A space of a piece where its paragraph must not start a new line. */
const TIE = '\u0001';

const formula: Piece = (draft, line) => {
  const tex = draft.pick(INLINE_TEX)(draft.word('m'));
  draft.expected.math.push({ tex, display: false });
  line.pending = false;
  draft.used('formula');
  // A particle right after the formula, as Korean writes it.
  return `$${tex}$${draft.chance(0.3) ? '는' : ''}`;
};

const formulaWithMarks: Piece = (draft, line) => {
  const tex = draft.pick(PARAGRAPH_ONLY_TEX)(draft.word('m'));
  draft.expected.math.push({ tex, display: false });
  line.pending = false;
  draft.used('formula with a bar or an angle');
  return `$${tex}$`;
};

const formulaOverLines: Piece = (draft, line) => {
  const word = draft.word('m');
  draft.expected.math.push({ tex: `${word} + n`, display: false });
  line.pending = false;
  draft.used('formula over two lines');
  return `$${word} +\nn$`;
};

const displayInLine: Piece = (draft, line) => {
  const tex = draft.pick([...INLINE_TEX, ...DISPLAY_TEX])(draft.word('m'));
  // It shares its line with a word, so it becomes no block of its own. In
  // the text of a paragraph it is set apart all the same, between the words
  // of its line; in a table cell and in a heading it stays part of the line.
  const beside = draft.word('t');
  draft.expected.text.push(beside);
  draft.expected.math.push({ tex, display: draft.inParagraph });
  line.pending = false;
  if (draft.chance(0.3)) {
    // All on one line: a line that starts with `$$` and holds no other
    // `$` would open a block.
    draft.used('$$…$$ at the start of a line, before a word');
    return `$$${tex.replaceAll(' ', TIE)}$$${TIE}${beside}`;
  }
  draft.used(draft.inParagraph ? '$$…$$ inside a line' : '$$…$$ inside a cell or a heading');
  return `${beside}${TIE}$$${tex}$$`;
};

const touching: Piece = (draft, line) => {
  const first = draft.word('m');
  const second = draft.word('m');
  draft.expected.math.push({ tex: first, display: false }, { tex: second, display: false });
  line.pending = false;
  draft.used('two formulas that touch');
  return `$${first}$$${second}$`;
};

const money: Piece = (draft, line) => {
  const amount = draft.amount();
  const written = draft.pick([
    `$${amount}`,
    `$${amount}.50`,
    `($${amount})`,
    `US$${amount}`,
    `$${amount}~$${amount}`,
    `$${amount}-$${amount}`,
  ]);
  draft.expected.text.push(written);
  line.pending = true;
  draft.used('amount of money');
  return written;
};

const boldMoney: Piece = (draft, line) => {
  const amount = draft.amount();
  draft.expected.text.push(`$${amount}`);
  line.pending = true;
  draft.used('amount of money in bold');
  return `**$${amount}**`;
};

const digitAfter: Piece = (draft, line) => {
  // A digit after the closing `$`: no math, and its second `$` may open.
  const written = `$${draft.word('d')}$${draft.amount()}`;
  draft.expected.text.push(written);
  line.pending = true;
  draft.used('digit after the closing $');
  return written;
};

const codeWithMoney: Piece = (draft) => {
  const written = `${draft.word('c')} $${draft.amount()} end`;
  draft.expected.code.push(written);
  draft.used('code with a $');
  return `\`${written}\``;
};

const escaped: Piece = (draft) => {
  // A backslash makes the `$` a character. It opens nothing and closes nothing.
  const amount = draft.amount();
  draft.expected.text.push(`$${amount}`);
  draft.used('$ after a backslash');
  return `\\$${amount}`;
};

const word: Piece = (draft) => {
  const written = draft.word('t');
  draft.expected.text.push(written);
  return draft.chance(0.3) ? `${written} 글` : written;
};

// The pieces below start with a `$` that white space does not precede and no
// digit follows. After an amount of money that `$` would close math.

const wrapped: Piece = (draft, line) => {
  const tex = draft.pick(INLINE_TEX)(draft.word('m'));
  draft.expected.math.push({ tex, display: false });
  line.pending = false;
  const [open, close] = draft.pick([
    ['(', ')'],
    ['**', '**'],
    ['*', '*'],
    ['"', '"'],
    ['값은', '이다'],
  ]);
  draft.used('formula right after another character');
  return `${open}$${tex}$${close}`;
};

const highlighted: Piece = (draft, line) => {
  // The highlight becomes a tag around the formula, and what a tag has to
  // escape (`<`, `&`) must reach the formula as it was written.
  const tex = draft.pick([
    ...INLINE_TEX,
    (word: string) => `${word} < n`,
    (word: string) => `${word} \\& n`,
  ])(draft.word('m'));
  draft.expected.math.push({ tex, display: false });
  line.pending = false;
  draft.used('formula in a highlight');
  return `==$${tex}$==`;
};

const linked: Piece = (draft, line) => {
  const tex = draft.pick(INLINE_TEX)(draft.word('m'));
  draft.expected.math.push({ tex, display: false });
  line.pending = false;
  draft.used('formula in the text of a link');
  return `[$${tex}$ 글](https://example.com/)`;
};

const codeWithMath: Piece = (draft) => {
  const written = `$${draft.word('c')}$`;
  draft.expected.code.push(written);
  draft.used('code that looks like math');
  return `\`${written}\``;
};

const address: Piece = (draft, line) => {
  // An address written out holds no math, and its `$` open none.
  const written = `https://example.com/$${draft.word('u')}/$top`;
  draft.expected.text.push(written);
  line.pending = false;
  draft.used('address with a $');
  return written;
};

const linkWithDollars: Piece = (draft) => {
  // The address of a link is no text: its `$` open nothing.
  const text = draft.word('t');
  draft.expected.text.push(text);
  draft.used('link with $ in its address');
  return `[${text}](https://example.com/$${draft.word('u')}/$top)`;
};

const insideATag: Piece = (draft, line) => {
  const tex = draft.pick(INLINE_TEX)(draft.word('m'));
  draft.expected.math.push({ tex, display: false });
  line.pending = false;
  draft.used('formula inside an HTML tag');
  return `<u>$${tex}$</u>`;
};

/** Pieces for any place, and whether each is `tight`. */
const PIECES: readonly (readonly [number, Piece, boolean])[] = [
  [8, formula, false],
  [2, formulaWithMarks, false],
  [2, displayInLine, false],
  [2, touching, false],
  [5, money, false],
  [1, boldMoney, false],
  [1, digitAfter, false],
  [2, codeWithMoney, false],
  [1, escaped, false],
  [8, word, false],
  [3, wrapped, true],
  [1, highlighted, true],
  [2, linked, true],
  [1, codeWithMath, true],
  [2, address, true],
  [1, linkWithDollars, true],
  [1, insideATag, true],
];

/** A table cell ends at a `|`, and a heading is one line. */
const NOT_IN_A_CELL: readonly Piece[] = [formulaWithMarks, formulaOverLines];

function pieceFor(draft: Draft, line: Line, allowed: (piece: Piece) => boolean): Piece {
  const choices = PIECES.filter(([, piece, tight]) => allowed(piece) && !(tight && line.pending));
  const total = choices.reduce((sum, [weight]) => sum + weight, 0);
  let pick = draft.random() * total;
  for (const [weight, piece] of choices) {
    pick -= weight;
    if (pick < 0) return piece;
  }
  return word;
}

/** Pieces with a space between them: the text of a paragraph, cell or heading. */
function running(draft: Draft, most: number, allowed: (piece: Piece) => boolean): string {
  const line: Line = { text: '', pending: false };
  const pieces = 1 + Math.floor(draft.random() * most);
  for (let index = 0; index < pieces; index += 1) {
    const piece = pieceFor(draft, line, allowed);
    const written = piece(draft, line);
    line.text += line.text === '' ? written : ` ${written}`;
  }
  return line.text;
}

/** The same for a table cell or a heading, which hold one line and no block. */
function runningInOneLine(draft: Draft, most: number): string {
  draft.inParagraph = false;
  try {
    return running(draft, most, (piece) => !NOT_IN_A_CELL.includes(piece));
  } finally {
    draft.inParagraph = true;
  }
}

/** The lines of a paragraph. */
function paragraph(draft: Draft): string[] {
  let text = running(draft, 5, () => true);
  if (draft.chance(0.25)) {
    // The formula starts after a space, so it may follow an amount of money.
    const line: Line = { text: '', pending: false };
    text += ` ${formulaOverLines(draft, line)}`;
  }
  // Some of the spaces between words are line ends.
  return text
    .split(' ')
    .reduce((joined, part) => {
      // Not before what would start a list item, a heading or a quote or
      // make a heading of the line above.
      const lineEnd = joined !== '' && draft.chance(0.12) && !/^[-+*#>=]|^\d+\./.test(part);
      return joined === '' ? part : `${joined}${lineEnd ? '\n' : ' '}${part}`;
    }, '')
    .split('\n');
}

/**
 * The lines of a block of math. `asParagraph`: the block is to go on without
 * the marker of its container, which only the lines of a paragraph can. Then
 * it starts with math right after its `$$` and holds no line that would end
 * a paragraph.
 */
function block(draft: Draft, asParagraph: boolean): string[] {
  // Lines after the first that start far to the right, as one writes to
  // line up a long formula. No fence closes a block from there, so such a
  // block too is read as the lines of a paragraph.
  const indented = !asParagraph && draft.chance(0.12);
  const templates = asParagraph || indented ? BLOCK_TEX : [...BLOCK_TEX, ...BLOCK_ONLY_TEX];
  const tex = draft.pick(templates)(draft.word('m'));
  draft.expected.math.push({ tex: tex.join('\n'), display: true });
  const first = tex[0] as string;
  const last = tex[tex.length - 1] as string;

  if (indented) {
    draft.used('block: lines after the first start far to the right');
    const lines = draft.pick([
      [`$$${first}`, ...tex.slice(1), '$$'],
      ['$$', ...tex.slice(0, -1), `${last}$$`],
      tex.length === 1 ? [`$$${first}`, '$$'] : [`$$${first}`, ...tex.slice(1, -1), `${last}$$`],
    ]);
    return lines.map((line, at) => (at === 0 ? line : `      ${line}`));
  }

  const forms = ['math after the opening $$', 'both'];
  if (!asParagraph) forms.push('$$ lines', 'math before the closing $$', '$$$ lines');
  if (!asParagraph && tex.length === 1) {
    forms.push('$$x$$ on one line', '$$x$$ on one line', '$$x$$ on one line');
  }
  const form = draft.pick(forms);
  draft.used(`block: ${form}`);
  switch (form) {
    case '$$x$$ on one line':
      return [`$$${first}$$`];
    case '$$$ lines':
      // A block that three `$` open takes three to close.
      return ['$$$', ...tex, '$$$'];
    case 'math after the opening $$':
      return [`$$${draft.chance(0.5) ? ' ' : ''}${first}`, ...tex.slice(1), '$$'];
    case 'math before the closing $$':
      return ['$$', ...tex.slice(0, -1), `${last}$$`];
    case 'both':
      return tex.length === 1
        ? [`$$${first}`, '$$']
        : [`$$${first}`, ...tex.slice(1, -1), `${last}$$`];
    default:
      return ['$$', ...tex, '$$'];
  }
}

/** A block of math between two lines of a paragraph, no blank line around it. */
function blockInAParagraph(draft: Draft): string[] {
  const before = draft.word('t');
  const after = draft.word('t');
  draft.expected.text.push(before, after);
  draft.used('block between the lines of a paragraph');
  return [`${before} 글`, ...block(draft, false), `${after} 글`];
}

/** Two blocks of math with no line between them. */
function twoBlocks(draft: Draft): string[] {
  draft.used('two blocks on adjacent lines');
  return [...block(draft, false), ...block(draft, false)];
}

/** A code block that holds what would be math outside it. */
function codeBlock(draft: Draft): string[] {
  const fence = draft.pick(['```', '~~~', '~~~~']);
  const inside = [`${draft.word('c')} $${draft.word('c')}$ $${draft.amount()}`];
  if (draft.chance(0.6)) {
    // A block of math written out as an example.
    inside.unshift('$$');
    inside.push(draft.pick(['$$', `${draft.word('c')}$$`]));
  } else if (draft.chance(0.5)) {
    inside.push(`$$${draft.word('c')}`);
  }
  for (const line of inside) {
    if (line !== '$$') draft.expected.code.push(line);
  }
  draft.used(`code block fenced with ${fence}`);
  return [fence, ...inside, fence];
}

function table(draft: Draft): string[] {
  const cell = (): string => runningInOneLine(draft, 2);
  const head = draft.word('t');
  draft.expected.text.push(head);
  draft.used('table');
  return [
    `| ${head} | 글 |`,
    '| - | - |',
    `| ${cell()} | ${cell()} |`,
    `| ${cell()} | ${cell()} |`,
  ];
}

function heading(draft: Draft): string[] {
  draft.used('heading');
  return [`## ${runningInOneLine(draft, 3)}`];
}

/** What stands before the first line of a container and before the others. */
const CONTAINERS: readonly (readonly [string, string, string])[] = [
  ['quote', '> ', '> '],
  ['list item', '- ', '  '],
  ['numbered item', '1. ', '   '],
  ['list item in a quote', '> - ', '>   '],
];

/** The blocks of one note, each a list of lines. */
function noteBlocks(draft: Draft): string[][] {
  const blocks: string[][] = [];
  const count = 1 + Math.floor(draft.random() * 5);
  for (let index = 0; index < count; index += 1) {
    const kind = draft.random();
    // A block of math over several lines may go on without the marker of
    // its container. Then it is read as part of a paragraph, where a line
    // that looks like a list item or a heading would start one.
    const lazy = draft.chance(0.2);
    let lines: string[];
    if (kind < 0.36) lines = paragraph(draft);
    else if (kind < 0.62) lines = block(draft, lazy);
    else if (kind < 0.7) lines = blockInAParagraph(draft);
    else if (kind < 0.75) lines = twoBlocks(draft);
    else if (kind < 0.82) lines = codeBlock(draft);
    else if (kind < 0.91) lines = table(draft);
    else lines = heading(draft);
    const isBlock = kind >= 0.36 && kind < 0.62;
    const isTable = kind >= 0.82 && kind < 0.91;
    const isHeading = kind >= 0.91;

    const where = draft.random();
    if (isHeading || where < 0.4) {
      blocks.push(lines);
    } else if (where < 0.75 && !isTable) {
      const [name, first, rest] = draft.pick(CONTAINERS);
      const goesOnBare = isBlock && lazy && lines.length > 1;
      draft.used(goesOnBare ? `${name}, lines without its marker` : name);
      blocks.push(
        lines.map((line, at) => {
          if (at === 0) return `${first}${line}`;
          if (goesOnBare) return line;
          return `${rest}${line}`.trimEnd();
        })
      );
    } else if (where < 0.9 && !isTable) {
      const label = draft.word('f');
      const reference = draft.word('t');
      draft.expected.text.push(reference);
      const goesOnBare = isBlock && lazy && lines.length > 1;
      draft.used(goesOnBare ? 'footnote, lines without its indentation' : 'footnote');
      blocks.push([`${reference}[^${label}]`]);
      blocks.push(
        lines.map((line, at) => {
          if (at === 0) return `[^${label}]: ${line}`;
          if (goesOnBare) return line;
          return `    ${line}`.trimEnd();
        })
      );
    } else if (!isTable) {
      draft.used('callout');
      blocks.push(['> [!note] 제목', ...lines.map((line) => `> ${line}`.trimEnd())]);
    } else {
      blocks.push(lines);
    }
  }
  return blocks;
}

const htmlParser = unified().use(rehypeParse, { fragment: true });

interface Page {
  /** The TeX of every formula drawn, and whether it is set apart. */
  readonly math: Formula[];
  /** The text outside math and code. */
  readonly text: string;
  /** The text inside code. */
  readonly code: string;
  readonly errors: number;
}

function classes(node: Element): string[] {
  const value = node.properties.className;
  return Array.isArray(value) ? value.map(String) : [];
}

function textOf(node: Nodes): string {
  if (node.type === 'text') return node.value;
  if (node.type === 'element' || node.type === 'root') return node.children.map(textOf).join('');
  return '';
}

function annotation(node: Nodes): string | undefined {
  if (node.type !== 'element' && node.type !== 'root') return undefined;
  if (node.type === 'element' && node.tagName === 'annotation') return textOf(node);
  for (const child of node.children) {
    const found = annotation(child);
    if (found !== undefined) return found;
  }
  return undefined;
}

function read(html: string): Page {
  const math: Formula[] = [];
  let text = '';
  let code = '';
  let errors = 0;
  const walk = (node: Nodes, display: boolean, inCode: boolean): void => {
    if (node.type === 'text') {
      if (inCode) code += node.value;
      else text += node.value;
      return;
    }
    if (node.type !== 'element' && node.type !== 'root') return;
    if (node.type === 'element') {
      const names = classes(node);
      if (names.includes('katex-error')) errors += 1;
      if (names.includes('katex')) {
        math.push({ tex: annotation(node) ?? '', display });
        return;
      }
      const nowDisplay = display || names.includes('katex-display');
      const nowCode = inCode || node.tagName === 'code' || node.tagName === 'pre';
      for (const child of node.children) walk(child, nowDisplay, nowCode);
      return;
    }
    for (const child of node.children) walk(child, display, inCode);
  };
  walk(htmlParser.parse(html), false, false);
  return { math, text, code, errors };
}

/** TeX with every run of white space as one space: line ends do not matter. */
function spaced(tex: string): string {
  return tex.replace(/\s+/g, ' ').trim();
}

/** What a page shows that its note does not ask for, or the other way round. */
function differences(expected: Expected, page: Page): string[] {
  const found: string[] = [];
  if (page.errors > 0) found.push(`${page.errors} formula(s) that KaTeX could not set`);

  const drawn = page.math.map(
    (formula) => `${formula.display ? 'block' : 'line'}: ${spaced(formula.tex)}`
  );
  const wanted = expected.math.map(
    (formula) => `${formula.display ? 'block' : 'line'}: ${spaced(formula.tex)}`
  );
  for (const formula of wanted) {
    const at = drawn.indexOf(formula);
    if (at === -1) found.push(`not drawn (${formula})`);
    else drawn.splice(at, 1);
  }
  for (const formula of drawn) found.push(`drawn but not asked for (${formula})`);

  for (const written of expected.text) {
    if (!page.text.includes(written)) found.push(`"${written}" is not in the text`);
  }
  for (const written of expected.code) {
    if (!page.code.includes(written)) found.push(`"${written}" is not in code`);
  }
  if (page.text.includes('$$')) found.push('"$$" in the text');
  return found;
}

test(
  `the site draws the math the preprocessor read (${NOTES} notes made to a known reading, seed ${SEED})`,
  { timeout: 600_000 },
  async () => {
    if (!existsSync(PREPROCESSOR)) {
      throw new Error(
        `this test runs the preprocessor: build it first with ` +
          `"cargo build --release --manifest-path preprocessor/Cargo.toml" (no file at ${PREPROCESSOR})`
      );
    }
    const work = mkdtempSync(join(tmpdir(), 'math-readers-'));
    try {
      const notes = join(work, 'notes');
      const content = join(work, 'content');
      mkdirSync(notes);
      const random = seeded(SEED);
      const kinds = new Map<string, number>();
      const drafts: { body: string; expected: Expected }[] = [];
      const name = (index: number): string => `n${String(index).padStart(6, '0')}`;
      for (let index = 0; index < NOTES; index += 1) {
        const draft = new Draft(random, kinds);
        const written = `---\npublished: 2024-01-01\n---\n${noteBlocks(draft)
          .map((lines) => lines.join('\n'))
          .join('\n\n')}\n`.replaceAll(TIE, ' ');
        // One note in ten ends its lines the way Windows does.
        const windows = draft.chance(0.1);
        if (windows) draft.used('note with CRLF line ends');
        const note = windows ? written.replace(/\n/g, '\r\n') : written;
        drafts.push({ body: note, expected: draft.expected });
        writeFileSync(join(notes, `${name(index)}.md`), note);
      }

      const run = spawnSync(PREPROCESSOR, [notes, content], {
        encoding: 'utf8',
        maxBuffer: 1 << 28,
      });
      if (run.status !== 0) {
        throw new Error(
          `the preprocessor failed (exit ${run.status}):\n${run.stderr.slice(-2000)}`
        );
      }

      const failures: string[] = [];
      for (let index = 0; index < NOTES; index += 1) {
        const draft = drafts[index] as { body: string; expected: Expected };
        const published = readFileSync(join(content, 'posts', `${name(index)}.md`), 'utf8');
        const html = await renderMarkdown(published, { assetsDir: join(content, 'assets') });
        const found = differences(draft.expected, read(html));
        if (found.length > 0) {
          failures.push(
            `note ${index}: ${found.join('; ')}\n` +
              `  note:      ${JSON.stringify(draft.body)}\n` +
              `  published: ${JSON.stringify(published.replace(/^---\n[\s\S]*?\n---\n/, ''))}`
          );
        }
      }
      if (process.env.MATH_READERS_REPORT) {
        const counts = [...kinds].sort().map(([kind, count]) => `${count}\t${kind}`);
        writeFileSync(
          process.env.MATH_READERS_REPORT,
          `${counts.join('\n')}\n\n${failures.join('\n')}\n`
        );
      }
      expect(
        failures.slice(0, 5),
        `${failures.length} of ${NOTES} notes (seed ${SEED}) are not drawn as they were read`
      ).toEqual([]);
    } finally {
      rmSync(work, { recursive: true, force: true });
    }
  }
);

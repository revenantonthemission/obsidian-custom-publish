// What HTML of a note reaches a page: the allowlist.
//
// A note may hold HTML, and Obsidian shows it after cleaning it ("HTML
// content" in its help). The site does the same, by a list of its own: the
// owner decided that HTML written in a note passes an allowlist
// (docs/authoring/obsidian-syntax.md, "소유자가 정한 것" 4). The page a note
// becomes is public and carries no second guard: the site sends no
// Content-Security-Policy, so a `<script>` that reached the page would run.
//
// The rule is deny by default. An element, an attribute, an address scheme
// or a style property passes only when it is named below. Everything else is
// taken out, and nothing is added or rewritten.
//
// Where it stands: right behind the step that parses the HTML of a note
// (`rehypeRaw`), over the whole tree. The tree then holds three things that
// cannot be told apart, and need not be: what Markdown made (which is not
// safe by itself: `[글](javascript:…)` is a link), what the preprocessor
// wrote as HTML (link anchors, diagrams, block ids) and what the note's
// author wrote. All of it passes the same list, so the list also names what
// Markdown and the preprocessor make. The steps behind this one (callouts,
// code colors, math, captions) add elements of the site's own and are not
// read again.
//
// Any other tree that is built from the text of a note has to pass this step
// too, before a trusted step works on it: the captions' own small pipeline in
// render.ts does.
//
// Widening a list below loosens a security rule: say so in the pull request's
// title, as for any loosened check (AGENTS.md, "테스트").

import type { Element, ElementContent, Properties, Root, RootContent } from 'hast';

/** Attributes any allowed element may carry. */
const ANY_ELEMENT: readonly string[] = [
  'className',
  'id',
  'title',
  'lang',
  'dir',
  'style',
  // How older HTML centers a block: `<p align="center">`.
  'align',
  'ariaLabel',
  'ariaLabelledBy',
  'ariaDescribedBy',
  'ariaHidden',
];

/**
 * The elements that pass, each with the attributes it may carry besides
 * ANY_ELEMENT. Names are the property names of the HTML tree (`className`
 * for `class`, `dateTime` for `datetime`).
 */
const ELEMENTS: Readonly<Record<string, readonly string[]>> = {
  // Text.
  // `dataFootnoteRef` and `dataFootnoteBackref` mark the links of a footnote
  // (Markdown writes them, the styles read them).
  a: ['href', 'rel', 'target', 'download', 'dataFootnoteRef', 'dataFootnoteBackref'],
  abbr: [],
  b: [],
  bdi: [],
  bdo: [],
  big: [],
  br: [],
  cite: [],
  code: [],
  del: ['cite', 'dateTime'],
  dfn: [],
  em: [],
  font: ['color', 'size', 'face'],
  i: [],
  ins: ['cite', 'dateTime'],
  kbd: [],
  mark: [],
  q: ['cite'],
  rp: [],
  rt: [],
  ruby: [],
  s: [],
  samp: [],
  small: [],
  span: [],
  strike: [],
  strong: [],
  sub: [],
  sup: [],
  time: ['dateTime'],
  tt: [],
  u: [],
  var: [],
  wbr: [],

  // Blocks.
  blockquote: ['cite'],
  center: [],
  dd: [],
  details: ['open'],
  div: [],
  dl: [],
  dt: [],
  figcaption: [],
  figure: [],
  h1: [],
  h2: [],
  h3: [],
  h4: [],
  h5: [],
  h6: [],
  hr: [],
  li: ['value'],
  ol: ['start', 'reversed', 'type'],
  p: [],
  pre: [],
  // The footnote section Markdown writes carries `data-footnotes`.
  section: ['dataFootnotes'],
  summary: [],
  ul: [],

  // Tables.
  caption: [],
  col: ['span', 'width'],
  colgroup: ['span'],
  table: ['width'],
  tbody: [],
  td: ['colSpan', 'rowSpan', 'headers', 'width'],
  tfoot: [],
  th: ['colSpan', 'rowSpan', 'headers', 'scope', 'width'],
  thead: [],
  tr: [],

  // Pictures, sound, video. No `autoplay`, no `srcset`.
  img: ['src', 'alt', 'width', 'height'],
  audio: ['src', 'controls', 'loop', 'muted', 'preload'],
  video: [
    'src',
    'controls',
    'loop',
    'muted',
    'preload',
    'poster',
    'width',
    'height',
    'playsInline',
  ],
  source: ['src', 'type'],
  track: ['src', 'kind', 'srcLang', 'label', 'default'],

  // Another site's page in a frame (Obsidian's help, "Embed web pages").
  // `srcdoc` would hold a page of the note's own that runs as this site, and
  // `allow` would hand the framed page the camera or the microphone: neither
  // passes. `sandbox` only takes rights away.
  iframe: [
    'src',
    'width',
    'height',
    'allowFullScreen',
    'loading',
    'referrerPolicy',
    'sandbox',
    'frameBorder',
  ],

  // Only the checkbox of a task (see `keeps` below).
  input: ['type', 'checked', 'disabled'],
};

/**
 * Elements that go with everything in them. What they hold is not text to
 * read: code that runs, styles for the whole page, another document, a form
 * control's own data, drawings with a script language of their own.
 */
const DROPPED_WITH_CONTENT: ReadonlySet<string> = new Set([
  'script',
  'style',
  'template',
  'noscript',
  'object',
  'embed',
  'applet',
  'frame',
  'frameset',
  'iframe',
  'svg',
  'math',
  'head',
  'title',
  'select',
  'textarea',
  'canvas',
]);

/** Attributes that hold an address, and the schemes each may use. */
const LINK_SCHEMES: ReadonlySet<string> = new Set([
  'http',
  'https',
  'mailto',
  'tel',
  // Links that only the Obsidian app opens. Whether the site should show
  // them is the owner's open decision (row d23); until then they pass as
  // they did.
  'obsidian',
]);
const SOURCE_SCHEMES: ReadonlySet<string> = new Set(['http', 'https']);
const ADDRESSES: Readonly<Record<string, ReadonlySet<string>>> = {
  href: LINK_SCHEMES,
  cite: LINK_SCHEMES,
  src: SOURCE_SCHEMES,
  poster: SOURCE_SCHEMES,
};

/** Elements that are nothing without their `src`. */
const NEEDS_SOURCE: ReadonlySet<string> = new Set(['img', 'iframe', 'source', 'track']);

/**
 * The style properties an element may set on itself: how its own text and box
 * look. Nothing that moves it over the page (`position`), loads something
 * (`background`, `content`), or reaches past it.
 */
const STYLE_PROPERTIES: ReadonlySet<string> = new Set([
  'color',
  'background-color',
  'opacity',
  'font-family',
  'font-size',
  'font-style',
  'font-weight',
  'font-variant',
  'letter-spacing',
  'word-spacing',
  'line-height',
  'text-align',
  'text-decoration',
  'text-decoration-line',
  'text-decoration-color',
  'text-decoration-style',
  'text-indent',
  'text-transform',
  'vertical-align',
  'white-space',
  'word-break',
  'overflow-wrap',
  'display',
  'float',
  'clear',
  'width',
  'min-width',
  'max-width',
  'height',
  'min-height',
  'max-height',
  'margin',
  'margin-top',
  'margin-right',
  'margin-bottom',
  'margin-left',
  'padding',
  'padding-top',
  'padding-right',
  'padding-bottom',
  'padding-left',
  'border',
  'border-top',
  'border-right',
  'border-bottom',
  'border-left',
  'border-width',
  'border-style',
  'border-color',
  'border-radius',
  'border-collapse',
  'border-spacing',
  'list-style-type',
  'page-break-before',
  'page-break-after',
  'page-break-inside',
  'break-before',
  'break-after',
  'break-inside',
]);

/** The functions a style value may call. None of them loads anything. */
const STYLE_FUNCTIONS: ReadonlySet<string> = new Set([
  'rgb',
  'rgba',
  'hsl',
  'hsla',
  'calc',
  'min',
  'max',
  'clamp',
  'var',
]);

/**
 * The lists above, for the test that writes them out a second time
 * (html-allowlist.test.ts, "the lists are these and no wider"). A list cannot
 * be widened here alone: the test's own copy has to change with it, and a
 * changed expectation is named in the pull request (AGENTS.md, "테스트").
 */
export const ALLOWLIST = {
  anyElement: ANY_ELEMENT,
  elements: ELEMENTS,
  droppedWithContent: DROPPED_WITH_CONTENT,
  linkSchemes: LINK_SCHEMES,
  sourceSchemes: SOURCE_SCHEMES,
  needsSource: NEEDS_SOURCE,
  styleProperties: STYLE_PROPERTIES,
  styleFunctions: STYLE_FUNCTIONS,
} as const;

/** Told about each thing that is taken out, in fixed words (see `named`). */
export type Removal = (what: string) => void;

/**
 * Takes out of `tree` everything the lists above do not name. Changes the
 * tree in place and returns it.
 */
export function keepAllowedHtml<Tree extends Root | Element>(tree: Tree, removed?: Removal): Tree {
  tree.children = allowedChildren(tree.children, removed ?? (() => undefined)) as Tree['children'];
  return tree;
}

/** The transformer for a pipeline. What it took out is counted in the file's data. */
export function rehypeAllowedHtml() {
  return (tree: Root, file: { data: Record<string, unknown> }): void => {
    keepAllowedHtml(tree, removalCounter(file));
  };
}

const REMOVED_KEY = 'removedHtml';

/** A `Removal` that counts into `file.data`, next to what earlier passes counted. */
function removalCounter(file: { data: Record<string, unknown> }): Removal {
  return (what) => {
    const counts =
      file.data[REMOVED_KEY] instanceof Map
        ? (file.data[REMOVED_KEY] as Map<string, number>)
        : new Map<string, number>();
    counts.set(what, (counts.get(what) ?? 0) + 1);
    file.data[REMOVED_KEY] = counts;
  };
}

/** What the allowlist took out while `file` was rendered: fixed words and counts. */
export function removedHtml(file: { data: Record<string, unknown> }): ReadonlyMap<string, number> {
  const counts = file.data[REMOVED_KEY];
  return counts instanceof Map ? (counts as Map<string, number>) : new Map();
}

function allowedChildren(children: readonly RootContent[], removed: Removal): ElementContent[] {
  const kept: ElementContent[] = [];
  for (const node of children) {
    if (node.type === 'text') {
      kept.push(node);
    } else if (node.type === 'element') {
      kept.push(...allowedElement(node, removed));
    } else {
      // Comments, doctypes, and HTML that was not parsed. The preprocessor
      // takes comments out of a note already; none belongs on the page.
      removed(node.type === 'comment' ? '<!-- -->' : `a ${named(node.type)} node`);
    }
  }
  return kept;
}

/** `node` as it may stay: itself, its children in its place, or nothing. */
function allowedElement(node: Element, removed: Removal): ElementContent[] {
  const tag = node.tagName.toLowerCase();
  const attributes = Object.hasOwn(ELEMENTS, tag) ? ELEMENTS[tag] : undefined;

  if (attributes === undefined || !keeps(tag, node.properties)) {
    if (DROPPED_WITH_CONTENT.has(tag) || attributes !== undefined) {
      removed(`<${named(tag)}>`);
      return [];
    }
    // An element the list does not know keeps its words: the tag goes, what
    // it held stays where it was.
    removed(`<${named(tag)}> (its content stays)`);
    return allowedChildren(node.children, removed);
  }

  const lostSource = allowedProperties(tag, attributes, node.properties, removed);
  if (lostSource && NEEDS_SOURCE.has(tag)) {
    removed(`<${named(tag)}>`);
    return [];
  }
  // What stands inside a frame's tags is not shown where frames work.
  if (tag === 'iframe') {
    node.children = [];
    return [node];
  }
  let tookOut = false;
  node.children = allowedChildren(node.children, (what) => {
    tookOut = true;
    removed(what);
  });
  // Markdown puts HTML that stands in a line of text into a paragraph. When
  // all of it went, the paragraph that only held it goes too.
  if (tag === 'p' && tookOut && node.children.every(isBlank)) return [];
  return [node];
}

function isBlank(node: ElementContent): boolean {
  return node.type === 'text' && node.value.trim() === '';
}

/** Whether an element of an allowed kind is one of those that pass. */
function keeps(tag: string, properties: Properties): boolean {
  // A text field or a button would make the page a form. A task's checkbox
  // is the only input Markdown writes.
  if (tag === 'input') return properties.type === 'checkbox';
  // A frame shows another site's page, or nothing.
  if (tag === 'iframe') return typeof properties.src === 'string' && properties.src !== '';
  return true;
}

/**
 * Deletes from `properties` what `tag` may not carry. Returns whether its
 * `src` was among it.
 */
function allowedProperties(
  tag: string,
  attributes: readonly string[],
  properties: Properties,
  removed: Removal
): boolean {
  let lostSource = false;
  for (const name of Object.keys(properties)) {
    const value = properties[name];
    if (!attributes.includes(name) && !ANY_ELEMENT.includes(name)) {
      removed(`${attribute(name)} on <${named(tag)}>`);
      delete properties[name];
      if (name === 'src') lostSource = true;
      continue;
    }
    const schemes = Object.hasOwn(ADDRESSES, name) ? ADDRESSES[name] : undefined;
    if (schemes !== undefined && !allowedAddress(value, schemes)) {
      removed(`${attribute(name)} on <${named(tag)}> (its address)`);
      delete properties[name];
      if (name === 'src') lostSource = true;
      continue;
    }
    if (name === 'style') {
      const style = allowedStyle(value);
      if (style !== value) removed(`style on <${named(tag)}> (some of it)`);
      if (style === '') delete properties[name];
      else properties[name] = style;
    }
  }
  return lostSource;
}

/**
 * Whether `value` is an address the site may link to or load: one without a
 * scheme (a path, `#id`, `//host/…`), or one whose scheme is in `schemes`.
 */
function allowedAddress(value: Properties[string], schemes: ReadonlySet<string>): boolean {
  if (typeof value !== 'string') return false;
  // A browser drops tabs and line endings anywhere in an address and white
  // space around it before it reads the scheme, so `java\nscript:` is
  // `javascript:`. Every control character and space goes before the check.
  // eslint-disable-next-line no-control-regex
  const address = value.replace(/[\u0000-\u0020\u007f-\u009f]+/g, '');
  const colon = address.indexOf(':');
  if (colon === -1) return true;
  const end = address.search(/[/?#]/);
  if (end !== -1 && end < colon) return true;
  return schemes.has(address.slice(0, colon).toLowerCase());
}

/**
 * The declarations of a `style` attribute that may stay, as a style value:
 * `value` itself when all of them may, `''` when none does.
 */
function allowedStyle(value: Properties[string]): string {
  if (typeof value !== 'string') return '';
  const declarations = value.split(';').filter((declaration) => declaration.trim() !== '');
  const kept = declarations.filter(allowedDeclaration);
  if (kept.length === declarations.length) return value;
  return kept.map((declaration) => declaration.trim()).join('; ');
}

function allowedDeclaration(declaration: string): boolean {
  const colon = declaration.indexOf(':');
  if (colon === -1) return false;
  const property = declaration.slice(0, colon).trim().toLowerCase();
  const value = declaration.slice(colon + 1);
  if (!STYLE_PROPERTIES.has(property)) return false;
  // A backslash can spell any name (`\75rl(`), a comment can hide one, and
  // the rest has no place in a color or a length.
  if (/[\\<>{}@:]|\/\*/.test(value)) return false;
  for (const call of value.matchAll(/([a-zA-Z_-][\w-]*)\s*\(/g)) {
    if (!STYLE_FUNCTIONS.has((call[1] ?? '').toLowerCase())) return false;
  }
  return true;
}

/**
 * A tag or attribute name for a build message. The name comes from a note, so
 * only a plain one is repeated; the messages hold no other text of a note.
 */
function named(name: string): string {
  return /^[A-Za-z][A-Za-z0-9-]{0,30}$/.test(name) ? name : '…';
}

/** An attribute's name for a build message, in the letters HTML writes it in. */
function attribute(property: string): string {
  return named(property).toLowerCase();
}

import { unified } from 'unified';
import remarkParse from 'remark-parse';
import remarkMath from 'remark-math';
import remarkGfm from 'remark-gfm';
import { remarkDefinitionList, defListHastHandlers } from 'remark-definition-list';
import remarkAbbr from '@richardtowers/remark-abbr';
import remarkCjkFriendly from 'remark-cjk-friendly';
import remarkRehype from 'remark-rehype';
import rehypeKatex from 'rehype-katex';
// Chemistry notation, `\ce{H2O}` and `\pu{25 kJ/mol}` (mhchem). Obsidian's
// math sets it without anything loaded in the note. The import adds the two
// commands to the one KaTeX that rehypeKatex draws with, so the body of a
// note and the captions both get them.
import 'katex/contrib/mhchem';
import rehypeParse from 'rehype-parse';
import rehypeRaw from 'rehype-raw';
import rehypeShiki from '@shikijs/rehype';
import { transformerMetaHighlight } from '@shikijs/transformers';
import rehypeSlug from 'rehype-slug';
import rehypeStringify from 'rehype-stringify';
import path from 'node:path';
import { EXIT, SKIP, visit } from 'unist-util-visit';
import type { Root, Element, ElementContent, Text } from 'hast';
import type { Transformer } from 'unified';
import type { ThemeRegistration } from '@shikijs/types';
import { rehypeCallouts } from './callouts';
import { rehypeHomeSections } from './home-sections';
import { rehypeAllowedHtml, removedHtml } from './html-allowlist';
import { assetImageSize } from './image-size';
import { rehypeImageSizeSyntax } from './image-size-syntax';
import { textWithLineBreaks } from './line-breaks';
import { remarkMathApart } from './math-apart';
import { remarkTaskMarks } from './task-marks';
// Xcode-style code colors (design-system-mapping.md "Code Highlighting"; R-01):
// every syntax color reaches 4.5:1 on the code panel token --c-code-bg
// (tests/unit/hig-tokens.test.ts recomputes that from these files).
import xcodeDarkJson from './shiki-themes/xcode-dark.json';
import xcodeLightJson from './shiki-themes/xcode-light.json';

/** JSON imports type `type` as string; check it, then hand Shiki its theme type. */
function shikiTheme(
  theme: { readonly name: string; readonly type: string },
  scheme: 'light' | 'dark'
): ThemeRegistration {
  if (theme.type !== scheme) {
    throw new TypeError(`Shiki theme ${theme.name} must be a ${scheme} theme.`);
  }
  return theme as unknown as ThemeRegistration;
}

const xcodeLight = shikiTheme(xcodeLightJson, 'light');
const xcodeDark = shikiTheme(xcodeDarkJson, 'dark');

export interface RenderOptions {
  /** Wrap each H2 section in section.home-card. Homepage note only (R-04). */
  readonly homeSections?: boolean;
  /**
   * The folder `/assets/…` image sources are read from for their width and
   * height (NFR2). Defaults to the preprocessor's content/assets, found the
   * way data.ts finds content/: next to the site folder Astro builds in.
   */
  readonly assetsDir?: string;
  /**
   * What a build message calls the note when the allowlist takes HTML out of
   * it (html-allowlist.ts): `posts/<slug>`. Without it there is no message.
   */
  readonly source?: string;
}

const DEFAULT_ASSETS_DIR = path.resolve('../content/assets');

/* ── Custom rehype plugins ── */

function rehypeCodeFilename() {
  return (tree: Root) => {
    visit(tree, 'element', (node: Element, index, parent) => {
      if (!parent || index === undefined) return;
      if (node.tagName !== 'pre') return;
      const code = node.children.find(
        (c): c is Element => c.type === 'element' && c.tagName === 'code'
      );
      if (!code) return;

      const meta = (code.data?.meta as string) || (code.properties?.['dataMeta'] as string) || '';
      const match = meta.match(/title[=:]"([^"]+)"/);
      if (!match) return;

      const filename = match[1];
      const wrapper: Element = {
        type: 'element',
        tagName: 'div',
        properties: { className: ['code-block'] },
        children: [
          {
            type: 'element',
            tagName: 'div',
            properties: { className: ['code-filename'] },
            children: [{ type: 'text', value: filename }],
          },
          node,
        ],
      };
      parent.children[index] = wrapper;
    });
  };
}

function isImage(node: unknown): node is Element {
  return (node as Element).type === 'element' && (node as Element).tagName === 'img';
}

/**
 * How much text may come before the lead image, in non-space characters. A
 * 320 px phone fits about 17 Korean characters to a line and 16–20 body lines
 * below the post header, so an image after more text than this starts below
 * the first screen. Real posts put a median of about 1,000 characters before
 * their first image (review finding R-16).
 */
export const LEAD_IMAGE_MAX_PRECEDING_CHARS = 280;

/**
 * The likeliest Largest Contentful Paint image: the first image of the
 * document, or both images of its light/dark diagram pair, only one of which
 * is visible in each appearance. There is none when more than
 * LEAD_IMAGE_MAX_PRECEDING_CHARS of text comes first: the page's LCP is then
 * text, and a high-priority image download would only compete with it (R-16).
 */
function leadImages(tree: Root): ReadonlySet<Element> {
  let precedingChars = 0;
  let lead: ReadonlySet<Element> = new Set();
  visit(tree, (node, _index, parent) => {
    if (node.type === 'text') {
      precedingChars += node.value.replace(/\s/g, '').length;
      return precedingChars > LEAD_IMAGE_MAX_PRECEDING_CHARS ? EXIT : undefined;
    }
    if (!isImage(node)) return undefined;
    const container = parent?.type === 'element' ? parent : null;
    const classes = container?.properties.className;
    const isPair = Array.isArray(classes) && classes.includes('diagram-container');
    lead = new Set(isPair && container ? container.children.filter(isImage) : [node]);
    return EXIT;
  });
  return lead;
}

/** Gives an `/assets/` image its file's width and height, keeping a size the note set. */
function sizeImage(node: Element, assetsDir: string): void {
  const { src, width, height } = node.properties;
  const hasWidth = width !== undefined && width !== null;
  const hasHeight = height !== undefined && height !== null;
  if (typeof src !== 'string' || (hasWidth && hasHeight)) return;
  const size = assetImageSize(assetsDir, src);
  if (size === null) return;
  if (!hasWidth && !hasHeight) {
    node.properties.width = size.width;
    node.properties.height = size.height;
    return;
  }
  // The note set one side (`![[image.png|300]]`): the other follows the file's ratio.
  const given = Number(hasWidth ? width : height);
  if (!Number.isFinite(given) || given <= 0) return;
  if (hasWidth) node.properties.height = Math.round((given * size.height) / size.width);
  else node.properties.width = Math.round((given * size.width) / size.height);
}

/**
 * How post images load (NFR2; loop-back 1). Each `/assets/` image gets its
 * file's width and height, so the browser reserves its box before it loads.
 * The CSS keeps `max-inline-size: 100%` and `block-size: auto` (diagrams:
 * `inline-size: 100%`), so the attributes give only the aspect ratio. The lead
 * image loads eagerly at high priority; every later image loads lazily.
 */
function rehypeImageLoading(): Transformer<Root> {
  return (tree, file) => {
    // renderMarkdown passes the folder in the file's data (RenderOptions.assetsDir).
    const { assetsDir } = file.data;
    const folder = typeof assetsDir === 'string' ? assetsDir : DEFAULT_ASSETS_DIR;
    const lead = leadImages(tree);
    visit(tree, 'element', (node: Element) => {
      if (!isImage(node)) return;
      node.properties.loading = lead.has(node) ? 'eager' : 'lazy';
      if (lead.has(node)) node.properties.fetchPriority = 'high';
      node.properties.decoding = 'async';
      sizeImage(node, folder);
    });
  };
}

/** The caption of `node`: the alt text of an image that has one. */
function captionOf(node: ElementContent): string | null {
  if (node.type !== 'element' || node.tagName !== 'img') return null;
  const { alt } = node.properties;
  return typeof alt === 'string' && alt !== '' && alt !== 'image' ? alt : null;
}

/** `image` in a figure, with `caption` below it. */
function captionedFigure(image: Element, caption: string): Element {
  return {
    type: 'element',
    tagName: 'figure',
    properties: { className: ['image-figure'] },
    children: [
      image,
      {
        type: 'element',
        tagName: 'figcaption',
        properties: {},
        children: [{ type: 'text', value: caption }],
      },
    ],
  };
}

function isBlank(node: ElementContent): boolean {
  return node.type === 'text' && node.value.trim() === '';
}

function isBreak(node: ElementContent): boolean {
  return node.type === 'element' && node.tagName === 'br';
}

/**
 * The children of a paragraph, line by line. A text is cut at every line
 * ending it holds; an element stays whole on the line where it starts. The
 * `<br>` of a line break stands at the end of its line: the line ending
 * comes right behind it (line-breaks.ts).
 */
function paragraphLines(children: ElementContent[]): ElementContent[][] {
  const lines: ElementContent[][] = [[]];
  for (const child of children) {
    if (child.type !== 'text') {
      lines.at(-1)?.push(child);
      continue;
    }
    child.value.split('\n').forEach((piece, at) => {
      if (at > 0) lines.push([]);
      if (piece !== '') lines.at(-1)?.push({ type: 'text', value: piece });
    });
  }
  return lines;
}

/**
 * The image that stands alone on `line`, if one does. The line break at the
 * end of the line only ends it.
 */
function loneImage(line: ElementContent[]): Element | null {
  const held = line.filter((node) => !isBlank(node));
  const last = held.at(-1);
  if (last !== undefined && isBreak(last)) held.pop();
  const [only] = held;
  if (held.length !== 1 || only?.type !== 'element' || only.tagName !== 'img') return null;
  return only;
}

/**
 * What stands in place of `paragraph` when one of its lines is a captioned
 * image alone: that image as a figure, and the lines around it as
 * paragraphs. `null` when it has no such line.
 */
function paragraphWithFigures(paragraph: Element): ElementContent[] | null {
  const lines = paragraphLines(paragraph.children);
  const figures = lines.map((line) => {
    const image = loneImage(line);
    const caption = image === null ? null : captionOf(image);
    return image === null || caption === null ? null : captionedFigure(image, caption);
  });
  if (figures.every((figure) => figure === null)) return null;

  const blocks: ElementContent[] = [];
  let open: ElementContent[] = [];
  const close = () => {
    // The break that ended the last line led to the figure, which is a block
    // of its own now. A paragraph does not end with a line break.
    while (open.length > 0) {
      const last = open[open.length - 1];
      if (last === undefined || !(isBlank(last) || isBreak(last))) break;
      open.pop();
    }
    if (open.some((node) => !isBlank(node))) {
      blocks.push({ ...paragraph, children: open });
    }
    open = [];
  };
  lines.forEach((line, at) => {
    const figure = figures[at];
    if (figure) {
      close();
      blocks.push(figure);
      return;
    }
    if (open.length > 0) open.push({ type: 'text', value: '\n' });
    open.push(...line);
  });
  close();
  return blocks.flatMap((block, at) =>
    at === 0 ? [block] : [{ type: 'text', value: '\n' } satisfies Text, block]
  );
}

/**
 * Wraps an image that has alt text in a figure with that caption.
 *
 * In a paragraph, an image is a figure when it stands alone on its line. The
 * preprocessor writes an embedded image file as a Markdown image, and
 * Markdown makes one paragraph of lines without a blank line between them:
 * two images on two lines, or an image and the text right below it. The
 * figure takes the place of its line, and the lines around it stay
 * paragraphs, so the HTML never nests a figure in a paragraph.
 *
 * An image with other text on its line, or inside a link, keeps only its alt
 * text. Outside a paragraph (a list item, a table cell, HTML written in a
 * note) an image with alt text is a figure where it stands.
 */
function rehypeImageCaption() {
  return (tree: Root) => {
    visit(tree, 'element', (node: Element, index, parent) => {
      if (!parent || index === undefined) return;
      const caption = captionOf(node);
      if (caption === null) return;
      if (parent.type === 'element' && (parent.tagName === 'a' || parent.tagName === 'p')) return;
      parent.children[index] = captionedFigure(node, caption);
    });

    visit(tree, 'element', (node: Element, index, parent) => {
      if (!parent || index === undefined) return;
      if (node.tagName !== 'p') return;
      const blocks = paragraphWithFigures(node);
      if (blocks === null) return;
      parent.children.splice(index, 1, ...blocks);
      return [SKIP, index + blocks.length];
    });
  };
}

/**
 * Renders a caption's inline content. A caption arrives as plain text — an
 * image's alt text, or a diagram fence's `caption` parameter — so math such as
 * `$X_1$` needs its own pass to become typeset. The preprocessor leaves a
 * caption as the note has it, so here a single `$` still opens math.
 */
const captionProcessor = unified()
  .use(remarkParse)
  .use(remarkMath)
  .use(remarkRehype)
  // A caption is read as Markdown a second time here, behind the allowlist
  // of the main pipeline: a link or an image written in it passes the same
  // list (html-allowlist.ts).
  .use(rehypeAllowedHtml)
  .use(rehypeKatex, { strict: false });

/** The file a pipeline step is handed: the note being rendered. */
type NoteFile = Parameters<Transformer<Root>>[1];

/**
 * The inline content of a caption, with its math rendered. `file` is the
 * note's: what the allowlist takes out of a caption is counted with the rest.
 */
function captionContent(caption: string, file: NoteFile): ElementContent[] {
  const rendered = captionProcessor.runSync(captionProcessor.parse(caption), file);
  const paragraph = rendered.children[0];
  if (paragraph?.type === 'element' && paragraph.tagName === 'p') return paragraph.children;
  return [{ type: 'text', value: caption }];
}

/**
 * Renders the inline content of every figure caption. Captions are plain-text
 * carriers, so the markdown pipeline never sees them; this pass gives them the
 * same math the body text gets.
 */
function rehypeCaptionContent(): Transformer<Root> {
  return (tree, file) => {
    visit(tree, 'element', (node: Element) => {
      if (node.tagName !== 'figcaption') return;
      // A caption that already carries markup keeps it; only plain text is
      // rendered here.
      if (node.children.some((child) => child.type !== 'text')) return;
      const text = node.children.map((child) => (child as Text).value).join('');
      if (!text.trim()) return;
      node.children = captionContent(text, file);
    });
  };
}

function rehypeTableWrapper() {
  return (tree: Root) => {
    visit(tree, 'element', (node: Element, index, parent) => {
      if (!parent || index === undefined) return;
      if (node.tagName !== 'table') return;

      const wrapper: Element = {
        type: 'element',
        tagName: 'div',
        properties: { className: ['table-wrapper'] },
        children: [node],
      };
      parent.children[index] = wrapper;
    });
  };
}

/** The markdown pipeline; `homeSections` adds the homepage card step (R-04). */
function createProcessor(homeSections: boolean) {
  return (
    unified()
      .use(remarkParse)
      // singleTilde: false — Obsidian only treats ~~text~~ as strikethrough;
      // the GFM default would corrupt literals like H~2~O.
      .use(remarkGfm, { singleTilde: false })
      // `- [?] 글`: a task marked with a character other than `x` is a
      // checked task, as Obsidian shows it (task-marks.ts).
      .use(remarkTaskMarks)
      // CommonMark flanking rules break **bold**은 when emphasis touches CJK
      // text or particles; this extension relaxes them the way Obsidian does.
      .use(remarkCjkFriendly)
      .use(remarkDefinitionList)
      // *[ABBR]: definition — hides the definition line and wraps occurrences
      // in <abbr title="...">.
      .use(remarkAbbr)
      // Math is only what stands between `$$`. The preprocessor decides which
      // `$` of a note are math and writes every formula that way
      // (`preprocessor/src/math.rs`), so a single `$` here is a character: an
      // amount of money, an address, a shell variable.
      .use(remarkMath, { singleDollarTextMath: false })
      // `$$$x$$$` inside a line: display math that the note wrote between
      // words. It is set apart from them, inside their paragraph
      // (math-apart.ts).
      .use(remarkMathApart)
      .use(remarkRehype, {
        allowDangerousHtml: true,
        // Korean names for the GFM footnote section and its back-references,
        // matching lang="ko" (FR5.5, C-12).
        footnoteLabel: '각주',
        footnoteBackLabel: (referenceIndex: number, rereferenceIndex: number) =>
          `본문의 ${referenceIndex + 1}번 각주 위치로 돌아가기${rereferenceIndex > 1 ? ` (${rereferenceIndex})` : ''}`,
        handlers: {
          ...defListHastHandlers,
          // Drop abbr definition nodes: without a handler remark-rehype falls
          // back to rendering their title text as bare body text.
          abbrDefinition: () => undefined,
          // A line ending in a paragraph's text is a line break, as Obsidian
          // shows it (line-breaks.ts).
          text: textWithLineBreaks,
        },
      })
      // `![글|100](주소)`: the size behind the bar becomes the image's width
      // (image-size-syntax.ts). Before rehypeRaw, so an `<img>` tag written in
      // a note is not read.
      .use(rehypeImageSizeSyntax)
      // The HTML in a note becomes elements: what the preprocessor wrote (link
      // anchors, diagrams, block ids) and what the author wrote.
      .use(rehypeRaw)
      // Only what the allowlist names stays (html-allowlist.ts). Right behind
      // rehypeRaw and before every step below: those add the site's own
      // elements, which are not read again.
      .use(rehypeAllowedHtml)
      // A quote that starts with `[!type]` becomes a callout (callouts.ts).
      .use(rehypeCallouts)
      .use(rehypeShiki, {
        themes: {
          light: xcodeLight,
          dark: xcodeDark,
        },
        defaultColor: false,
        transformers: [
          transformerMetaHighlight(),
          {
            // Inject data-language attribute on <pre> for CSS language badge
            pre(node) {
              node.properties['data-language'] = this.options.lang;
            },
          },
        ],
      })
      .use(rehypeSlug)
      .use(rehypeCodeFilename)
      .use(rehypeImageLoading)
      .use(rehypeImageCaption)
      .use(rehypeCaptionContent)
      .use(rehypeTableWrapper)
      .use(rehypeKatex, { strict: false })
      .use(rehypeHomeSections, { enabled: homeSections })
      .use(rehypeStringify)
  );
}

const postProcessor = createProcessor(false);
const homeProcessor = createProcessor(true);

/**
 * Homepage chunks are split around the profile slot and the legacy
 * recent-posts heading *after* rendering (homepage.ts), so the cards are
 * wrapped per chunk: wrapping before the split would cut through sections.
 */
const homeChunkProcessor = unified()
  .use(rehypeParse, { fragment: true })
  .use(rehypeHomeSections, { enabled: true })
  .use(rehypeStringify);

export async function renderMarkdown(md: string, options: RenderOptions = {}): Promise<string> {
  const processor = options.homeSections === true ? homeProcessor : postProcessor;
  const data = options.assetsDir === undefined ? {} : { assetsDir: options.assetsDir };
  const result = await processor.process({ value: md, data });
  if (options.source !== undefined) reportRemovedHtml(options.source, removedHtml(result));
  return String(result);
}

/**
 * Says in the build output what the allowlist took out of a note, so that
 * HTML that is missing from a page can be traced. The words are the
 * allowlist's own and tag and attribute names; no text of the note.
 */
function reportRemovedHtml(source: string, removed: ReadonlyMap<string, number>): void {
  if (removed.size === 0) return;
  // In the order of the characters' codes, the same on every machine.
  const parts = [...removed]
    .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
    .map(([what, count]) => (count > 1 ? `${what} (${count} times)` : what));
  console.warn(`html-allowlist: ${source}: took out ${parts.join(', ')}`);
}

/** Wraps each H2 section of already-rendered homepage HTML in section.home-card. */
export async function wrapHomeSections(html: string): Promise<string> {
  const result = await homeChunkProcessor.process(html);
  return String(result);
}

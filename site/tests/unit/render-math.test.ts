// What the renderer draws of math beyond plain TeX inside a line: chemistry
// notation, and display math that a note wrote between words.
//
// The text these tests render is what the preprocessor hands the site: every
// formula between `$$`, and display math that shares its line with words
// between `$$$` (`preprocessor/src/math.rs`). The syntax contract judges the
// same things from a note (`tests/unit/syntax-contract.test.ts`, rows n05
// and n28); these tests hold the renderer alone, without the preprocessor.
import { describe, expect, test } from 'vitest';

import { renderMarkdown } from '../../src/lib/render.js';

/** What KaTeX writes for math it could not set. */
const NOT_SET = /katex-error|color:#cc0000/;

describe('chemistry notation (mhchem)', () => {
  test('\\ce inside a line is set, not shown as an error', async () => {
    const html = await renderMarkdown('물은 $$\\ce{H2O}$$ 이에요.\n');
    expect(html).toContain('class="katex"');
    expect(html).not.toMatch(NOT_SET);
    // The formula keeps its TeX for a reader that takes the annotation.
    expect(html).toContain('\\ce{H2O}');
  });

  test('a reaction in a block is set', async () => {
    const html = await renderMarkdown('$$\n\\ce{2H2 + O2 -> 2H2O}\n$$\n');
    expect(html).toContain('class="katex-display"');
    expect(html).not.toMatch(NOT_SET);
  });

  test('\\pu, the unit command of the same notation, is set', async () => {
    const html = await renderMarkdown('$$\\pu{123 kJ/mol}$$\n');
    expect(html).toContain('class="katex"');
    expect(html).not.toMatch(NOT_SET);
  });

  test('a caption gets the notation too', async () => {
    const html = await renderMarkdown(
      '<img src="/assets/second.png" alt="그림 1. $\\ce{CO2}$ 의 구조" />'
    );
    const caption = /<figcaption>([\s\S]*?)<\/figcaption>/.exec(html)?.[1] ?? '';
    expect(caption).toContain('class="katex"');
    expect(caption).not.toMatch(NOT_SET);
  });

  test('a command that KaTeX does not know is still shown as an error', async () => {
    // The check above means something only while an unknown command fails.
    const html = await renderMarkdown('$$\\chemfig{H-C}$$\n');
    expect(html).toMatch(NOT_SET);
  });
});

describe('display math inside a line (`$$$…$$$`)', () => {
  test('is set apart, inside the paragraph of its words', async () => {
    const html = (await renderMarkdown('앞 글 $$$a^2 + b^2 = c^2$$$ 뒤 글\n')).trim();
    expect(html).toMatch(/^<p>앞 글 <span class="katex-display">[\s\S]*<\/span> 뒤 글<\/p>$/);
    expect(html).not.toMatch(NOT_SET);
    expect(html).not.toContain('$');
    expect(html).toContain('a^2 + b^2 = c^2');
  });

  test('two `$` keep a formula part of its line', async () => {
    const html = await renderMarkdown('앞 글 $$a^2 + b^2 = c^2$$ 뒤 글\n');
    expect(html).toContain('class="katex"');
    expect(html).not.toContain('katex-display');
  });

  test('both forms in one line: only the one between three is set apart', async () => {
    const html = await renderMarkdown('$$x$$ 와 $$$y$$$ 와 $$z$$\n');
    expect(html.match(/class="katex-display"/g)?.length).toBe(1);
    expect(html.match(/class="katex"/g)?.length).toBe(3);
    const apart = /<span class="katex-display">([\s\S]*?)<\/annotation>/.exec(html)?.[1] ?? '';
    expect(apart).toContain('>y');
  });

  test('at the start of a line, before words, it opens no block of math', async () => {
    const html = (await renderMarkdown('$$$x$$$ 뒤 글\n\n다음 문단\n')).trim();
    expect(html).toMatch(
      /^<p><span class="katex-display">[\s\S]*<\/span> 뒤 글<\/p>\s*<p>다음 문단<\/p>$/
    );
  });

  test('in a list item, a quote and a footnote', async () => {
    const item = await renderMarkdown('- 글 $$$x$$$ 글\n');
    expect(item).toMatch(/<li>글 <span class="katex-display">/);
    const quote = await renderMarkdown('> 글 $$$x$$$ 글\n');
    expect(quote).toMatch(/<blockquote>\s*<p>글 <span class="katex-display">/);
    const note = await renderMarkdown('글[^1]\n\n[^1]: 글 $$$x$$$ 글\n');
    expect(note).toMatch(/<li id="[^"]*fn-1">\s*<p>글 <span class="katex-display">/);
  });

  test('a `$` of its own inside, and a space kept off each end', async () => {
    const inside = await renderMarkdown('글 $$$a \\text{ if $b$ } c$$$ 글\n');
    expect(inside).toContain('class="katex-display"');
    expect(inside).not.toMatch(NOT_SET);
    expect(inside).toContain('a \\text{ if $b$ } c');
    const end = await renderMarkdown('글 $$$ a \\$ $$$ 글\n');
    expect(end).toContain('class="katex-display"');
    expect(end).not.toMatch(NOT_SET);
  });

  test('three `$` in code are code', async () => {
    const html = await renderMarkdown('`$$$x$$$` 와\n\n```\n글 $$$x$$$ 글\n```\n');
    expect(html).not.toContain('katex');
    expect(html).toContain('<code>$$$x$$$</code>');
  });

  test('three `$` that a backslash makes characters are text', async () => {
    const html = await renderMarkdown('글 \\$\\$\\$x 글\n');
    expect(html).not.toContain('katex');
    expect(html).toContain('$$$x');
  });
});

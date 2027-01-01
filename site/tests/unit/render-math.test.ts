// What the renderer draws of math beyond plain TeX: chemistry notation.
//
// The text these tests render is what the preprocessor hands the site: every
// formula between `$$` (`preprocessor/src/math.rs`). The syntax contract
// judges the same things from a note (`tests/unit/syntax-contract.test.ts`,
// row n05); these tests hold the renderer alone, without the preprocessor.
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

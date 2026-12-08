import { describe, expect, test } from 'vitest';

import { renderMarkdown } from '../../src/lib/render.js';

describe('image captions', () => {
  test('moves a standalone Markdown image figure out of its paragraph', async () => {
    const html = (await renderMarkdown('![두 번째 그림](/assets/second.png)')).trim();
    expect(html).toMatch(
      /^<figure class="image-figure"><img src="\/assets\/second\.png"[^>]*><figcaption>두 번째 그림<\/figcaption><\/figure>$/
    );
    expect(html).not.toContain('<p><figure');
  });

  test('keeps an image that sits inline with text out of a figure', async () => {
    const html = await renderMarkdown('앞 텍스트 ![두 번째 그림](/assets/second.png) 뒤 텍스트');
    expect(html).not.toContain('<figure');
    expect(html).toContain('alt="두 번째 그림"');
  });

  test('keeps a linked image out of a figure', async () => {
    const html = await renderMarkdown('[![두 번째 그림](/assets/second.png)](https://example.com)');
    expect(html).not.toContain('<figure');
    expect(html).toContain('alt="두 번째 그림"');
  });

  test('wraps a top-level raw image with alt text in a figure', async () => {
    const html = (
      await renderMarkdown('<img src="/assets/second.png" alt="두 번째 그림" />')
    ).trim();
    expect(html).toMatch(
      /^<figure class="image-figure"><img src="\/assets\/second\.png"[^>]*><figcaption>두 번째 그림<\/figcaption><\/figure>$/
    );
  });

  test('renders math in an image caption', async () => {
    const html = await renderMarkdown(
      '<img src="/assets/second.png" alt="그림 2. 사건 $X_1$의 확률" />'
    );
    const caption = /<figcaption>([\s\S]*?)<\/figcaption>/.exec(html)?.[1] ?? '';
    expect(caption).toContain('class="katex"');
    expect(caption).not.toContain('$X_1$');
  });

  test('renders math in a diagram caption', async () => {
    const html = await renderMarkdown(
      '<figure class="image-figure diagram-figure"><div class="diagram-container"><img src="/assets/d2-light.svg" alt="" /></div><figcaption>그림 1. $\\sqrt{d_k}$로 스케일링한다.</figcaption></figure>'
    );
    const caption = /<figcaption>([\s\S]*?)<\/figcaption>/.exec(html)?.[1] ?? '';
    expect(caption).toContain('class="katex"');
    expect(caption).not.toContain('$\\sqrt{d_k}$');
  });
});

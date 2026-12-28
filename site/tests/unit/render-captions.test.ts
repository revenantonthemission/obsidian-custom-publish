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

// An embedded image file reaches the renderer as a Markdown image
// (`![설명](/assets/그림.png)`), and Markdown joins lines that have no blank
// line between them into one paragraph. An image that has a caption and
// stands alone on its line is a figure all the same.
describe('a captioned image alone on a line of its paragraph', () => {
  const figure = (name: string, caption: string) =>
    `<figure class="image-figure"><img src="/assets/${name}.png"[^>]*><figcaption>${caption}</figcaption></figure>`;

  /** The rendered HTML without its line endings. */
  async function render(markdown: string): Promise<string> {
    return (await renderMarkdown(markdown)).replace(/\n/g, '');
  }

  test('two images on two lines are two figures', async () => {
    expect(await render('![그림 가](/assets/a.png)\n![그림 나](/assets/b.png)\n')).toMatch(
      new RegExp(`^${figure('a', '그림 가')}${figure('b', '그림 나')}$`)
    );
  });

  test('the line below the image is a paragraph of its own, read as Markdown', async () => {
    expect(await render('![그림 가](/assets/a.png)\n다음 줄의 **굵은** 글\n')).toMatch(
      new RegExp(`^${figure('a', '그림 가')}<p>다음 줄의 <strong>굵은</strong> 글</p>$`)
    );
  });

  test('the lines above and below the image are paragraphs around the figure', async () => {
    expect(await render('앞 줄\n![그림 가](/assets/a.png)\n뒷줄 하나\n뒷줄 둘\n')).toMatch(
      new RegExp(`^<p>앞 줄</p>${figure('a', '그림 가')}<p>뒷줄 하나<br>뒷줄 둘</p>$`)
    );
  });

  test('a hard break behind the image only ends its line', async () => {
    const html = await render('![그림 가](/assets/a.png)\\\n다음 줄\n');
    expect(html).toMatch(new RegExp(`^${figure('a', '그림 가')}<p>다음 줄</p>$`));
    expect(html).not.toContain('<br>');
  });

  test('inside a quote the figure and the paragraph stay in the quote', async () => {
    expect(await render('> ![그림 가](/assets/a.png)\n> 다음 줄\n')).toMatch(
      new RegExp(`^<blockquote>${figure('a', '그림 가')}<p>다음 줄</p></blockquote>$`)
    );
  });

  test('inside a callout the image below the title line is a figure', async () => {
    expect(await render('> [!note] 제목\n> ![그림 가](/assets/a.png)\n> 콜아웃의 글\n')).toMatch(
      new RegExp(
        `^<div class="callout callout-note"><div class="callout-title"><span class="callout-title-inner">제목</span></div>${figure('a', '그림 가')}<p>콜아웃의 글</p></div>$`
      )
    );
  });

  test('in a list item with blank lines the figure and the paragraph stay in the item', async () => {
    expect(await render('1. 첫째\n\n   ![그림 가](/assets/a.png)\n   다음 줄\n')).toMatch(
      new RegExp(`^<ol><li><p>첫째</p>${figure('a', '그림 가')}<p>다음 줄</p></li></ol>$`)
    );
  });

  test('a size is read before the figure is made', async () => {
    const html = await render('![그림 가|100](/assets/a.png)\n![그림 나|50](/assets/b.png)\n');
    expect(html).toMatch(
      /^<figure class="image-figure"><img [^>]*alt="그림 가"[^>]*width="100"[^>]*><figcaption>그림 가<\/figcaption><\/figure><figure class="image-figure"><img [^>]*alt="그림 나"[^>]*width="50"[^>]*><figcaption>그림 나<\/figcaption><\/figure>$/
    );
  });

  test('an image without a caption stays in its paragraph', async () => {
    const html = await render('![](/assets/a.png)\n다음 줄\n');
    expect(html).toMatch(/^<p><img [^>]*><br>다음 줄<\/p>$/);
    expect(html).not.toContain('<figure');
  });

  test('an image with other text on its line stays in the paragraph', async () => {
    const html = await render('앞 글 ![그림 가](/assets/a.png)\n다음 줄\n');
    expect(html).toMatch(/^<p>앞 글 <img [^>]*alt="그림 가"[^>]*><br>다음 줄<\/p>$/);
    expect(html).not.toContain('<figure');
  });

  test('a linked image alone on its line stays in the paragraph', async () => {
    const html = await render('[![그림 가](/assets/a.png)](https://example.com)\n다음 줄\n');
    expect(html).not.toContain('<figure');
    expect(html).toMatch(/^<p><a href="https:\/\/example\.com"><img [^>]*><\/a><br>다음 줄<\/p>$/);
  });

  test('a paragraph without such an image is left as it is', async () => {
    expect(await render('첫 줄  \n둘째 줄\n셋째 줄\n')).toBe('<p>첫 줄<br>둘째 줄<br>셋째 줄</p>');
  });
});

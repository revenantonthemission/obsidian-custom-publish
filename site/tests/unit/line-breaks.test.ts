// The owner's decision of 2026-12-26 (docs/authoring/obsidian-syntax.md,
// "소유자가 정한 것" 3): a single line ending in the text of a note is a line
// break on the site, as it is in Obsidian while "Strict line breaks" is off.
//
// The rows a03 and a05 to a09 of the syntax contract hold the same rule for
// whole notes. These tests name the places one by one: where a line ending
// becomes `<br>`, where it must not, and what the step gives for the node it
// is handed.
import { describe, expect, test } from 'vitest';

import { textWithLineBreaks } from '../../src/lib/line-breaks.js';
import { renderMarkdown } from '../../src/lib/render.js';

async function render(markdown: string): Promise<string> {
  return (await renderMarkdown(markdown)).trim();
}

describe('a line ending in text is a line break', () => {
  test('between the lines of a paragraph', async () => {
    expect(await render('줄 하나\n줄 둘\n줄 셋\n')).toBe('<p>줄 하나<br>\n줄 둘<br>\n줄 셋</p>');
  });

  test('the spaces around it go', async () => {
    expect(await render('줄 하나 \n   줄 둘\n')).toBe('<p>줄 하나<br>\n줄 둘</p>');
  });

  test('a note saved with CRLF line endings', async () => {
    expect(await render('줄 하나\r\n줄 둘\r\n')).toBe('<p>줄 하나<br>\n줄 둘</p>');
  });

  test('in a list item, written under the item or at the start of the line', async () => {
    expect(await render('- 항목 하나\n  이어 쓴 줄\n- 항목 둘\n')).toBe(
      '<ul>\n<li>항목 하나<br>\n이어 쓴 줄</li>\n<li>항목 둘</li>\n</ul>'
    );
    expect(await render('- 항목 하나\n이어 쓴 줄\n')).toBe(
      '<ul>\n<li>항목 하나<br>\n이어 쓴 줄</li>\n</ul>'
    );
  });

  test('in a task item', async () => {
    expect(await render('- [ ] 할 일\n  이어 쓴 줄\n')).toMatch(
      /<input type="checkbox" disabled> 할 일<br>\n이어 쓴 줄<\/li>/
    );
  });

  test('in a quote', async () => {
    expect(await render('> 인용 하나\n> 인용 둘\n')).toBe(
      '<blockquote>\n<p>인용 하나<br>\n인용 둘</p>\n</blockquote>'
    );
  });

  test('in the body of a callout, and not between its title and its body', async () => {
    const html = await render('> [!note] 제목\n> 내용 하나\n> 내용 둘\n');
    expect(html).toContain('<span class="callout-title-inner">제목</span></div>');
    expect(html).toContain('<p>내용 하나<br>\n내용 둘</p>');
    expect(html.match(/<br>/g)).toHaveLength(1);
  });

  test('in a footnote', async () => {
    expect(await render('글[^1]\n\n[^1]: 각주 첫 줄\n    각주 둘째 줄\n')).toContain(
      '<p>각주 첫 줄<br>\n각주 둘째 줄 <a '
    );
  });

  test('in a definition', async () => {
    expect(await render('용어\n: 뜻 하나\n  뜻 둘째 줄\n')).toContain(
      '<dd>뜻 하나<br>\n뜻 둘째 줄'
    );
  });

  test('inside emphasis and inside the words of a link', async () => {
    expect(await render('**굵은 글이\n두 줄에** 걸침\n')).toBe(
      '<p><strong>굵은 글이<br>\n두 줄에</strong> 걸침</p>'
    );
    expect(await render('[링크 글이\n두 줄](https://example.com)\n')).toBe(
      '<p><a href="https://example.com">링크 글이<br>\n두 줄</a></p>'
    );
  });

  test('behind and before something that is not text', async () => {
    expect(await render('줄 하나\n**굵게**\n')).toBe('<p>줄 하나<br>\n<strong>굵게</strong></p>');
    expect(await render('<mark>형광</mark>\n다음 줄\n')).toBe(
      '<p><mark>형광</mark><br>\n다음 줄</p>'
    );
    expect(await render('<a href="/posts/t">T</a>\n<a href="/posts/u">U</a>\n')).toBe(
      '<p><a href="/posts/t">T</a><br>\n<a href="/posts/u">U</a></p>'
    );
  });

  test('in a heading written on two lines, whose id stays what it was', async () => {
    expect(await render('제목 하나\n제목 둘\n===\n')).toBe(
      '<h1 id="제목-하나제목-둘">제목 하나<br>\n제목 둘</h1>'
    );
  });

  test('inside an HTML tag written in a line of text', async () => {
    expect(await render('앞 <span>줄 하나\n줄 둘</span> 뒤\n')).toBe(
      '<p>앞 <span>줄 하나<br>\n줄 둘</span> 뒤</p>'
    );
  });
});

describe('what already breaks a line breaks it once', () => {
  test('two spaces at the end of the line, and a backslash', async () => {
    expect(await render('한 줄  \n두 줄\\\n세 줄\n')).toBe('<p>한 줄<br>\n두 줄<br>\n세 줄</p>');
  });

  // Not compared with Obsidian: the tag is a break, and so is the line
  // ending behind it.
  test('a <br> written at the end of a line is a break before the line ending', async () => {
    expect(await render('줄 하나<br>\n줄 둘\n')).toBe('<p>줄 하나<br><br>\n줄 둘</p>');
  });
});

describe('a line ending that is not in text stays what it was', () => {
  test('in a code block', async () => {
    expect(await render('```\n줄 하나\n줄 둘\n```\n')).toBe(
      '<pre><code>줄 하나\n줄 둘\n</code></pre>'
    );
  });

  test('in inline code it is a space', async () => {
    expect(await render('앞 `코드가\n두 줄` 뒤\n')).toBe('<p>앞 <code>코드가 두 줄</code> 뒤</p>');
  });

  test('in a block of HTML', async () => {
    expect(await render('<div>\n줄 하나\n줄 둘\n</div>\n')).toBe('<div>\n줄 하나\n줄 둘\n</div>');
  });

  test('in a block of math, and around it', async () => {
    const html = await render('앞 줄\n$$\na\n+b\n$$\n뒷줄\n');
    expect(html).toContain('class="katex-display"');
    expect(html).not.toContain('<br>');
  });

  test('between blocks', async () => {
    const html = await render('# 제목\n문단\n- 항목\n\n| 가 |\n| --- |\n| 1 |\n');
    expect(html).not.toContain('<br>');
  });

  test('in the alt text of an image', async () => {
    const html = await render('![두 줄\n설명](/assets/a.png) 뒤\n');
    expect(html).not.toContain('<br>');
  });
});

describe('the step itself', () => {
  type Made = { type: string; value?: string; tagName?: string };
  const state = (calls: string[]) => ({
    patch: () => void calls.push('patch'),
    applyData: (_from: never, to: never): never => {
      calls.push('applyData');
      return to;
    },
  });
  const shape = (nodes: Made[]) =>
    nodes.map((node) => (node.type === 'text' ? node.value : `<${node.tagName}>`));

  test('text without a line ending is one text, handed on as the library does', () => {
    const calls: string[] = [];
    const made = textWithLineBreaks(state(calls), { value: '  한 줄  ' });
    expect(shape(made as Made[])).toEqual(['  한 줄  ']);
    expect(calls).toEqual(['patch', 'applyData']);
  });

  test('an empty text stays an empty text', () => {
    expect(shape(textWithLineBreaks(state([]), { value: '' }) as Made[])).toEqual(['']);
  });

  test('every line ending is one break, and an empty line holds no text', () => {
    const made = textWithLineBreaks(state([]), { value: '\n가 \r\n\t나\r\n' });
    expect(shape(made as Made[])).toEqual(['<br>', '\n', '가', '<br>', '\n', '나', '<br>', '\n']);
  });

  test('text that a plugin turns into an element is left whole', () => {
    const calls: string[] = [];
    const made = textWithLineBreaks(state(calls), {
      value: '가 \n 나',
      data: { hName: 'span' },
    });
    expect(shape(made as Made[])).toEqual(['가\n나']);
    expect(calls).toEqual(['patch', 'applyData']);
  });
});

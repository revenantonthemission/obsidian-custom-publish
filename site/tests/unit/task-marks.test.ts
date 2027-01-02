// A task marked with a character other than `x` (src/lib/task-marks.ts):
// `- [?] 글`. Obsidian shows it with a checked box, and so does the site. The
// step reads what the Markdown reader reads for `[x]`, so most of these
// tests say the same thing in two ways: what the other character gives, and
// that `[x]` in its place gives the same.
import { describe, expect, test } from 'vitest';

import { renderMarkdown } from '../../src/lib/render.js';

/** The rendered HTML on one line. */
async function render(markdown: string): Promise<string> {
  return (await renderMarkdown(markdown)).replace(/\n/g, '');
}

const CHECKED = '<input type="checkbox" checked disabled>';

describe('a task marked with another character', () => {
  test('is a checked task', async () => {
    expect(await render('- [?] 물음표\n- [-] 취소한 일\n')).toBe(
      '<ul class="contains-task-list">' +
        `<li class="task-list-item">${CHECKED} 물음표</li>` +
        `<li class="task-list-item">${CHECKED} 취소한 일</li>` +
        '</ul>'
    );
  });

  test.each(['?', '-', '!', '/', '>', '*', '"', 'a', '가', '1', '^', '🔥'])(
    '[%s] gives what [x] gives',
    async (mark) => {
      const written = `- [${mark}] 할 일\n- [ ] 남은 일\n`;
      expect(await render(written)).toBe(await render('- [x] 할 일\n- [ ] 남은 일\n'));
    }
  );

  test('in a numbered list, in a list inside a list, and in a quote', async () => {
    const shapes = [
      (mark: string) => `1. [${mark}] 번호\n`,
      (mark: string) => `- 바깥\n  - [${mark}] 안쪽\n`,
      (mark: string) => `> - [${mark}] 인용 안\n`,
      (mark: string) => `> [!note] 제목\n> - [${mark}] 콜아웃 안\n`,
      (mark: string) => `- [${mark}] 글\n\n  둘째 문단\n\n- [ ] 다음\n`,
    ];
    for (const shape of shapes) {
      const html = await render(shape('?'));
      expect(html).toBe(await render(shape('x')));
      expect(html).toContain(CHECKED);
    }
  });

  test('the text behind the mark is Markdown as before', async () => {
    expect(await render('- [?] **굵게** 와 `코드`\n')).toBe(
      await render('- [x] **굵게** 와 `코드`\n')
    );
    expect(await render('- [?] **굵게**\n')).toBe(await render('- [x] **굵게**\n'));
    expect(await render('- [?]\n  다음 줄\n')).toBe(await render('- [x]\n  다음 줄\n'));
    expect(await render('- [?]\t탭 뒤\n')).toBe(await render('- [x]\t탭 뒤\n'));
  });

  test('the tasks the Markdown reader knows stay what they were', async () => {
    const html = await render('- [ ] 안 한 일\n- [x] 한 일\n- [X] 큰 글자\n');
    expect(html).toContain('<input type="checkbox" disabled> 안 한 일');
    expect(html).toContain(`${CHECKED} 한 일`);
    expect(html).toContain(`${CHECKED} 큰 글자`);
  });
});

describe('what is no task stays text', () => {
  /** Rendered without a box, with the brackets as the note wrote them. */
  async function expectText(markdown: string, text: string): Promise<void> {
    const html = await render(markdown);
    expect(html).not.toContain('<input');
    expect(html).not.toContain('task-list');
    expect(html).toContain(text);
  }

  test('a bracket written with a backslash', async () => {
    await expectText('- \\[?] 글\n', '<li>[?] 글</li>');
    await expectText('- [?\\] 글\n', '<li>[?] 글</li>');
    // The same for `x`: the two are read by one rule.
    await expectText('- \\[x] 글\n', '<li>[x] 글</li>');
  });

  test('a bracket written as a character reference', async () => {
    await expectText('- &#91;?] 글\n', '<li>[?] 글</li>');
  });

  test('a mark with nothing behind it', async () => {
    await expectText('- [?]\n', '<li>[?]</li>');
    await expectText('- [?] \n', '<li>[?]</li>');
  });

  test('a mark with no space behind it', async () => {
    await expectText('- [?]글\n', '<li>[?]글</li>');
  });

  test('more than one character, or none', async () => {
    await expectText('- [??] 글\n', '<li>[??] 글</li>');
    await expectText('- [] 글\n', '<li>[] 글</li>');
    await expectText('- [\u3000] 글\n', '<li>[\u3000] 글</li>');
  });

  test('a mark that is not the first thing in the item', async () => {
    await expectText('- 글 [?] 뒤\n', '<li>글 [?] 뒤</li>');
    await expectText('- 글\n\n  [?] 둘째 문단\n', '[?] 둘째 문단');
  });

  test('a mark outside a list', async () => {
    await expectText('[?] 문단\n', '<p>[?] 문단</p>');
  });

  test('a link, and code', async () => {
    await expectText(
      '- [?](https://example.com) 링크\n',
      '<a href="https://example.com">?</a> 링크'
    );
    await expectText('- `[?] 코드`\n', '<code>[?] 코드</code>');
  });
});

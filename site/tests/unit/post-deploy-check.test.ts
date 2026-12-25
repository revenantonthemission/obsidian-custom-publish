import { describe, expect, it, vi } from 'vitest';
import {
  appendCheckRecords,
  autoRecover,
  checkLegacyRedirect,
  checkStatus,
  formatResults,
  mapFailureToTrigger,
  parseArgs,
  parseFirstPostLink,
  runChecks,
  toCheckRecords,
} from '../../scripts/post-deploy-check.mjs';

type FetchResponse = {
  status: number;
  headers: { get(name: string): string | null };
  text(): Promise<string>;
};

const response = (
  status: number,
  headers: Record<string, string> = {},
  body = ''
): FetchResponse => ({
  status,
  headers: { get: (name: string) => headers[name.toLowerCase()] ?? null },
  text: async () => body,
});

describe('post-deploy-check', () => {
  it('parses the first post link from homepage HTML', () => {
    expect(parseFirstPostLink('<a href="/posts/alpha">A</a><a href="/posts/beta">B</a>')).toBe(
      '/posts/alpha'
    );
    expect(parseFirstPostLink('<p>no links</p>')).toBeNull();
  });

  it('maps H1/H2 to T1 and H3 to T2', () => {
    expect(mapFailureToTrigger('H1')).toEqual({ trigger: 'T1', severity: 'P1' });
    expect(mapFailureToTrigger('H2')).toEqual({ trigger: 'T1', severity: 'P1' });
    expect(mapFailureToTrigger('H3')).toEqual({ trigger: 'T2', severity: 'P2' });
  });

  it('checks a 200 status on the happy path', async () => {
    const fetchImpl = vi.fn().mockResolvedValue(response(200));
    const result = await checkStatus(fetchImpl, 'http://origin/', 200);
    expect(result).toEqual({ ok: true, status: 200, attempts: 1 });
  });

  it('retries a transient failure before succeeding', async () => {
    const fetchImpl = vi
      .fn()
      .mockResolvedValueOnce(response(503))
      .mockResolvedValueOnce(response(200));
    const sleepImpl = vi.fn().mockResolvedValue(undefined);
    const result = await checkStatus(fetchImpl, 'http://origin/', 200, {
      retries: 1,
      retryDelayMs: 1000,
      sleepImpl,
    });
    expect(result).toEqual({ ok: true, status: 200, attempts: 2 });
    expect(sleepImpl).toHaveBeenCalledWith(1000);
  });

  it('accepts a legacy redirect with 301, no-cache and a 200 target', async () => {
    const fetchImpl = vi.fn(async (url) => {
      if (String(url) === 'http://origin/tags') {
        return response(301, { location: '/writing/tags', 'cache-control': 'no-cache' });
      }
      return response(200);
    });
    const result = await checkLegacyRedirect(fetchImpl, 'http://origin', {
      retries: 0,
      retryDelayMs: 0,
    });
    expect(result.ok).toBe(true);
    expect(result.location).toBe('/writing/tags');
  });

  it('rejects a legacy redirect without Cache-Control: no-cache', async () => {
    const fetchImpl = vi.fn().mockResolvedValue(response(301, { location: '/writing/tags' }));
    const result = await checkLegacyRedirect(fetchImpl, 'http://origin', {
      retries: 0,
      retryDelayMs: 0,
    });
    expect(result.ok).toBe(false);
  });

  it('runs H1, H2 and H3 against both origins', async () => {
    const fetchImpl = vi.fn(async (url) => {
      const target = String(url);
      if (target === 'http://local/tags' || target === 'https://public/tags') {
        return response(301, { location: '/writing/tags', 'cache-control': 'no-cache' });
      }
      if (target.endsWith('/')) {
        return response(200, {}, '<a href="/posts/sample">Sample</a>');
      }
      return response(200);
    });
    const results = await runChecks({
      fetchImpl,
      localOrigin: 'http://local',
      publicOrigin: 'https://public',
      retries: 0,
      retryDelayMs: 0,
    });
    expect(results).toHaveLength(6);
    expect(results.every((r) => r.ok)).toBe(true);
    expect(results.filter((r) => r.origin === 'local')).toHaveLength(3);
    expect(results.filter((r) => r.origin === 'public')).toHaveLength(3);
  });

  /** Both origins healthy, except that `failing` decides which calls drop. */
  function siteWith(failing: (url: string, call: number) => boolean) {
    const calls = new Map<string, number>();
    const fetchImpl = vi.fn(async (url) => {
      const target = String(url);
      const call = (calls.get(target) ?? 0) + 1;
      calls.set(target, call);
      if (failing(target, call)) throw new Error('network down');
      if (target.endsWith('/tags') && !target.endsWith('/writing/tags')) {
        return response(301, { location: '/writing/tags', 'cache-control': 'no-cache' });
      }
      return response(200, {}, '<a href="/posts/sample">Sample</a>');
    });
    return { calls, fetchImpl };
  }

  it('rides out a brief outage on the front page and on a post', async () => {
    const { fetchImpl } = siteWith(
      (url, call) =>
        (url === 'https://public/' || url === 'https://public/posts/sample') && call <= 2
    );
    const results = await runChecks({
      fetchImpl,
      localOrigin: 'http://local',
      publicOrigin: 'https://public',
      retries: 2,
      retryDelayMs: 0,
    });
    expect(results.filter((r) => !r.ok)).toEqual([]);
    expect(
      results.filter((r) => r.origin === 'public' && r.check !== 'H3').map((r) => r.attempts)
    ).toEqual([3, 3]);
  });

  it('still fails a lasting outage without retrying every check in turn', async () => {
    const { calls, fetchImpl } = siteWith((url) => url.startsWith('https://public'));
    const results = await runChecks({
      fetchImpl,
      localOrigin: 'http://local',
      publicOrigin: 'https://public',
      retries: 2,
      retryDelayMs: 0,
    });
    expect(results.filter((r) => !r.ok).map((r) => `${r.check}:${r.origin}`)).toEqual([
      'H1:public',
      'H2:public',
      'H3:public',
    ]);
    expect(calls.get('https://public/')).toBe(3);
    expect(calls.get('https://public/posts/sample')).toBe(1);
    expect(calls.get('https://public/tags')).toBe(1);
  });

  it('finds a post on the writing index when the homepage has no post link', async () => {
    const fetchImpl = vi.fn(async (url) => {
      const target = String(url);
      if (target === 'http://local/' || target === 'https://public/') {
        return response(200, {}, '<a href="/writing">Writing</a>');
      }
      if (target === 'http://local/writing/all') {
        return response(200, {}, '<a href="/posts/sample">Sample</a>');
      }
      if (target.endsWith('/tags')) {
        return response(301, { location: '/writing/tags', 'cache-control': 'no-cache' });
      }
      return response(200);
    });
    const results = await runChecks({
      fetchImpl,
      localOrigin: 'http://local',
      publicOrigin: 'https://public',
      retries: 0,
      retryDelayMs: 0,
    });
    const h2 = results.filter((r) => r.check === 'H2');
    expect(h2).toHaveLength(2);
    expect(h2.every((r) => r.ok && r.path === '/posts/sample')).toBe(true);
  });

  it('redeploys with the no-recursion recipe after reverting', () => {
    const calls: Array<[string, string[]]> = [];
    const runImpl = vi.fn((command: string, args: string[]) => {
      calls.push([command, args]);
      return '';
    });
    autoRecover({ runImpl, mergeCommit: 'abc123' });
    expect(calls).toEqual([
      ['git', ['revert', '-m', '1', '--no-edit', 'abc123']],
      ['just', ['deploy-no-check']],
    ]);
  });

  it('formats results with status and retry count', () => {
    const text = formatResults([
      { check: 'H1', origin: 'local', ok: true, status: 200, attempts: 1 },
      {
        check: 'H3',
        origin: 'public',
        ok: false,
        status: 404,
        attempts: 5,
        location: '/writing/tags',
      },
    ]);
    expect(text).toContain('PASS H1 local status=200 attempts=1');
    expect(text).toContain('FAIL H3 public -> /writing/tags status=404 attempts=5');
  });

  it('parses the recursion-guard flag', () => {
    expect(parseArgs(['--no-post-check']).noPostCheck).toBe(true);
    expect(parseArgs([]).noPostCheck).toBe(false);
  });

  it('parses the checks-log path and the opt-out flag', () => {
    expect(parseArgs(['--checks-log', '/tmp/c.jsonl']).checksLog).toBe('/tmp/c.jsonl');
    expect(parseArgs(['--no-checks-log']).checksLog).toBeNull();
    expect(parseArgs([]).checksLog).toMatch(/obsidian-blog\/checks\.jsonl$/);
  });

  it('turns results into one record per check with the slo-config fields', () => {
    const records = toCheckRecords(
      [
        { check: 'H1', origin: 'public', ok: true, status: 200, attempts: 1 },
        { check: 'H2', origin: 'local', path: null, ok: false, status: null, attempts: 0 },
        {
          check: 'H3',
          origin: 'local',
          ok: false,
          status: 404,
          attempts: 5,
          location: '/writing/tags',
        },
      ],
      '2026-12-20T00:00:00.000Z'
    );
    expect(records).toHaveLength(3);
    expect(records[0]).toEqual({
      timestamp: '2026-12-20T00:00:00.000Z',
      target: 'H1:public',
      check: 'H1',
      origin: 'public',
      status: 'pass',
      httpStatus: 200,
      attempts: 1,
      note: '',
    });
    expect(records[1]).toMatchObject({ status: 'fail', path: null, note: '글 링크를 찾지 못함' });
    expect(records[2]).toMatchObject({
      status: 'fail',
      httpStatus: 404,
      location: '/writing/tags',
    });
    expect(new Set(records.map((r) => r.timestamp)).size).toBe(1);
  });

  it('appends JSONL lines after creating the log directory', () => {
    const appendImpl = vi.fn();
    const mkdirImpl = vi.fn();
    const written = appendCheckRecords(
      '/logs/obsidian-blog/checks.jsonl',
      [{ target: 'H1:local' }, { target: 'H1:public' }],
      { appendImpl, mkdirImpl }
    );
    expect(written).toBe(true);
    expect(mkdirImpl).toHaveBeenCalledWith('/logs/obsidian-blog', { recursive: true });
    expect(appendImpl).toHaveBeenCalledWith(
      '/logs/obsidian-blog/checks.jsonl',
      '{"target":"H1:local"}\n{"target":"H1:public"}\n'
    );
  });

  it('skips the write when logging is turned off or there is nothing to write', () => {
    const appendImpl = vi.fn();
    expect(appendCheckRecords(null, [{ target: 'H1:local' }], { appendImpl })).toBe(false);
    expect(appendCheckRecords('/x.jsonl', [], { appendImpl })).toBe(false);
    expect(appendImpl).not.toHaveBeenCalled();
  });
});

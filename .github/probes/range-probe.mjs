// Throwaway probe (experiment branch only): does each browser engine play and
// seek a video from a server that answers Range requests with 206, and from one
// that ignores Range and returns the whole file with 200? The server paces its
// output so that a large file does not arrive at once. Run from site/ so that
// '@playwright/test' resolves. Real Safari is driven through safaridriver.
import http from 'node:http';
import { open } from 'node:fs/promises';
import { statSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { setTimeout as sleep } from 'node:timers/promises';
import { chromium, firefox, webkit } from '@playwright/test';

const file = process.argv[2];
const size = statSync(file).size;
const CHUNK = 64 * 1024;
const PACE_MS = Number(process.env.PACE_MS ?? 64); // 64 KiB per 64 ms is about 1 MB/s
const seen = [];

async function sendPaced(res, start, end) {
  const handle = await open(file, 'r');
  let closed = false;
  res.on('close', () => { closed = true; });
  try {
    let position = start;
    while (position <= end && !closed) {
      const length = Math.min(CHUNK, end - position + 1);
      const buffer = Buffer.alloc(length);
      const { bytesRead } = await handle.read(buffer, 0, length, position);
      if (!bytesRead) break;
      res.write(buffer.subarray(0, bytesRead));
      position += bytesRead;
      if (PACE_MS) await sleep(PACE_MS);
    }
  } finally {
    await handle.close();
    res.end();
  }
}

const server = http.createServer((req, res) => {
  const url = new URL(req.url, 'http://127.0.0.1');
  if (url.pathname === '/page') {
    const src = url.searchParams.get('src');
    res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
    res.end(`<!doctype html><video id="v" muted playsinline preload="auto" src="${src}"></video>`);
    return;
  }
  const mode = url.pathname.split('/')[1];
  const tag = url.searchParams.get('t');
  const range = req.headers.range ?? null;
  const match = range ? /^bytes=(\d+)-(\d*)$/.exec(range) : null;
  if (mode === 'range' && match) {
    const start = Number(match[1]);
    const end = match[2] === '' ? size - 1 : Math.min(Number(match[2]), size - 1);
    seen.push({ tag, range, status: 206 });
    res.writeHead(206, {
      'content-type': 'video/mp4',
      'accept-ranges': 'bytes',
      'content-range': `bytes ${start}-${end}/${size}`,
      'content-length': end - start + 1,
    });
    sendPaced(res, start, end);
    return;
  }
  seen.push({ tag, range, status: 200 });
  const headers = { 'content-type': 'video/mp4', 'content-length': size };
  if (mode === 'range') headers['accept-ranges'] = 'bytes';
  res.writeHead(200, headers);
  sendPaced(res, 0, size - 1);
});

await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
const base = `http://127.0.0.1:${server.address().port}`;

// Runs in the page. Plays for 4 s, then seeks to 80 % and waits 6 s.
const measureSource = `
  const v = document.getElementById('v');
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  let playError = null;
  try {
    await Promise.race([v.play(), wait(10000).then(() => Promise.reject(new Error('play() did not settle in 10 s')))]);
  } catch (error) {
    playError = String(error);
  }
  await wait(4000);
  const played = v.currentTime;
  let seekTarget = null;
  if (Number.isFinite(v.duration) && v.duration > 0) {
    seekTarget = Math.floor(v.duration * 0.8);
    try { v.currentTime = seekTarget; } catch (error) { playError = (playError || '') + ' seek: ' + String(error); }
    await wait(6000);
  }
  const bufferedEnd = v.buffered.length ? v.buffered.end(v.buffered.length - 1) : 0;
  return {
    playError,
    mediaError: v.error ? v.error.code : null,
    readyState: v.readyState,
    duration: v.duration,
    playedSeconds: Number(played.toFixed(2)),
    seekTarget,
    timeAfterSeek: Number(v.currentTime.toFixed(2)),
    stillSeeking: v.seeking,
    bufferedEnd: Number(bufferedEnd.toFixed(2)),
  };
`;

async function withPlaywright(engine, pageUrl) {
  const browser = await engine.launch();
  try {
    const page = await browser.newPage();
    await page.goto(pageUrl);
    return await page.evaluate(`(async () => { ${measureSource} })()`);
  } finally {
    await browser.close();
  }
}

async function withSafari(pageUrl) {
  const port = 4723;
  const driver = spawn('safaridriver', ['-p', String(port)], { stdio: 'ignore' });
  const call = async (method, path, body) => {
    const response = await fetch(`http://127.0.0.1:${port}${path}`, {
      method,
      headers: { 'content-type': 'application/json' },
      body: body ? JSON.stringify(body) : undefined,
    });
    return response.json();
  };
  let sessionId = null;
  try {
    await sleep(2000);
    const created = await call('POST', '/session', {
      capabilities: { alwaysMatch: { browserName: 'safari', timeouts: { script: 60000 } } },
    });
    sessionId = created.value?.sessionId;
    if (!sessionId) return { probeError: `no Safari session: ${JSON.stringify(created.value).slice(0, 300)}` };
    const version = created.value.capabilities?.browserVersion;
    await call('POST', `/session/${sessionId}/url`, { url: pageUrl });
    const executed = await call('POST', `/session/${sessionId}/execute/async`, {
      script: `const done = arguments[arguments.length - 1]; (async () => { ${measureSource} })().then(done, (error) => done({ probeError: String(error) }));`,
      args: [],
    });
    return { safariVersion: version, ...(executed.value ?? { probeError: 'no value' }) };
  } finally {
    if (sessionId) await call('DELETE', `/session/${sessionId}`).catch(() => {});
    driver.kill();
    await sleep(500);
  }
}

const engines = [
  ['safari', (url) => withSafari(url)],
  ['webkit', (url) => withPlaywright(webkit, url)],
  ['chromium', (url) => withPlaywright(chromium, url)],
  ['firefox', (url) => withPlaywright(firefox, url)],
];
const results = [];
for (const [name, run] of engines) {
  for (const mode of ['range', 'norange']) {
    const tag = `${name}-${mode}`;
    const src = `${base}/${mode}/video.mp4?t=${tag}`;
    let outcome;
    try {
      outcome = await run(`${base}/page?src=${encodeURIComponent(src)}`);
    } catch (error) {
      outcome = { probeError: String(error).slice(0, 300) };
    }
    const requests = seen.filter((entry) => entry.tag === tag).map((entry) => `${entry.range ?? 'no Range'} -> ${entry.status}`);
    results.push({ engine: name, server: mode, ...outcome, requestCount: requests.length, requests: requests.slice(0, 8) });
  }
}

server.close();
server.closeAllConnections?.();
console.log(`RANGE-PROBE-RESULT ${JSON.stringify({ fileBytes: size, paceMs: PACE_MS, results })}`);
process.exit(0);

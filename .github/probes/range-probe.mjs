// Throwaway probe (experiment branch only): does each browser engine play a
// video from a server that answers Range requests with 206, and from one that
// ignores Range and returns the whole file with 200? Run from site/ so that
// '@playwright/test' resolves.
import http from 'node:http';
import { createReadStream, statSync } from 'node:fs';
import { chromium, firefox, webkit } from '@playwright/test';

const file = process.argv[2];
const size = statSync(file).size;
const seen = [];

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
    seen.push({ tag, mode, range, status: 206 });
    res.writeHead(206, {
      'content-type': 'video/mp4',
      'accept-ranges': 'bytes',
      'content-range': `bytes ${start}-${end}/${size}`,
      'content-length': end - start + 1,
    });
    createReadStream(file, { start, end }).pipe(res);
    return;
  }
  seen.push({ tag, mode, range, status: 200 });
  const headers = { 'content-type': 'video/mp4', 'content-length': size };
  if (mode === 'range') headers['accept-ranges'] = 'bytes';
  res.writeHead(200, headers);
  createReadStream(file).pipe(res);
});

await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
const base = `http://127.0.0.1:${server.address().port}`;
const results = [];

for (const [name, engine] of [['webkit', webkit], ['chromium', chromium], ['firefox', firefox]]) {
  for (const mode of ['range', 'norange']) {
    const tag = `${name}-${mode}`;
    let outcome;
    const browser = await engine.launch();
    try {
      const page = await browser.newPage();
      const src = `${base}/${mode}/video.mp4?t=${tag}`;
      await page.goto(`${base}/page?src=${encodeURIComponent(src)}`);
      outcome = await page.evaluate(async () => {
        const v = document.getElementById('v');
        const wait = (ms) => new Promise((r) => setTimeout(r, ms));
        let playError = null;
        try {
          await Promise.race([v.play(), wait(8000).then(() => Promise.reject(new Error('play() did not settle in 8 s')))]);
        } catch (error) {
          playError = String(error);
        }
        await wait(3000);
        const played = v.currentTime;
        let seekTarget = null;
        if (Number.isFinite(v.duration) && v.duration > 0) {
          seekTarget = Math.floor(v.duration * 0.8);
          v.currentTime = seekTarget;
          await wait(3000);
        }
        return {
          playError,
          mediaError: v.error ? v.error.code : null,
          readyState: v.readyState,
          duration: v.duration,
          playedSeconds: Number(played.toFixed(2)),
          seekTarget,
          timeAfterSeek: Number(v.currentTime.toFixed(2)),
        };
      });
    } catch (error) {
      outcome = { probeError: String(error) };
    } finally {
      await browser.close();
    }
    const requests = seen.filter((entry) => entry.tag === tag).map((entry) => `${entry.range ?? 'no Range'} -> ${entry.status}`);
    results.push({ engine: name, server: mode, ...outcome, requests: requests.slice(0, 12), requestCount: requests.length });
  }
}

server.close();
console.log(JSON.stringify({ fileBytes: size, results }, null, 1));

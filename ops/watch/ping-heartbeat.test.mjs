// Run with: node --test ops/watch/ping-heartbeat.test.mjs
//
// The script is run for real with a stand-in `curl` first on PATH. The
// stand-in records its arguments and exits with the status the test asks for,
// so nothing leaves the machine.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';

const SCRIPT = join(dirname(fileURLToPath(import.meta.url)), 'ping-heartbeat.sh');
const SECRET = 'https://heartbeat.example/ping/0f0f0f0f-aaaa-4bbb-8ccc-121212121212';

const created = [];
after(() => {
  for (const dir of created) rmSync(dir, { recursive: true, force: true });
});

function sandbox({ curlExit = 0 } = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'heartbeat-'));
  created.push(dir);
  const bin = join(dir, 'bin');
  const log = join(dir, 'curl-args.log');
  spawnSync('mkdir', ['-p', bin]);
  const curl = join(bin, 'curl');
  writeFileSync(
    curl,
    `#!/usr/bin/env bash\nprintf '%s\\n' "$@" > "${log}"\necho "curl: would have printed $*" >&2\nexit ${curlExit}\n`
  );
  chmodSync(curl, 0o755);
  return { dir, bin, log };
}

function run(args, { env = {}, box = sandbox() } = {}) {
  const result = spawnSync('bash', [SCRIPT, ...args], {
    encoding: 'utf8',
    env: { PATH: `${box.bin}:${process.env.PATH}`, HOME: box.dir, ...env },
  });
  const curlArgs = existsSync(box.log) ? readFileSync(box.log, 'utf8').trim().split('\n') : null;
  return { ...result, curlArgs, box };
}

test('does nothing, and succeeds, when no address is configured', () => {
  const result = run(['ok']);
  assert.equal(result.status, 0);
  assert.equal(result.stdout, 'heartbeat: not configured, skipped\n');
  assert.equal(result.curlArgs, null);
});

test('requests the address for ok and <address>/fail for fail', () => {
  const ok = run(['ok'], { env: { HEARTBEAT_URL: SECRET } });
  assert.equal(ok.status, 0);
  assert.equal(ok.stdout, 'heartbeat: sent (ok)\n');
  assert.deepEqual(ok.curlArgs, ['-fs', '-m', '10', '--retry', '3', '-o', '/dev/null', '--', SECRET]);

  const fail = run(['fail'], { env: { HEARTBEAT_URL: `${SECRET}/` } });
  assert.equal(fail.stdout, 'heartbeat: sent (fail)\n');
  assert.equal(fail.curlArgs.at(-1), `${SECRET}/fail`);
});

test('reads the address from the first line of a file', () => {
  const box = sandbox();
  const file = join(box.dir, 'publish-heartbeat.url');
  writeFileSync(file, `  ${SECRET}\r\nsecond line is ignored\n`);
  const result = run(['ok'], { env: { HEARTBEAT_URL_FILE: file }, box });
  assert.equal(result.stdout, 'heartbeat: sent (ok)\n');
  assert.equal(result.curlArgs.at(-1), SECRET);

  const missing = run(['ok'], { env: { HEARTBEAT_URL_FILE: join(box.dir, 'absent.url') } });
  assert.equal(missing.stdout, 'heartbeat: not configured, skipped\n');
});

test('never prints the address, whatever happens', () => {
  const outcomes = [
    run(['ok'], { env: { HEARTBEAT_URL: SECRET } }),
    run(['fail'], { env: { HEARTBEAT_URL: SECRET } }),
    run(['ok'], { env: { HEARTBEAT_URL: SECRET }, box: sandbox({ curlExit: 22 }) }),
    run(['ok'], { env: { HEARTBEAT_URL: SECRET.replace('https://', 'http://') } }),
    run(['ok'], { env: { HEARTBEAT_URL: `${SECRET} extra` } }),
  ];
  for (const { stdout, stderr } of outcomes) {
    assert.doesNotMatch(stdout + stderr, /heartbeat\.example|0f0f0f0f/);
  }
});

test('an unreachable service is reported but never fails the caller', () => {
  const result = run(['ok'], { env: { HEARTBEAT_URL: SECRET }, box: sandbox({ curlExit: 28 }) });
  assert.equal(result.status, 0);
  assert.equal(result.stdout, '');
  assert.equal(result.stderr, 'heartbeat: could not be delivered (ok)\n');
});

test('refuses an address that is not https, without calling curl', () => {
  const plain = run(['ok'], { env: { HEARTBEAT_URL: 'http://heartbeat.example/ping/x' } });
  assert.equal(plain.status, 0);
  assert.equal(plain.stderr, 'heartbeat: the configured address is not https, skipped\n');
  assert.equal(plain.curlArgs, null);

  const option = run(['ok'], { env: { HEARTBEAT_URL: '--config /etc/passwd' } });
  assert.equal(option.status, 0);
  assert.equal(option.curlArgs, null);

  const spaced = run(['ok'], { env: { HEARTBEAT_URL: 'https://heartbeat.example/a b' } });
  assert.equal(spaced.stderr, 'heartbeat: the configured address is malformed, skipped\n');
  assert.equal(spaced.curlArgs, null);
});

test('exits 2 on a usage error', () => {
  for (const args of [[], ['maybe'], ['ok', 'fail']]) {
    const result = run(args, { env: { HEARTBEAT_URL: SECRET } });
    assert.equal(result.status, 2, JSON.stringify(args));
    assert.equal(result.stderr, 'usage: ping-heartbeat.sh <ok|fail>\n');
    assert.equal(result.curlArgs, null);
  }
});

// Synthetic adapter contract only: never load supplier code or a supplier runtime.
// Run with an explicit Node executable, BOOTSTRAP_PATH, and a nonexistent TESTROOT.
'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

assert.equal(process.argv.length, 4, 'expected BOOTSTRAP_PATH and TESTROOT');
const [bootstrapPath, testRoot] = process.argv.slice(2);
assert.ok(path.isAbsolute(bootstrapPath), 'BOOTSTRAP_PATH must be absolute');
assert.ok(path.isAbsolute(testRoot), 'TESTROOT must be absolute');
assert.ok(!fs.lstatSync(bootstrapPath).isSymbolicLink(), 'bootstrap must be a regular file');
assert.ok(fs.lstatSync(bootstrapPath).isFile(), 'bootstrap must be a regular file');
const bootstrap = fs.readFileSync(bootstrapPath);
// Exclusive creation: never reuse, empty, or remove a caller's existing directory.
fs.mkdirSync(testRoot);
const ownedRoot = fs.realpathSync(testRoot);
const secret = 'QWEN_SYNTHETIC_SECRET_EXCEPTION_819d';
const shellSentinel = 'QWEN_SYNTHETIC_SHELL_EXECUTED_819d';
const literalArgs = [
  'two words', '', '"quoted"', "'single quoted'", '& echo SHELL',
  '| echo PIPE', '; echo SEMICOLON', '$(echo SUBSTITUTION)', '`echo BACKTICKS`',
  '%COMSPEC%', '!VARIABLE!', '^caret', '<input', '>output',
  'back\\slash\\', 'Unicode: привет 世界', '--version',
];
const diagnostic = 'Qwen standalone entry could not be loaded.\n';

try {
  assert.equal(ownedRoot, testRoot, 'TESTROOT must be canonical');
  const guardPath = path.join(testRoot, 'no-child-process.cjs');
  const attempts = path.join(testRoot, 'child-process-attempt');
  const shimMarker = path.join(testRoot, 'shim-executed');
  // Observe both CommonJS and ESM child-process APIs before the adapter runs.
  fs.writeFileSync(guardPath, `
'use strict';
const fs = require('node:fs');
const cp = require('node:child_process');
const forbidden = () => {
  fs.writeFileSync(${JSON.stringify(attempts)}, 'attempted');
  throw new Error(${JSON.stringify(shellSentinel)});
};
for (const name of ['spawn', 'spawnSync', 'exec', 'execSync', 'execFile', 'execFileSync', 'fork']) {
  cp[name] = forbidden;
}
require('node:module').syncBuiltinESMExports();
`);

  function fixture(name) {
    const root = path.join(testRoot, name);
    fs.mkdirSync(root);
    fs.mkdirSync(path.join(root, 'bin'));
    fs.mkdirSync(path.join(root, 'lib'));
    const adapter = path.join(root, 'vibe-qwen-standalone.cjs');
    const shim = path.join(root, 'bin', 'qwen.cmd');
    const entry = path.join(root, 'lib', 'cli-entry.js');
    fs.writeFileSync(adapter, bootstrap);
    // Valid batch poison, never invoked; the entry below is entirely authored data.
    fs.writeFileSync(shim, `@echo off\r\necho ${shellSentinel}>"${shimMarker}"\r\nexit /b 91\r\n`);
    fs.writeFileSync(entry, `
'use strict';
if (process.argv.includes('--throw-secret')) throw new Error(${JSON.stringify(secret)});
process.stdout.write(JSON.stringify({
  argv: process.argv,
  launcher: process.env.QWEN_CODE_LAUNCHER_PATH,
}) + '\\n');
process.exitCode = 7;
`);
    return { root, adapter, shim, entry };
  }

  function run(item, args = literalArgs) {
    // No inherited host environment, automatic path discovery, or shell dispatch.
    const result = spawnSync(process.execPath, ['--require', guardPath, item.adapter, ...args], {
      cwd: item.root,
      env: {},
      encoding: 'utf8',
      timeout: 10_000,
      maxBuffer: 64 * 1024,
    });
    assert.ifError(result.error);
    assert.equal(result.signal, null);
    assert.ok(!fs.existsSync(attempts), 'adapter attempted child/shell execution');
    assert.ok(!fs.existsSync(shimMarker), 'batch shim was executed');
    for (const sentinel of [secret, shellSentinel]) {
      assert.ok(!result.stdout.includes(sentinel), 'sentinel leaked on stdout');
      assert.ok(!result.stderr.includes(sentinel), 'sentinel leaked on stderr');
    }
    return result;
  }

  function rejected(item, args) {
    const result = run(item, args);
    assert.equal(result.status, 1);
    assert.equal(result.stdout, '');
    assert.equal(result.stderr, diagnostic);
  }

  const normal = fixture('literal argv payload');
  const result = run(normal);
  assert.equal(result.status, 7, 'entry exit code must survive the adapter');
  assert.equal(result.stderr, '');
  assert.deepEqual(JSON.parse(result.stdout), {
    argv: [process.execPath, normal.entry, ...literalArgs],
    launcher: normal.shim,
  });
  rejected(normal, ['--throw-secret']);

  const missing = fixture('missing-entry');
  fs.unlinkSync(missing.entry);
  rejected(missing);

  const missingShim = fixture('missing-shim');
  fs.unlinkSync(missingShim.shim);
  rejected(missingShim);

  const linkedEntry = fixture('symlink-entry');
  fs.renameSync(linkedEntry.entry, path.join(linkedEntry.root, 'authored-entry.js'));
  fs.symlinkSync('../authored-entry.js', linkedEntry.entry, 'file');
  rejected(linkedEntry);

  const linkedShim = fixture('symlink-shim');
  fs.renameSync(linkedShim.shim, path.join(linkedShim.root, 'authored-shim.cmd'));
  fs.symlinkSync('../authored-shim.cmd', linkedShim.shim, 'file');
  rejected(linkedShim);

  const linkedDirectory = fixture('symlink-lib-directory');
  fs.renameSync(path.join(linkedDirectory.root, 'lib'), path.join(linkedDirectory.root, 'authored-lib'));
  fs.symlinkSync('authored-lib', path.join(linkedDirectory.root, 'lib'), 'dir');
  rejected(linkedDirectory);

  // A missing packaged Node runtime must fail directly, not fall back to a shell.
  const missingNode = spawnSync(path.join(normal.root, 'node', 'node.exe'), [normal.adapter], {
    cwd: normal.root,
    env: {},
    encoding: 'utf8',
    timeout: 10_000,
    maxBuffer: 64 * 1024,
  });
  assert.equal(missingNode.error && missingNode.error.code, 'ENOENT');
  assert.equal(missingNode.status, null);
  assert.ok(!fs.existsSync(shimMarker));
  assert.ok(!fs.existsSync(attempts));
  process.stdout.write('Qwen synthetic no-shell contract passed.\n');
} finally {
  // Only this exclusively created synthetic root is eligible for cleanup.
  const stat = fs.lstatSync(testRoot);
  assert.ok(stat.isDirectory() && !stat.isSymbolicLink(), 'owned test root changed');
  assert.equal(fs.realpathSync(testRoot), ownedRoot, 'owned test root changed');
  fs.rmSync(testRoot, { recursive: true });
}

'use strict';
/*
 * The web server of the browser suite: `npx playwright test` runs this script.
 *
 * It builds the Rust engine with the `test-fixtures` Cargo feature and starts it with
 * DISTILL_TEST_FIXTURES=1, so the engine uses the semantic fixture provider, fails
 * caption retrieval without a network request and keeps credentials in memory. The
 * engine builds the fixture library itself (`--seed-test-library`, see
 * engine/src/test_seed.rs). Everything lives in one temporary folder; the owner's
 * library and Credential Manager are never touched.
 *
 * Three specs (figures, layouts, reader-grammars) open standalone pages instead of the
 * app. Before the engine serves, a one-shot engine run writes them into `.feasibility/`
 * (git-ignored) with the Rust renderer (`--write-test-pages`, engine/src/test_pages.rs).
 *
 * Playwright stops a web server on Windows with `taskkill /T /F`, so this process cannot
 * clean up after itself. A detached janitor, outside the killed process tree, waits for
 * this server and the engine to end and then removes the temporary folder.
 */
const {spawn, spawnSync} = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const ROOT = path.resolve(__dirname, '..');
const ENGINE = path.join(ROOT, 'engine');
const LIBRARY_JSON = path.join(__dirname, 'fixtures', 'browser-library.json');
const SPEC_PAGES_JSON = path.join(__dirname, 'fixtures', 'spec-pages.json');
// The specs read the standalone pages from here, relative to the repository root.
const SPEC_PAGES_OUT = path.join(ROOT, '.feasibility');
const PREFIX = 'distill-browser-';
// A separate target folder keeps the feature build apart from release builds.
const TARGET = path.join(path.resolve(process.env.CARGO_TARGET_DIR || path.join(ENGINE, 'target')), 'test-fixtures');
const EXECUTABLE = process.platform === 'win32' ? 'distill-engine.exe' : 'distill-engine';

function buildEngine() {
  const args = ['build', '--quiet', '--features', 'test-fixtures', '--target-dir', TARGET];
  const result = spawnSync('cargo', args, {cwd: ENGINE, stdio: ['ignore', 'inherit', 'inherit']});
  if (result.error || result.status !== 0) {
    throw new Error(`cargo build failed (${result.error ? result.error.message : `exit ${result.status}`})`);
  }
  return path.join(TARGET, 'debug', EXECUTABLE);
}

/*
 * Settings shows the yt-dlp version, and the suite has no network. This launcher answers
 * `--version` and fails every other call at once, so a job never waits for YouTube.
 * It lives in the temporary folder: an update from the app can replace nothing real.
 */
function writeYtdlpStub(workspace) {
  const folder = path.join(workspace, 'tools');
  fs.mkdirSync(folder);
  const launcher = path.join(folder, 'yt-dlp.cmd');
  const lines = [
    '@echo off',
    'if "%~1"=="--version" goto version',
    'echo yt-dlp is not installed in the browser tests. No network request is made. 1>&2',
    'exit /b 1',
    ':version',
    'echo 2000.01.01',
    'exit /b 0',
  ];
  fs.writeFileSync(launcher, lines.join('\r\n') + '\r\n');
  return launcher;
}

/*
 * Stand-ins for the two subscription tools (Claude Code and Codex), so that Settings can offer them for
 * pictures on a machine that has neither. Each one only fails at once. The folder is added at the END of
 * PATH: where the real tools exist they come first, and no test starts any of them (the picture calls of
 * the suite are answered by the test engine itself, `POST /api/_test/screen-read-job`).
 */
function writeCliStubs(workspace) {
  const folder = path.join(workspace, 'cli-stubs');
  const codexScript = path.join(folder, 'node_modules', '@openai', 'codex', 'bin');
  fs.mkdirSync(codexScript, {recursive: true});
  fs.writeFileSync(path.join(codexScript, 'codex.js'), "process.stderr.write('The Codex stand-in of the browser tests does nothing.\\n');\nprocess.exit(1);\n");
  const launcher = text => ['@echo off', `echo ${text} 1>&2`, 'exit /b 1'].join('\r\n') + '\r\n';
  fs.writeFileSync(path.join(folder, 'codex.cmd'), launcher('The Codex stand-in of the browser tests does nothing.'));
  fs.writeFileSync(path.join(folder, 'claude.cmd'), launcher('The Claude Code stand-in of the browser tests does nothing.'));
  // The picture path never runs a .cmd launcher itself: like the real npm install it needs the script behind it
  // (the engine then runs `node cli.js`). This one only fails at once, as the launcher does.
  const claudeScript = path.join(folder, 'node_modules', '@anthropic-ai', 'claude-code');
  fs.mkdirSync(claudeScript, {recursive: true});
  fs.writeFileSync(path.join(claudeScript, 'cli.js'), "process.stderr.write('The Claude Code stand-in of the browser tests does nothing.\\n');\nprocess.exit(1);\n");
  return folder;
}

function engineEnvironment(workspace) {
  const env = {
    ...process.env,
    DISTILL_DATA_DIR: path.join(workspace, 'library'),
    DISTILL_CONFIG_DIR: path.join(workspace, 'config'),
    DISTILL_WORKER: '1',
    DISTILL_TEST_FIXTURES: '1',
    // The illustration tool of the editor: a stand-in for Claude Code that draws by code (change ai-illustrations, I3).
    // The engine takes it in place of the real tool only in this build, and only with DISTILL_TEST_FIXTURES=1.
    DISTILL_TEST_CLAUDE_TOOL: path.join(__dirname, 'fixtures', 'fake-claude.js'),
  };
  // The keys of the voice services that this computer has: the suite sets up its own, and must give the same result with
  // and without them (change summary-video, AC-V36). Windows does not tell capital letters apart in these names.
  const voiceKeys = ['GEMINI_VOICE_API_KEY', 'GEMINI_API_KEY', 'SONIOX_API_KEY'];
  for (const name of Object.keys(env)) if (voiceKeys.includes(name.toUpperCase())) delete env[name];
  // An engine built with `test-fixtures` refuses to start unless both folders exist (engine/src/test_guard.rs),
  // so that it can never fall back to the owner's library. They are made here, inside the temporary folder.
  fs.mkdirSync(env.DISTILL_DATA_DIR, {recursive: true});
  fs.mkdirSync(env.DISTILL_CONFIG_DIR, {recursive: true});
  // A yt-dlp named by the caller wins; otherwise the engine gets the offline stub.
  if (!env.DISTILL_YTDLP) env.DISTILL_YTDLP = writeYtdlpStub(workspace);
  const pathKey = Object.keys(env).find(key => key.toLowerCase() === 'path') || 'PATH';
  env[pathKey] = [env[pathKey], writeCliStubs(workspace)].filter(Boolean).join(path.delimiter);
  return env;
}

/*
 * The janitor starts through a short-lived middle process, so it has no living parent
 * inside the tree that Playwright kills.
 */
function startJanitor(workspace, pids) {
  const args = [__filename, '--spawn-janitor', workspace, ...pids.map(String)];
  spawnSync(process.execPath, args, {stdio: 'ignore', windowsHide: true});
}

function spawnJanitor(args) {
  const janitorArgs = [__filename, '--janitor', ...args];
  spawn(process.execPath, janitorArgs, {detached: true, stdio: 'ignore', windowsHide: true}).unref();
}

function isRunning(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error.code === 'EPERM';
  }
}

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

async function janitor([workspace, ...pids]) {
  for (const pid of pids) {
    while (isRunning(Number(pid))) await sleep(500);
  }
  // Never delete anything that this script did not create.
  if (!path.isAbsolute(workspace) || !path.basename(workspace).startsWith(PREFIX)) return;
  for (let attempt = 0; attempt < 60; attempt++) {
    try {
      fs.rmSync(workspace, {recursive: true, force: true});
    } catch (error) {
      // A file may stay locked for a moment after its process ends; try again.
    }
    if (!fs.existsSync(workspace)) return;
    await sleep(1000);
  }
}

function writeSpecPages(executable, env) {
  const args = ['--write-test-pages', SPEC_PAGES_JSON, SPEC_PAGES_OUT];
  const result = spawnSync(executable, args, {cwd: ROOT, env, stdio: ['ignore', 'inherit', 'inherit'], windowsHide: true});
  if (result.error || result.status !== 0) {
    throw new Error(`writing the spec pages failed (${result.error ? result.error.message : `exit ${result.status}`})`);
  }
}

function startEngine(executable, env, port) {
  const args = ['--ui', path.join(ROOT, 'ui'), '--port', port, '--seed-test-library', LIBRARY_JSON];
  return spawn(executable, args, {cwd: ROOT, env, stdio: ['ignore', 'inherit', 'inherit'], windowsHide: true});
}

function main() {
  const port = process.env.DISTILL_TEST_PORT || '8766';
  const workspace = fs.mkdtempSync(path.join(os.tmpdir(), PREFIX));
  let engine;
  try {
    const executable = buildEngine();
    const env = engineEnvironment(workspace);
    writeSpecPages(executable, env);
    engine = startEngine(executable, env, port);
  } catch (error) {
    console.error(error.message);
    fs.rmSync(workspace, {recursive: true, force: true});
    process.exit(1);
  }
  startJanitor(workspace, [process.pid, engine.pid]);
  // When the engine ends, so does this server: Playwright then reports it at once.
  engine.on('error', error => {
    console.error(`the engine did not start: ${error.message}`);
    process.exit(1);
  });
  engine.on('exit', code => process.exit(code === null ? 1 : code));
  for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => engine.kill());
}

const [command, ...rest] = process.argv.slice(2);
if (command === '--spawn-janitor') spawnJanitor(rest);
else if (command === '--janitor') janitor(rest);
else if (require.main === module) main();

// A test that needs an engine of its own (a second start of the app) uses the same build and the same safe surroundings.
module.exports = {ROOT, PREFIX, builtEngine: () => path.join(TARGET, 'debug', EXECUTABLE), engineEnvironment};

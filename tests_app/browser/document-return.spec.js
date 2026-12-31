// Change paper-profile (T4, finding F9): the last stop of a document stays with the piece in the library. The app gets a new port at
// each start, so nothing that a browser keeps for an address is there after a restart. This test starts an engine of its own, twice.
const {test, expect} = require('@playwright/test');
const {spawn} = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {ROOT, PREFIX, builtEngine, engineEnvironment} = require('../browser-server');
const {long, makePiece, watch} = require('./document-tools');

const PAPER = ['# Heat in beans', '## 1. Introduction', long('A dry bean', 14), '## 2. Methods', long('A weighed bean', 14), '## 3. Results', long('A warm bean', 24), '## 4. Conclusions', 'A bean loses water in a warm drum.'].join('\n\n');
let folder, engine;

/** Starts the engine as the desktop app does: with no port, and with an open stdin that ends it when it closes. */
function start(env) {
  engine = spawn(builtEngine(), ['--ui', path.join(ROOT, 'ui'), '--exit-on-stdin-close'], {cwd: ROOT, env, stdio: ['pipe', 'pipe', 'ignore'], windowsHide: true});
  return new Promise((done, fail) => {
    let said = '';
    engine.stdout.on('data', part => { said += part; const port = said.match(/READY (\d+)/); if (port) done(`http://127.0.0.1:${port[1]}`); });
    engine.on('exit', code => fail(new Error(`the engine ended: ${code}`)));
  });
}
async function stop() {
  if (!engine || engine.exitCode !== null) return;
  const ended = new Promise(done => engine.on('exit', done));
  engine.stdin.end();
  await ended;
}
test.beforeEach(() => { folder = fs.mkdtempSync(path.join(os.tmpdir(), PREFIX)); });
test.afterEach(async () => { await stop(); fs.rmSync(folder, {recursive: true, force: true, maxRetries: 20, retryDelay: 200}); });

const openPiece = async (page, id) => { await page.evaluate(id => openPage(id), id); await expect(page.frameLocator('#reader-frame').locator('.route-stop').first()).toHaveClass(/here/); };
const saves = page => { const list = []; page.on('request', request => { if (request.method() === 'PUT' && request.url().endsWith('/last-stop')) list.push({at: Date.now(), body: request.postDataJSON()}); }); return list; };

test('after a restart of the app on another port the piece offers its last stop', async ({browser}) => {
  test.setTimeout(120000);
  const env = engineEnvironment(folder), context = await browser.newContext({viewport: {width: 1700, height: 900}});
  const first = await start(env);
  let page = await context.newPage(), frame = page.frameLocator('#reader-frame');
  const errors = watch(page), sent = saves(page), piece = file => fs.readFileSync(path.join(env.DISTILL_DATA_DIR, file));
  await page.goto(first);
  const make = name => makePiece({goto: address => page.goto(first + address), locator: page.locator.bind(page), evaluate: page.evaluate.bind(page)}, {text: PAPER, name});
  const id = await make('one.md'), newer = await make('two.md');
  const list = async () => (await (await page.request.get(`${page.url().split('/').slice(0, 3).join('/')}/api/library`)).json()).generations;
  const before = await list(), file = before.find(item => item.id === id).page_path, bytes = piece(file);
  expect(before.map(item => item.id)).toEqual([newer, id]);
  await openPiece(page, id);
  await expect(frame.locator('.route-resume')).toHaveCount(0);
  // Many stops in a short time are not many writes.
  await frame.locator('.route-link').first().focus();
  for (const key of ['ArrowDown', 'ArrowDown', 'ArrowDown', 'ArrowUp', 'ArrowDown', 'ArrowUp']) await page.keyboard.press(key);
  await expect(frame.locator('.route-stop').nth(2)).toHaveClass(/here/);
  await expect.poll(() => sent.at(-1)?.body).toEqual({stop: 2});
  await page.waitForTimeout(1300);
  expect(sent.length).toBeLessThanOrEqual(3);
  sent.slice(1).forEach((one, at) => expect(one.at - sent[at].at).toBeGreaterThanOrEqual(950));
  // A stop that the person reaches just before the window closes is kept too: the first key is written at once, the others wait.
  await page.evaluate(() => { window.heard = []; addEventListener('message', event => { if (event.data?.type === 'distill-page-stop') heard.push(event.data.stop); }); });
  for (const key of ['ArrowUp', 'ArrowDown', 'ArrowDown']) await page.keyboard.press(key);
  await expect(frame.locator('.route-stop').nth(3)).toHaveClass(/here/);
  // The page in the frame tells the app of a stop with a message, which can arrive after the frame shows the stop.
  await expect.poll(() => page.evaluate(() => heard.at(-1))).toBe(3);
  await page.goto('about:blank');
  expect(errors).toEqual([]);
  await page.close();
  await stop();

  const second = await start(env);
  expect(second).not.toBe(first);
  page = await context.newPage();
  frame = page.frameLocator('#reader-frame');
  const later = watch(page), again = saves(page);
  await page.goto(second);
  // Nothing else of the piece changed: its place in the library, its file, its texts.
  const now = await list();
  expect(now.map(item => item.id)).toEqual([newer, id]);
  const {last_stop: kept, ...rest} = now[1].metadata;
  expect(kept).toBe(3);
  expect({...now[1], metadata: rest}).toEqual(before[1]);
  expect(now[0]).toEqual(before[0]);
  expect(piece(file).equals(bytes)).toBe(true);
  await openPiece(page, id);
  await expect(frame.locator('.route-resume')).toHaveText('Continue at 4 Conclusions');
  await page.waitForTimeout(400);
  await expect(frame.locator('.route-stop').first()).toHaveClass(/here/);
  await frame.locator('.route-resume').click();
  await expect(frame.locator('.route-stop').nth(3)).toHaveClass(/here/);
  await openPiece(page, newer);
  await page.waitForTimeout(400);
  await expect(frame.locator('.route-resume')).toHaveCount(0);
  // A stop that the document does not have is not offered.
  await page.evaluate(id => json(`/api/generations/${id}/last-stop`, {method: 'PUT', body: JSON.stringify({stop: 40})}), newer);
  await openPiece(page, newer);
  await page.waitForTimeout(400);
  await expect(frame.locator('.route-resume')).toHaveCount(0);
  expect(again.length).toBeLessThanOrEqual(2);
  expect(later).toEqual([]);
  await context.close();
});

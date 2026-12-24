// Change summary-video, AC-V37 on the screen: the video button and panel with the page editor, the reader's other buttons,
// the export dialog and the jobs of Ask AI.
const fs = require('node:fs/promises');
const path = require('node:path');
const {test, expect, call, steer, makePiece, makeVideo, openPiece} = require('./summary-video-tools.js');
const pictures = process.env.DISTILL_VIDEO_EDITOR_PICTURES;

// The pieces go again after each test: every spec shares one test library.
const made = [];
test.afterEach(async ({page}) => {
  if (!made.length) return;
  await page.goto('/#library');
  for (const id of made.splice(0)) await call(page, `/api/generations/${id}`, 'DELETE');
});
async function piece(page, title, options) {
  const id = await makePiece(page, title, options);
  made.push(id);
  return id;
}
const title = name => `${name} ${Date.now()}`;

const action = page => page.locator('#reader-video');
const panel = page => page.locator('#video-panel');
const player = page => page.locator('#video-player');
const reader = page => page.frameLocator('#reader-frame');
const paused = page => player(page).evaluate(node => node.paused);
// The next time the screen reads the state of the video of this piece.
const readAgain = (page, id) => page.waitForRequest(request => request.method() === 'GET' && request.url().endsWith(`/api/generations/${id}/video`), {timeout: 10000});

async function openWithVideo(page, name) {
  const id = await piece(page, name);
  await makeVideo(page, id, 'upright');
  await openPiece(page, name);
  await expect(player(page)).toBeVisible();
  return id;
}
async function editPage(page) {
  await page.getByRole('button', {name: 'Edit page'}).click();
  await expect(reader(page).locator('html')).toHaveClass(/editing/);
}
async function awayWhileEdited(page) {
  await expect(action(page)).toBeHidden();
  await expect(panel(page)).toBeHidden();
  await expect(page.locator('#reader-body')).not.toHaveClass(/with-video/);
}
async function back(page) {
  await expect(action(page)).toBeVisible();
  await expect(panel(page)).toBeVisible();
  await expect(player(page)).toBeVisible();
}

test('AC-V37: while a page is edited the video is away and stops, and Cancel brings it back with the state read again', async ({page}) => {
  const id = await openWithVideo(page, title('Edit then cancel'));
  await player(page).evaluate(node => { node.loop = true; return node.play(); });
  await expect.poll(() => paused(page)).toBe(false);
  await editPage(page);
  await awayWhileEdited(page);
  expect(await paused(page)).toBe(true);
  const read = readAgain(page, id);
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  await read;
  await back(page);
  expect(await paused(page)).toBe(true);
});

test('AC-V37: after Save the panel shows the state of the saved page', async ({page}) => {
  const id = await openWithVideo(page, title('Edit then save'));
  await expect(page.locator('#video-outdated')).toBeHidden();
  await editPage(page);
  await reader(page).locator('[data-field="title"]').fill('A title that the person changed');
  await expect(page.locator('#edit-status')).toHaveText('1 change not saved yet.');
  await awayWhileEdited(page);
  // The engine says when a saved script no longer fits; here it says so from the save on.
  await page.route(`**/api/generations/${id}/video`, async route => {
    const response = await route.fetch();
    await route.fulfill({response, json: {...await response.json(), script_outdated: true}});
  });
  await page.getByRole('button', {name: 'Save changes'}).click();
  await expect(page.locator('#notice')).toHaveText('Page saved.');
  await expect(action(page)).toBeVisible();
  await expect(page.locator('#video-outdated')).toBeVisible();
});

test('AC-V37: leaving a page that is edited brings the video back, and staying keeps it away', async ({page}) => {
  const id = await openWithVideo(page, title('Edit then leave'));
  await editPage(page);
  await reader(page).locator('[data-field="title"]').fill('A change that is not saved');
  await expect(page.locator('#edit-status')).toHaveText('1 change not saved yet.');
  page.once('dialog', dialog => dialog.dismiss());
  await page.locator('.nav-item[data-view="library"]').click();
  await expect(page.locator('#edit-bar')).toBeVisible();
  await awayWhileEdited(page);
  const read = readAgain(page, id);
  page.once('dialog', dialog => dialog.accept());
  await page.locator('.nav-item[data-view="library"]').click();
  await read;
  // The reader again, by its address alone: it shows what was left behind, not what a new opening of the piece paints.
  await page.evaluate(() => { location.hash = 'reader'; });
  await back(page);
});

test('AC-V37: "Save video" downloads at once; only the export of the page asks about a release copy', async ({page}) => {
  await openWithVideo(page, title('Save the video'));
  const dialog = page.locator('#export-dialog');
  const download = page.waitForEvent('download');
  await page.getByRole('link', {name: 'Save video'}).click();
  expect((await download).suggestedFilename()).toMatch(/\.mp4$/);
  await expect(dialog).toBeHidden();
  await page.locator('#reader-export').click();
  await expect(dialog).toBeVisible();
});

test('AC-V37: in Processing a job of Ask AI shows only its pill, and a video job keeps its stops', async ({page}) => {
  const name = title('Two kinds of job');
  const id = await piece(page, name);
  await steer(page, {draw: 'wait'});
  expect((await call(page, `/api/generations/${id}/video`, 'POST', {format: 'wide', voice: false})).status).toBe(201);
  // The answer of Ask AI comes at once in the test engine, so a job of it that is at work is added to the real list.
  const asking = {id: 'ask-at-work', state: 'analyzing', generation_id: null, created_at: new Date().toISOString(), error: null,
    input: {kind: 'text_ask', title: 'Words for one idea', generation_id: id, preferences: {provider: 'codex'}}, progress: {message: 'The AI is writing.'}};
  await page.route('**/api/jobs', async route => {
    if (route.request().method() !== 'GET') return route.continue();
    const response = await route.fetch(), body = await response.json();
    await route.fulfill({response, json: {...body, jobs: [asking, ...body.jobs]}});
  });
  await page.locator('.nav-item[data-view="jobs"]').click();
  const detail = page.locator('#job-detail'), pill = detail.locator('.route-pill');
  await page.locator('.job-item').filter({hasText: 'Words for one idea'}).click();
  await expect(pill).toHaveText('Working');
  await expect(detail.locator('.route')).toHaveCount(0);
  await expect(detail).not.toContainText(/stops? left/);
  await page.locator('.job-item').filter({hasText: name}).first().click();
  await expect(detail.getByRole('progressbar', {name: 'Drawing'})).toBeVisible({timeout: 15000});
  await expect(pill).toHaveText('2 stops left');
  await expect(detail.locator('.stop-name')).toHaveText(['Script', 'Drawing', 'Saving', 'Ready']);
  await steer(page, {draw: 'ok'});
});

/* What is wrong with the reader's header: a control or the title that leaves the window, lies on another one or has its
 * words cut, a title with too little room, or a window that scrolls sideways. An empty list is a good header. */
const faults = page => page.evaluate(() => {
  const header = document.querySelector('.reader-header');
  const shown = [...header.querySelectorAll('button, a.button, h1')].filter(node => node.getClientRects().length);
  const list = [];
  const boxes = shown.map(node => ({node, name: node.id || node.tagName, box: node.getBoundingClientRect()}));
  for (const {node, name, box} of boxes) {
    if (box.left < -0.5 || box.right > document.documentElement.clientWidth + 0.5) list.push(`${name} leaves the window`);
    if (node.tagName !== 'H1' && (node.scrollWidth > node.clientWidth + 1 || node.scrollHeight > node.clientHeight + 1)) list.push(`${name} has its words cut`);
  }
  for (let a = 0; a < boxes.length; a += 1) for (let b = a + 1; b < boxes.length; b += 1) {
    const one = boxes[a].box, two = boxes[b].box;
    if (one.left < two.right - 0.5 && two.left < one.right - 0.5 && one.top < two.bottom - 0.5 && two.top < one.bottom - 0.5) list.push(`${boxes[a].name} lies on ${boxes[b].name}`);
  }
  const heading = header.querySelector('h1').getBoundingClientRect();
  if (heading.width < Math.min(220, header.getBoundingClientRect().width) - 0.5) list.push(`the title has ${Math.round(heading.width)} px`);
  if (document.documentElement.scrollWidth > document.documentElement.clientWidth) list.push('the window scrolls sideways');
  return list;
});

const SIZES = [{width: 390, height: 844}, {width: 1000, height: 800}, {width: 1280, height: 800}, {width: 1440, height: 900}];
for (const [kind, output] of [['page', 'page'], ['deck', 'lecture']]) {
  test(`AC-V37: the header of a ${kind} holds its buttons and title at every width, with the panel open and closed, in both themes`, async ({page}) => {
    test.setTimeout(120000);
    const bare = `A ${kind} with no video and a title long enough to need the room ${Date.now()}`;
    const full = `A ${kind} with a video and a title long enough to need the room ${Date.now()}`;
    await piece(page, bare, {output});
    const id = await piece(page, full, {output});
    await makeVideo(page, id, 'upright');
    const found = [];
    const look = async state => {
      for (const size of SIZES) for (const theme of ['dark', 'light']) {
        await page.setViewportSize(size);
        await page.evaluate(theme => { document.documentElement.dataset.theme = theme; }, theme);
        await expect(action(page)).toBeVisible();
        for (const fault of await faults(page)) found.push(`${state} ${size.width} ${theme}: ${fault}`);
        if (pictures) {
          await fs.mkdir(pictures, {recursive: true});
          await page.screenshot({path: path.join(pictures, `${kind}-${state}-${size.width}-${theme}.png`), animations: 'disabled'});
        }
      }
    };
    await openPiece(page, bare);
    await expect(action(page)).toContainText('Make summary video');
    await look('no-video');
    await openPiece(page, full);
    await expect(player(page)).toBeVisible();
    await look('panel-open');
    await page.locator('#video-close').click();
    await expect(panel(page)).toBeHidden();
    // The longest words of the button for Reviewed come with its date.
    await page.locator('#reader-reviewed').click();
    await expect(page.locator('#reader-reviewed-label')).toContainText('Reviewed ');
    await look('panel-closed');
    expect(found).toEqual([]);
  });
}

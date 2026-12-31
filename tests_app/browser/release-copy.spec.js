// Change editor-finishing, M4: the release copy in the export dialog, and the state Reviewed on the card and in the reader.
const {test, expect} = require('@playwright/test');
const fs = require('node:fs');
const path = require('node:path');
const {pathToFileURL} = require('node:url');
const pictures = process.env.DISTILL_RELEASE_PICTURES;
const browsers = ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe'];
const srt = '1\n00:00:10,000 --> 00:00:15,000\nHeating affects reaction speed.\n\n2\n00:01:20,000 --> 00:01:25,000\nDevelopment time changes aroma.\n';

async function picture(page, name) {
  if (!pictures) return;
  fs.mkdirSync(pictures, {recursive: true});
  await page.screenshot({path: path.join(pictures, `${name}.png`), animations: 'disabled'});
}
const made = [];
test.afterEach(async ({page}) => {
  if (!made.length) return;
  await page.goto('/#new');
  await page.evaluate(async ids => { for (const id of ids) await fetch(`/api/generations/${id}`, {method: 'DELETE', headers: {'x-distill': token}}); }, made.splice(0));
});
function watch(page) {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  return errors;
}
async function openDeck(page, name) {
  const title = `${name} ${Date.now()}`;
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  await page.getByRole('button', {name: 'Lecture slides', exact: true}).click();
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles({name: 'release.srt', mimeType: 'text/plain', buffer: Buffer.from(srt.replace('Heating', `Heating (${title})`))});
  await page.locator('#import-title').fill(title);
  await page.getByRole('button', {name: 'Create lecture slides'}).click();
  await expect(page.locator('#job-detail')).toContainText('Your lecture slides are ready.', {timeout: 20000});
  await page.getByRole('button', {name: 'Present lecture slides'}).click();
  await expect(page.frameLocator('#reader-frame').locator('#counter')).toHaveText('1 / 7');
  await page.evaluate(() => { document.documentElement.dataset.theme = 'light'; });
  const id = await page.evaluate(() => state.readerId);
  made.push(id);
  return {id, title};
}
// A blank slide after the first content slide; its texts are not filled.
async function addBlank(page, id) {
  await page.evaluate(async id => {
    const edit = await (await fetch(`/api/generations/${id}/slides/edit`)).text();
    const version = edit.match(/distill-version" content="([^"]+)"/)?.[1] || edit.match(/"version":"([0-9a-f]+)"/)?.[1] || edit.match(/data-version="([^"]+)"/)?.[1];
    const response = await fetch(`/api/generations/${id}/slides/structure`, {method: 'POST', headers: {'x-distill': token, 'content-type': 'application/json'}, body: JSON.stringify({version, op: {type: 'add', layout: 'points', part: 0, index: 1}})});
    if (!response.ok) throw new Error(await response.text());
    openPage(id, true);
  }, id);
  await expect(page.frameLocator('#reader-frame').locator('#counter')).toHaveText('1 / 8');
}
async function openPiece(page) {
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  const id = await page.evaluate(async () => (await (await fetch('/api/_test/page-piece', {method: 'POST', headers: {'x-distill': token, 'content-type': 'application/json'}, body: '{"language":"en"}'})).json()).generation_id);
  made.push(id);
  await page.evaluate(() => { document.documentElement.dataset.theme = 'light'; });
  await page.evaluate(id => openPage(id, false), id);
  await expect(page.frameLocator('#reader-frame').locator('h1')).toBeVisible();
  return id;
}
const exportLink = page => page.locator('#reader-export');
async function download(page) {
  const wait = page.waitForEvent('download', {timeout: 90000});
  await page.locator('#export-go').click();
  const file = await wait, to = test.info().outputPath(file.suggestedFilename());
  await file.saveAs(to);
  return {name: file.suggestedFilename(), data: fs.readFileSync(to)};
}
const usual = async (page, id) => Buffer.from(await (await page.request.get(`/api/generations/${id}/export`)).body());

test('a deck: the switch is off at first, warns and names what is not filled, and is remembered for this deck only', async ({page}) => {
  test.setTimeout(90000);
  const errors = watch(page);
  await page.setViewportSize({width: 1280, height: 900});
  const {id} = await openDeck(page, 'Release deck');
  await addBlank(page, id);
  const dialog = page.locator('#export-dialog'), release = dialog.getByRole('checkbox', {name: 'Release copy'}), says = page.locator('#export-release-says');
  await exportLink(page).click();
  await expect(dialog).toBeVisible();
  await expect(release).not.toBeChecked();
  await expect(says).toBeHidden();
  await dialog.getByLabel(/^HTML/).check();
  const plain = await download(page);
  expect(plain.name).not.toContain('release');
  expect(plain.data.equals(await usual(page, id))).toBe(true);
  expect(plain.data.toString()).toContain('class="added-mark">');

  await exportLink(page).click();
  await release.focus();
  await page.keyboard.press('Space');
  await expect(release).toBeChecked();
  await expect(page.locator('#export-release-hint')).toHaveText('Leaves out the marks “Added by the presenter” and the review notes. The limits slide and the status badges stay. Other notes stay in the presenter notes, which PDF and PNG do not have.');
  await expect(says).toContainText('This piece is not marked as reviewed.');
  await dialog.getByLabel(/^HTML/).check();
  await expect(says).toContainText(/Slide \d: title .+, point 1 .+, point 2 .+, point 3/);
  await picture(page, 'deck-export-release-dark');
  // On a phone the whole dialog can be reached.
  await page.setViewportSize({width: 390, height: 700});
  await page.evaluate(() => { document.documentElement.dataset.theme = 'light'; });
  await picture(page, 'deck-export-release-light-390');
  const box = await dialog.boundingBox();
  expect(box.x >= 0 && box.y >= 0 && box.x + box.width <= 390 && box.y + box.height <= 700).toBe(true);
  await page.locator('#export-go').scrollIntoViewIfNeeded();
  await expect(page.locator('#export-go')).toBeInViewport({ratio: 1});
  await page.setViewportSize({width: 1280, height: 900});
  const copy = await download(page);
  expect(copy.name).toMatch(/-release\.html$/);
  expect(copy.data.toString()).not.toContain('class="added-mark">');
  await expect(page.locator('#notice')).toHaveText('Release copy saved.');
  expect((await usual(page, id)).equals(plain.data)).toBe(true);
  await expect(page.frameLocator('#reader-frame').locator('.added-mark')).toHaveCount(1);

  // Remembered after a full reload, shown before the export; another piece starts with it off.
  await page.reload();
  await page.evaluate(id => openPage(id, true), id);
  await exportLink(page).click();
  await expect(dialog).toBeVisible();
  await expect(release).toBeChecked();
  // "This slide" is slide 1, which holds nothing unfilled; every slide does.
  await dialog.getByLabel(/^PDF/).check();
  await dialog.getByLabel('This slide').check();
  await expect(says).not.toContainText('point 1');
  await dialog.getByLabel('All slides').check();
  await expect(says).toContainText('point 1');
  await page.locator('#export-cancel').click();
  const other = await openPiece(page);
  await exportLink(page).click();
  await expect(dialog).toBeVisible();
  await expect(release).not.toBeChecked();
  expect(other).not.toBe(id);
  expect(errors).toEqual([]);
});

test('a deck: the PDF and the picture of a release copy have no foot mark', async ({page}) => {
  test.skip(!browsers.some(file => fs.existsSync(file)), 'Needs Edge or Chrome on this computer.');
  test.setTimeout(120000);
  const {id} = await openDeck(page, 'Release pictures');
  await addBlank(page, id);
  const deck = page.frameLocator('#reader-frame');
  const number = await deck.locator('.added-mark').evaluate(node => Number(node.closest('.slide-frame').id.slice(6)));
  const png = async (slide, release) => Buffer.from(await (await page.request.get(`/api/generations/${id}/slides/export?format=png&slide=${slide}&release=${release}`)).body());
  const [marked, clean, first, firstClean] = [await png(number, false), await png(number, true), await png(1, false), await png(1, true)];
  expect(marked.subarray(1, 4).toString()).toBe('PNG');
  expect(clean.subarray(1, 4).toString()).toBe('PNG');
  expect(marked.equals(clean)).toBe(false);
  expect(first.equals(firstClean)).toBe(true);
  if (pictures) { fs.mkdirSync(pictures, {recursive: true}); fs.writeFileSync(path.join(pictures, 'png-usual.png'), marked); fs.writeFileSync(path.join(pictures, 'png-release.png'), clean); }
  await exportLink(page).click();
  const dialog = page.locator('#export-dialog');
  await dialog.getByRole('checkbox', {name: 'Release copy'}).check();
  await dialog.getByLabel('All slides').check();
  const pdf = await download(page);
  expect(pdf.name).toMatch(/-release\.pdf$/);
  expect(pdf.data.subarray(0, 5).toString()).toBe('%PDF-');
  if (pictures) fs.writeFileSync(path.join(pictures, 'release.pdf'), pdf.data);
});

test('a page: the export asks in the same dialog, HTML only', async ({page}) => {
  const errors = watch(page);
  const id = await openPiece(page);
  const dialog = page.locator('#export-dialog'), release = dialog.getByRole('checkbox', {name: 'Release copy'});
  await expect(exportLink(page)).toHaveText('Export HTML');
  await exportLink(page).click();
  await expect(dialog.getByRole('heading')).toHaveText('Export this page');
  for (const group of ['#export-format-group', '#export-which', '#export-scale-group', '#export-theme-group']) await expect(page.locator(group)).toBeHidden();
  await expect(release).not.toBeChecked();
  const plain = await download(page);
  expect(plain.data.equals(await usual(page, id))).toBe(true);
  await exportLink(page).click();
  await release.check();
  await expect(page.locator('#export-release-says')).toContainText('not marked as reviewed');
  await picture(page, 'page-export-release');
  const copy = await download(page);
  expect(copy.name).toMatch(/^learning-page-.*-release\.html$/);
  expect(copy.data.toString()).not.toContain('Overview needs source review');
  // H6, H7: opened as a file, the copy asks nobody to check a text; the usual file does.
  const reader = await page.context().newPage(), faults = watch(reader);
  const captions = async file => { await reader.goto(pathToFileURL(test.info().outputPath(file)).href); await expect(reader.locator('h1')).toBeVisible(); return reader.locator('.screen-frame figcaption').allTextContents(); };
  const [usualCaptions, copyCaptions] = [await captions(plain.name), await captions(copy.name)];
  expect(usualCaptions.length).toBeGreaterThan(0);
  expect(usualCaptions.every(text => /: check it here\.$/.test(text))).toBe(true);
  expect(copyCaptions).toEqual(usualCaptions.map(text => text.replace(' The text was read from this picture by software and can hold mistakes: check it here.', '')));
  expect(copyCaptions.every(text => /^The whole original frame, \d+:\d\d\.$/.test(text))).toBe(true);
  // The cell of a comparison for an idea without a condition is drawn from this text of the script. The piece with a
  // comparison in the test library has no records, so its own file is opened with the words that a release copy has.
  const other = (await (await page.request.get('/api/library?q=Reader')).json()).generations[0].id;
  const words = ["'No condition extracted; inspect source','Chưa trích xuất điều kiện; cần kiểm tra nguồn'", "'No condition stated','Không nêu điều kiện'"];
  const file = (await usual(page, other)).toString();
  expect(file.split(words[0]).length).toBe(2);
  expect(copy.data.toString().split(words[1]).length).toBe(2);
  const cells = async text => { const to = test.info().outputPath('comparison.html'); fs.writeFileSync(to, text); await reader.goto(pathToFileURL(to).href); return (await reader.locator('.comparison-table').first().textContent()); };
  expect(await cells(file)).toContain('Chưa trích xuất điều kiện; cần kiểm tra nguồn');
  const released = await cells(file.replace(words[0], words[1]));
  expect(released).toContain('Không nêu điều kiện');
  expect(released).not.toContain('cần kiểm tra nguồn');
  expect(faults).toEqual([]);
  await reader.close();
  // The deck groups come back for a deck.
  await page.evaluate(() => { state.readerDeck = true; openExportDialog(); });
  await expect(page.locator('#export-format-group')).toBeVisible();
  expect(errors).toEqual([]);
});

test('Reviewed: set and taken back on the card and in the reader, cleared by an edit, kept by a look', async ({page}) => {
  test.setTimeout(90000);
  const errors = watch(page);
  await page.setViewportSize({width: 1280, height: 900});
  const {id, title} = await openDeck(page, 'Review deck');
  const button = page.locator('#reader-reviewed'), today = await page.evaluate(() => date(new Date()));
  await expect(button).toHaveText('Mark as reviewed');
  await expect(button).toHaveAttribute('aria-pressed', 'false');
  await button.focus();
  await page.keyboard.press('Enter');
  await expect(button).toHaveText(`Reviewed ${today}`);
  await expect(button).toHaveAttribute('aria-pressed', 'true');
  await picture(page, 'reader-reviewed-light');
  await exportLink(page).click();
  await page.locator('#export-dialog').getByRole('checkbox', {name: 'Release copy'}).check();
  await expect(page.locator('#export-release-says')).toBeHidden();
  await page.locator('#export-cancel').click();

  // The card shows the state and can change it without opening the piece.
  await page.locator('.reader-header .back').click();
  const card = page.locator(`[data-card="${id}"]`), mark = card.locator('[data-review]');
  await expect(card.locator('.tag.reviewed')).toHaveText(`Reviewed ${today}`);
  await expect(mark).toHaveAttribute('aria-pressed', 'true');
  await picture(page, 'card-reviewed-light');
  await mark.click();
  await expect(card.locator('.tag.reviewed')).toHaveCount(0);
  await expect(mark).toBeFocused();
  await expect(mark).toHaveAccessibleName(`Mark ${title} as reviewed`);
  await page.keyboard.press('Enter');
  await expect(card.locator('.tag.reviewed')).toBeVisible();
  await expect(page.locator('#view-library')).toBeVisible();

  // A look keeps it.
  await card.locator('[data-open]').click();
  await expect(button).toHaveText(`Reviewed ${today}`);
  const look = await page.evaluate(async id => (await fetch(`/api/generations/${id}/look`, {method: 'PUT', headers: {'x-distill': token, 'content-type': 'application/json'}, body: '{"look":"navy"}'})).status, id);
  expect(look).toBe(200);

  // Edit mode without a change keeps it, a saved change ends it.
  const deck = page.frameLocator('#reader-frame');
  await page.getByRole('button', {name: 'Edit slides'}).click();
  await expect(button).toBeHidden();
  await page.locator('#edit-cancel').click();
  await expect(button).toHaveText(`Reviewed ${today}`);
  await expect(deck.locator('html')).not.toHaveClass(/editing/);
  await expect(deck.locator('#counter')).toHaveText('1 / 7');
  await deck.locator('#next').click();
  await deck.locator('#next').click();
  await deck.locator('#next').click();
  await page.getByRole('button', {name: 'Edit slides'}).click();
  await expect(deck.locator('html')).toHaveClass(/editing/);
  const text = deck.locator('.slide-frame.is-current [data-field]:visible').first();
  // The first click selects the block, the second works on its text.
  await text.click();
  await text.click();
  await page.keyboard.press('End');
  await page.keyboard.type(' thêm');
  await page.locator('#edit-save').click();
  await expect(button).toBeVisible();
  await expect(button).toHaveText('Mark as reviewed');
  await page.locator('.reader-header .back').click();
  await expect(card).toBeVisible();
  await expect(card.locator('.tag.reviewed')).toHaveCount(0);
  expect(errors).toEqual([]);
});

for (const [theme, width, height] of [['light', 390, 844], ['dark', 390, 844], ['light', 320, 700], ['dark', 1280, 900]]) test(`the dialog, the card and the reader control fit: ${theme} ${width}`, async ({page}) => {
  const errors = watch(page);
  await page.setViewportSize({width, height});
  const id = await openPiece(page);
  await page.evaluate(theme => { document.documentElement.dataset.theme = theme; }, theme);
  await page.locator('#reader-reviewed').click();
  await expect(page.locator('#reader-reviewed')).toHaveAttribute('aria-pressed', 'true');
  await picture(page, `reader-${theme}-${width}`);
  await page.locator('#reader-reviewed').click();
  await exportLink(page).click();
  const dialog = page.locator('#export-dialog');
  await dialog.getByRole('checkbox', {name: 'Release copy'}).check();
  await expect(page.locator('#export-release-says')).toBeVisible();
  await picture(page, `dialog-${theme}-${width}`);
  const box = await dialog.boundingBox();
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(width);
  expect(await dialog.evaluate(node => node.scrollWidth - node.clientWidth)).toBeLessThanOrEqual(0);
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await page.locator('#reader-reviewed').click();
  await page.locator('.reader-header .back').click();
  const card = page.locator(`[data-card="${id}"]`);
  await expect(card.locator('.tag.reviewed')).toBeVisible();
  // The list can be drawn again when its request ends, so a card that went away is looked for again.
  await expect(async () => card.scrollIntoViewIfNeeded({timeout: 1000})).toPass({timeout: 10000});
  await picture(page, `card-${theme}-${width}`);
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(0);
  expect(await card.evaluate(node => [...node.querySelectorAll('.tag')].every(tag => { const [a, b] = [tag.getBoundingClientRect(), node.getBoundingClientRect()]; return a.left >= b.left && a.right <= b.right; }))).toBe(true);
  expect(errors).toEqual([]);
});

test('the Library draws its cards when the script of Reviewed arrives late', async ({page}) => {
  const errors = watch(page);
  await openDeck(page, 'Late script');
  let release;
  const held = new Promise(resolve => { release = resolve; });
  await page.route('**/static/release.js', async route => { await held; await route.continue(); });
  await page.goto('about:blank');
  await page.goto('/#library', {waitUntil: 'commit'});
  // Long enough for a page that does not wait for the script to ask for the Library and draw it.
  await page.waitForTimeout(1500);
  release();
  await expect(page.locator('.page-card').first()).toBeVisible();
  await expect(page.locator('#notice')).not.toContainText('reviewedTag');
  expect(errors).toEqual([]);
});

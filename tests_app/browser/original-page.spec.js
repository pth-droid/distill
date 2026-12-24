// Change paper-profile (T5): "Open the original". From a place in a piece made from a PDF, the app window shows the page of the
// original as a picture with the passage marked. A browser, a shared or a printed page has no such button.
const {test, expect} = require('@playwright/test');
const fs = require('node:fs');
const path = require('node:path');
// A folder for pictures of the panel, for a person who wants to look at it.
const pictures = process.env.DISTILL_DOCUMENT_PICTURES;

const lines = (x, top, texts) => texts.map((text, at) => [x, top - 12.5 * at, text]);
const paragraph = (x, top, word) => lines(x, top, [`The ${word} sample was dried for two days in a dark room and then`, 'it was put into a closed glass vessel with a small amount of salt', 'at the bottom, so that the water in the air stayed the same during', 'the whole test.']);
/** Three pages: two paragraphs and one that goes on over the page break; its end and one more; a paragraph in two columns. */
const PAGES = [
  [...paragraph(60, 760, 'amber'), ...paragraph(60, 500, 'brown'), ...lines(60, 100, ['The green sample was dried for two days in a dark room and then', 'it was put into a closed glass vessel with a small amount of salt', 'at the bottom, so that the water in the air stayed the same dur-'])],
  [...lines(60, 760, ['ing the whole test.']), ...paragraph(60, 600, 'white')],
  [...lines(50, 740, ['Coffee is one of the most popular drinks in', 'the world, and it is also one of the goods', 'that are traded most. The roasting of the', 'beans changes how they look and how they', 'taste, and it takes out the water that the']), ...lines(320, 740, ['fresh beans still hold. The heat also breaks', 'down large molecules into smaller ones and', 'makes new ones.'])],
];
function pdf(pages) {
  const objects = ['<</Type/Catalog/Pages 2 0 R>>', `<</Type/Pages/Count ${pages.length}/Kids[${pages.map((_, at) => `${4 + 2 * at} 0 R`).join(' ')}]>>`, '<</Type/Font/Subtype/Type1/BaseFont/Times-Roman>>'];
  for (const [at, runs] of pages.entries()) {
    const drawing = runs.map(([x, y, text]) => `BT /F 10 Tf ${x} ${y} Td (${text}) Tj ET`).join('\n');
    objects.push(`<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources<</Font<</F 3 0 R>>>>/Contents ${5 + 2 * at} 0 R>>`, `<</Length ${drawing.length}>>stream\n${drawing}\nendstream`);
  }
  let text = '%PDF-1.4\n';
  const places = objects.map((object, at) => { const place = text.length; text += `${at + 1} 0 obj${object}endobj\n`; return place; });
  const start = text.length;
  text += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${places.map(place => `${String(place).padStart(10, '0')} 00000 n \n`).join('')}trailer<</Size ${objects.length + 1}/Root 1 0 R>>\nstartxref\n${start}\n%%EOF`;
  return text;
}

const made = [];
test.afterEach(async ({page}) => {
  if (!made.length) return;
  await page.unrouteAll({behavior: 'ignoreErrors'});
  await page.goto('/#new');
  await page.evaluate(async ids => { for (const id of ids) await fetch(`/api/generations/${id}`, {method: 'DELETE', headers: {'x-distill': token}}); }, made.splice(0));
});
function watch(page) {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  return errors;
}
const appWindow = page => page.addInitScript(() => { window.distillDesktop = true; });
/** Makes a piece from the PDF (or from Markdown), and opens it as a person does. */
async function piece(page, {name = 'paper.pdf', text = pdf(PAGES), type = 'application/pdf'} = {}) {
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  const id = await page.evaluate(async ({name, text, type}) => {
    const form = new FormData();
    form.append('file', new File([text], name, {type}));
    form.append('title', 'Dried samples');
    form.append('language', 'unknown');
    form.append('preference_json', JSON.stringify({language: 'en'}));
    form.append('paid_usage_approved', 'true');
    const answer = await fetch('/api/import', {method: 'POST', headers: {'x-distill': token}, body: form}), made = await answer.json();
    if (!answer.ok) throw new Error(JSON.stringify(made));
    for (let turn = 0; turn < 150; turn++) {
      const now = await (await fetch(`/api/jobs/${made.job.id}`)).json();
      if (now.state === 'complete') return now.generation_id || now.result?.generation_id;
      if (['failed', 'cancelled'].includes(now.state)) throw new Error(JSON.stringify(now).slice(0, 600));
      await new Promise(done => setTimeout(done, 200));
    }
    throw new Error('the job did not finish');
  }, {name, text, type});
  made.push(id);
  await page.evaluate(async id => { await loadLibrary(); openPage(id); }, id);
  const frame = page.frameLocator('#reader-frame');
  await expect(frame.locator('#source-browser')).toBeAttached();
  await frame.locator('#source-browser').evaluate(part => { part.open = true; });
  return {id, frame};
}
const row = (frame, words) => frame.locator('.source-row', {hasText: words});
const button = (frame, words) => row(frame, words).locator('.open-original');
/** Where the marks stand, in shares of the page. */
const marks = page => page.locator('.original-mark').evaluateAll(items => items.map(item => {
  const box = item.getBoundingClientRect(), whole = item.parentElement.getBoundingClientRect();
  return {left: (box.left - whole.left) / whole.width, right: (box.right - whole.left) / whole.width, top: (box.top - whole.top) / whole.height, bottom: (box.bottom - whole.top) / whole.height};
}));
/** Whether a mark lies around the text that starts at x, from the first line to the last one (points of the page). */
function around(mark, x, first, last) {
  const near = (share, points, whole, by) => Math.abs(share * whole - points) < by;
  expect(near(mark.left, x, 595, 6), `left ${mark.left * 595}`).toBe(true);
  expect(near(mark.top, 842 - first - 8, 842, 6), `top ${mark.top * 842}`).toBe(true);
  expect(near(mark.bottom, 842 - last + 2, 842, 6), `bottom ${mark.bottom * 842}`).toBe(true);
}
async function picture(page, name) {
  if (!pictures) return;
  fs.mkdirSync(pictures, {recursive: true});
  await page.screenshot({path: path.join(pictures, `${name}.png`)});
}

test('AC-P11: a place opens the page of the original with the passage marked: in a page, over a page break, in two columns', async ({page}) => {
  const errors = watch(page);
  await appWindow(page);
  const {frame} = await piece(page);
  await button(frame, 'The brown sample').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 1 of 3');
  await expect(page.locator('#original-title')).toBeFocused();
  await expect(page.locator('#original-paper img')).toHaveJSProperty('complete', true);
  expect(await page.locator('#original-paper img').evaluate(image => image.naturalWidth)).toBeGreaterThan(1000);
  await expect(page.locator('#original-passages')).toContainText('The brown sample was dried');
  let found = await marks(page);
  expect(found).toHaveLength(1);
  around(found[0], 60, 500, 462.5);
  // The sheet stands at the mark.
  await expect(page.locator('.original-mark')).toBeInViewport();
  expect(await page.locator('#original-sheet').evaluate(sheet => sheet.scrollTop)).toBeGreaterThan(0);
  await expect(button(frame, 'The brown sample')).toHaveAttribute('aria-expanded', 'true');
  await picture(page, 'panel-middle');

  // Over a page break: a mark on each page, and the steps go from one to the other and end at the last page.
  await button(frame, 'The green sample').click();
  await expect(page.locator('#original-status')).toHaveText('The passage is on pages 1, 2.');
  await expect(button(frame, 'The brown sample')).toHaveAttribute('aria-expanded', 'false');
  found = await marks(page);
  expect(found).toHaveLength(1);
  around(found[0], 60, 100, 75);
  await expect(page.locator('#original-previous')).toBeDisabled();
  await page.locator('#original-next').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 2 of 3');
  found = await marks(page);
  expect(found).toHaveLength(1);
  around(found[0], 60, 760, 760);
  await page.locator('#original-next').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 3 of 3');
  expect(await marks(page)).toHaveLength(0);
  await expect(page.locator('#original-next')).toBeDisabled();
  await page.locator('#original-previous').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 2 of 3');

  // Two columns: a mark in each.
  await button(frame, 'Coffee is one').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 3 of 3');
  found = (await marks(page)).sort((one, other) => one.left - other.left);
  expect(found).toHaveLength(2);
  around(found[0], 50, 740, 690);
  around(found[1], 320, 740, 715);
  await picture(page, 'panel-columns');

  // Escape closes the panel and the focus is on the button again, also when the key is pressed in the page.
  await page.locator('#original-close').focus();
  await page.keyboard.press('Escape');
  await expect(page.locator('#original-panel')).toBeHidden();
  await expect(button(frame, 'Coffee is one')).toBeFocused();
  await expect(button(frame, 'Coffee is one')).toHaveAttribute('aria-expanded', 'false');
  await page.keyboard.press('Enter');
  await expect(page.locator('#original-title')).toHaveText('Original, page 3 of 3');
  await button(frame, 'The amber sample').focus();
  await page.keyboard.press('Escape');
  await expect(page.locator('#original-panel')).toBeHidden();
  expect(errors).toEqual([]);
});

test('AC-P11: a place that is drawn later has a button too, and in a place that is a button itself it stands beside it', async ({page}) => {
  await appWindow(page);
  const {frame} = await piece(page);
  await expect(button(frame, 'The brown sample')).toHaveCount(1);
  const id = await row(frame, 'The brown sample').getAttribute('data-snippet-id');
  await frame.locator('main').evaluate((main, id) => {
    const place = document.createElement('button');
    place.id = 'late'; place.textContent = '3.1, page 1'; place.dataset.placeIds = id;
    main.prepend(place);
  }, id);
  await expect(frame.locator('#late + .open-original')).toHaveAttribute('aria-label', 'Open the original: 3.1, page 1');
  await frame.locator('#late + .open-original').click();
  await expect(page.locator('#original-passages')).toContainText('The brown sample was dried');
  await frame.locator('#late').evaluate(place => place.remove());
  await expect(frame.locator('main > .open-original')).toHaveCount(0);
  // A search draws the rows again: one button in each row, not two.
  await frame.locator('#source-search').fill('white');
  await expect(frame.locator('.source-row')).toHaveCount(1);
  await expect(frame.locator('.source-row .open-original')).toHaveCount(1);
});

test('AC-P11: on a narrow window the panel covers the page, keeps the keyboard and has a way back', async ({page}) => {
  await page.setViewportSize({width: 390, height: 780});
  await appWindow(page);
  const {frame} = await piece(page);
  await button(frame, 'The brown sample').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 1 of 3');
  const box = await page.locator('#original-panel').boundingBox();
  expect([box.x, box.y, box.width, box.height].map(Math.round)).toEqual([0, 0, 390, 780]);
  await expect(page.locator('.original-mark')).toBeInViewport();
  await picture(page, 'panel-narrow');
  for (let press = 0; press < 8; press++) {
    await page.keyboard.press('Tab');
    expect(await page.evaluate(() => $('original-panel').contains(document.activeElement))).toBe(true);
  }
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await page.locator('#original-back').click();
  await expect(page.locator('#original-panel')).toBeHidden();
  await expect(button(frame, 'The brown sample')).toBeFocused();
});

test('AC-P12: without the original the panel says so in plain words and shows the saved passage', async ({page}) => {
  await appWindow(page);
  const {frame} = await piece(page);
  const words = await page.evaluate(() => ORIGINAL_TEXT.en);
  let state = '';
  await page.route('**/original?*', async route => {
    const answer = await (await route.fetch()).json();
    for (const key of ['page', 'pages', 'width', 'height', 'marks', 'picture']) delete answer[key];
    await route.fulfill({json: {...answer, state}});
  });
  for (state of ['not_kept', 'too_large', 'gone', 'changed', 'unreadable', 'reader_missing']) {
    await button(frame, 'The brown sample').click();
    await expect(page.locator('#original-problem')).toHaveText(words[state]);
    await expect(page.locator('#original-saved')).toBeVisible();
    await expect(page.locator('#original-passages blockquote')).toContainText('The brown sample was dried for two days');
    await expect(page.locator('#original-passages .hint')).toContainText('page 1');
    await expect(page.locator('#original-sheet')).toBeHidden();
    await expect(page.locator('#original-steps')).toBeHidden();
  }
  await picture(page, 'panel-gone');
  await page.unrouteAll({behavior: 'ignoreErrors'});
  // An engine that does not answer: the message of the app, and the next press asks again.
  await page.route('**/original?*', route => route.fulfill({status: 503, json: {detail: 'The library is busy.'}}));
  await button(frame, 'The brown sample').click();
  await expect(page.locator('#original-problem')).toHaveText('The library is busy.');
  await page.unrouteAll({behavior: 'ignoreErrors'});
  await button(frame, 'The brown sample').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 1 of 3');
  await expect(page.locator('#original-problem')).toBeHidden();
});

test('AC-P12: a browser, a printed page, an exported page, an edited page and a piece of another kind have no button', async ({page, browser}) => {
  await appWindow(page);
  const {id, frame} = await piece(page);
  await expect(button(frame, 'The brown sample')).toBeVisible();
  await page.emulateMedia({media: 'print'});
  await expect(button(frame, 'The brown sample')).toBeHidden();
  await expect(row(frame, 'The brown sample').locator('.source-link')).toContainText('page 1');
  await page.emulateMedia({media: null});

  // The panel goes when the person starts to edit, and the page in edit mode has no buttons.
  await button(frame, 'The brown sample').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 1 of 3');
  await page.locator('#page-edit').click();
  await expect(page.locator('#original-panel')).toBeHidden();
  await expect(frame.locator('.edit-tools, .edit-part-bar').first()).toBeAttached();
  await expect(frame.locator('.open-original')).toHaveCount(0);

  const exported = await page.evaluate(async id => (await fetch(`/api/generations/${id}/export`)).text(), id);
  const other = await browser.newPage();
  await other.setContent(exported);
  await other.locator('#source-browser').evaluate(part => { part.open = true; });
  await expect(other.locator('.source-row', {hasText: 'The brown sample'}).locator('.source-link')).toHaveText('page 1');
  await expect(other.locator('.open-original')).toHaveCount(0);
  await other.close();

  // The same piece in a browser: the script waits for the app window, which never speaks.
  const visitor = await browser.newPage();
  await visitor.goto('/#library');
  await visitor.evaluate(async id => { await loadLibrary(); openPage(id); }, id);
  const theirs = visitor.frameLocator('#reader-frame');
  await expect(theirs.locator('#source-browser')).toBeAttached();
  await theirs.locator('#source-browser').evaluate(part => { part.open = true; });
  await expect(row(theirs, 'The brown sample').locator('.source-link')).toHaveText('page 1');
  await expect(theirs.locator('.open-original')).toHaveCount(0);
  await visitor.close();

  const beans = Array.from({length: 40}, (_, at) => `Bean ${at + 1} loses water while the drum turns and the air grows warm.`).join('\n\n');
  const markdown = await piece(page, {name: 'beans.md', type: 'text/markdown', text: `# Beans\n\n${beans}`});
  await expect(row(markdown.frame, 'Bean 3 loses').first()).toBeAttached();
  await expect(markdown.frame.locator('.open-original')).toHaveCount(0);
});

test('the app window asks the engine only for passage ids that the page of this piece names', async ({page}) => {
  await appWindow(page);
  const {frame} = await piece(page);
  await expect(button(frame, 'The brown sample')).toBeVisible();
  const asked = [];
  page.on('request', request => { if (request.url().includes('/original')) asked.push(request.url()); });
  const say = message => frame.locator('body').evaluate((_, message) => window.parent.postMessage(message, '*'), message);
  for (const ids of [[], ['../../secret'], ['s000001', '..'], ['s000001&page=9'], [7], 's000001', Array.from({length: 401}, (_, at) => `s${String(at).padStart(6, '0')}`)]) await say({type: 'distill-original', ids});
  // Another window is not the reader's frame, whatever it says.
  await page.evaluate(() => window.postMessage({type: 'distill-original', ids: ['s000001']}, '*'));
  await page.waitForTimeout(300);
  await expect(page.locator('#original-panel')).toBeHidden();
  expect(asked).toEqual([]);
  await button(frame, 'The brown sample').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 1 of 3');
  expect(asked).toHaveLength(1);
});

test('the original and the summary video share one place: who is asked for last has it, and the video comes back', async ({page}) => {
  await appWindow(page);
  await page.route(/\/api\/generations\/[^/]+\/video$/, async route => {
    const status = await (await route.fetch()).json();
    await route.fulfill({json: {...status, available: true, videos: {upright: {url: '/static/none.mp4', seconds: 20, bytes: 1000, voice: false, made_at: '2026-01-01T00:00:00Z'}}}});
  });
  const {frame} = await piece(page);
  await expect(page.locator('#video-panel')).toBeVisible();
  await button(frame, 'The brown sample').click();
  await expect(page.locator('#original-title')).toHaveText('Original, page 1 of 3');
  await expect(page.locator('#video-panel')).toBeHidden();
  await expect(page.locator('#reader-video')).toHaveAttribute('aria-expanded', 'false');
  await page.locator('#reader-video').click();
  await expect(page.locator('#original-panel')).toBeHidden();
  await expect(page.locator('#video-panel')).toBeVisible();
  await button(frame, 'The brown sample').click();
  await expect(page.locator('#video-panel')).toBeHidden();
  await page.locator('#original-close').click();
  await expect(page.locator('#video-panel')).toBeVisible();
});

test('the words of the panel exist in English and in Vietnamese', async ({page}) => {
  await page.goto('/#new');
  const [en, vi] = await page.evaluate(() => ['en', 'vi'].map(language => Object.entries(ORIGINAL_TEXT[language]).map(([key, value]) => [key, typeof value])));
  expect(vi).toEqual(en);
});

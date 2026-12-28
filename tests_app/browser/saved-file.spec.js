// Change export-html-fixes: what the exported HTML file does on its own, opened from disk as a person who got it would.
const {test, expect} = require('@playwright/test');
const fs = require('node:fs');
const {pathToFileURL} = require('node:url');
const {long, makePiece, removeMade, watch} = require('./document-tools');

const PAPER = ['# Heat and water in roasted beans', 'Lan Tran and Minh Le', '## Abstract', long('The first bean', 6),
  '## 1. Introduction', long('A dry bean', 14), '## 2. Results', long('A warm bean', 24), '## 3. Conclusions', 'A bean loses water in a warm drum.'].join('\n\n');

test.afterEach(({page}) => removeMade(page));

/** The export of a piece as a file on disk. `change` edits the text of the file first. */
async function saved(page, testInfo, id, {release = false, change = text => text, name = 'saved.html'} = {}) {
  const answer = await page.request.get(`/api/generations/${id}/export${release ? '?release=true' : ''}`);
  expect(answer.ok()).toBe(true);
  const file = testInfo.outputPath(name);
  fs.writeFileSync(file, change(await answer.text()));
  return pathToFileURL(file).href;
}
const documentPiece = page => makePiece(page, {text: PAPER});

test('a file says that it is an AI summary, and names a video source with a link', async ({page}, testInfo) => {
  const errors = watch(page);
  const id = await documentPiece(page);
  await page.goto(await saved(page, testInfo, id));
  const line = page.locator('#overview .made-by');
  await expect(line).toContainText('AI summary made with Distill');
  await expect(line).toContainText('not the original');
  expect(await line.evaluate(node => node.nextElementSibling.tagName)).toBe('H1');
  const library = await (await page.request.get('/api/library')).json();
  const video = library.generations.find(item => item.title.startsWith('Reader interaction fixture'));
  await page.goto(await saved(page, testInfo, video.id, {name: 'video.html'}));
  await expect(page.locator('#overview .made-by a')).toHaveAttribute('href', /youtube\.com\/watch\?v=/);
  // The page inside the app is as before.
  await page.goto(`/api/generations/${id}/page`);
  await expect(page.locator('#chapter-notes')).toBeVisible();
  await expect(page.locator('.made-by')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('the box of caveats under the overview has a heading also in a release copy', async ({page}, testInfo) => {
  const id = await documentPiece(page);
  const unsure = text => text.replace(/"main_conclusion_status": "[a-z]+"/, '"main_conclusion_status": "uncertain"')
    .replace(/"main_conclusion_caveats": \[[^\]]*\]/, '"main_conclusion_caveats": ["The amounts are moderate ones."]');
  await page.goto(await saved(page, testInfo, id, {release: true, change: unsure}));
  const box = page.locator('#global-limitations > .caveat');
  await expect(box).toContainText('The amounts are moderate ones.');
  await expect(box.locator('strong')).toHaveText('A note on the overview');
});

test('print offers a summary or the full page', async ({page}, testInfo) => {
  const id = await documentPiece(page);
  await page.goto(await saved(page, testInfo, id));
  await page.evaluate(() => { window.printed = []; window.print = () => { window.printed.push(document.documentElement.classList.contains('print-short')); dispatchEvent(new Event('beforeprint')); }; });
  const menu = page.locator('.print-choice');
  await expect(menu).toBeHidden();
  await page.locator('#print-button').click();
  await expect(menu).toBeVisible();
  expect(await page.evaluate(() => window.printed)).toEqual([]);
  await menu.getByRole('button', {name: /^Summary/}).click();
  await expect(menu).toBeHidden();
  expect(await page.evaluate(() => window.printed)).toEqual([true]);
  await page.emulateMedia({media: 'print'});
  await expect(page.locator('#print-reference')).toBeHidden();
  await page.emulateMedia({media: 'screen'});
  await page.evaluate(() => dispatchEvent(new Event('afterprint')));
  await page.locator('#print-button').click();
  await menu.getByRole('button', {name: /^Full/}).click();
  expect(await page.evaluate(() => window.printed)).toEqual([true, false]);
  await page.emulateMedia({media: 'print'});
  await expect(page.locator('#print-reference')).toBeVisible();
});

test('after a jump to a passage, Back of the browser returns to the place and keeps the file open', async ({page}, testInfo) => {
  const errors = watch(page);
  const id = await documentPiece(page);
  await page.goto('about:blank');
  const url = await saved(page, testInfo, id);
  // A low window: the passage is far, so the page jumps there at once and does not glide, as on a long paper.
  await page.setViewportSize({width: 1280, height: 300});
  await page.goto(url);
  const link = page.locator('#overview a.inline-citation').first();
  await link.scrollIntoViewIfNeeded();
  const before = await page.evaluate(() => scrollY);
  await link.click();
  await expect.poll(() => page.evaluate(() => Boolean(document.activeElement.closest('[data-snippet-id]')))).toBe(true);
  // The passage opens in the right column and the text stays (change reading-focus).
  await expect(page.locator('.stop-texts.in-side')).toBeVisible();
  expect(await page.evaluate(() => scrollY)).toBe(before);
  await page.goBack();
  await expect(page.locator('.stop-texts.in-side')).toHaveCount(0);
  expect(await page.evaluate(() => scrollY)).toBe(before);
  // A narrow window has no right column: the page jumps, and Back returns.
  await page.setViewportSize({width: 700, height: 300});
  await link.scrollIntoViewIfNeeded();
  const narrow = await page.evaluate(() => scrollY);
  await link.click();
  await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(narrow + 200);
  await page.goBack();
  await expect.poll(() => page.evaluate(() => scrollY)).toBeLessThan(narrow + 60);
  expect(page.url().startsWith(url)).toBe(true);
  expect(errors).toEqual([]);
});

async function deckPiece(page) {
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  const title = `Saved deck ${Date.now()}`;
  await page.getByRole('button', {name: 'Lecture slides', exact: true}).click();
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles({name: 'saved.srt', mimeType: 'text/plain',
    buffer: Buffer.from(`1\n00:00:10,000 --> 00:00:15,000\nHeating affects reaction speed (${title}).\n\n2\n00:01:20,000 --> 00:01:25,000\nDevelopment time changes aroma.\n`)});
  await page.locator('#import-title').fill(title);
  await page.getByRole('button', {name: 'Create lecture slides'}).click();
  await expect(page.locator('#job-detail')).toContainText('Your lecture slides are ready.', {timeout: 20000});
  const library = await (await page.request.get('/api/library')).json();
  return library.generations.find(item => item.title === title).id;
}

test('a saved deck shows its bars near the edges, fits a chart on a phone and presents on a phone held sideways', async ({page, browser}, testInfo) => {
  const id = await deckPiece(page);
  const url = await saved(page, testInfo, id);
  await page.setViewportSize({width: 1280, height: 720});
  await page.goto(url);
  const bar = page.locator('.deck-bar');
  await page.mouse.move(600, 360);
  await page.mouse.move(640, 370);
  await expect(bar).toHaveCSS('opacity', '0');
  await page.mouse.move(640, 20);
  await expect(bar).toHaveCSS('opacity', '1');
  await page.mouse.move(640, 360);
  await expect(bar).toHaveCSS('opacity', '0');

  const phone = await browser.newContext({viewport: {width: 390, height: 844}, hasTouch: true, isMobile: true});
  const held = await phone.newPage();
  await held.goto(url);
  // A chart with its table of values, as the renderer draws one: the two stand under each other on a narrow screen.
  const widths = await held.evaluate(() => {
    const chart = document.createElement('div');
    chart.className = 'data-chart';
    chart.dataset.valueGrid = 'true';
    chart.innerHTML = '<section class="chart-panel"><div class="chart-plot">plot</div><div class="chart-slide-values"><table class="chart-compact-table"><tr><th>1</th><td>a long value 123.456</td></tr></table></div></section>';
    document.querySelector('.slide-content').append(chart);
    return [chart.querySelector('.chart-plot').getBoundingClientRect().width, chart.getBoundingClientRect().width];
  });
  expect(widths[0]).toBeGreaterThan(widths[1] * 0.9);
  await expect(held.locator('.deck-nav')).toBeHidden();
  await held.setViewportSize({width: 750, height: 342});
  await expect(held.locator('.deck-nav')).toHaveCount(1);
  await expect(held.locator('.slide-frame:visible')).toHaveCount(1);
  await expect(held.locator('#counter')).toHaveText(/^1 \/ /);
  await phone.close();
});

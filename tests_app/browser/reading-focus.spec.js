// Change reading-focus: reading without distraction. The notes of a text (where it stands, its quotes) wait in the margin
// until the person asks for them, or stay when pinned. The words of the original look unlike the words Distill wrote. A
// claim of the study itself carries no label; a claim of another kind does.
const fs = require('node:fs');
const {test, expect} = require('@playwright/test');
const {watch} = require('./document-tools');

const made = [];
async function digestPiece(page) {
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  const id = await page.evaluate(async () => (await (await fetch('/api/_test/digest-piece', {method: 'POST', headers: {'x-distill': token, 'Content-Type': 'application/json'}, body: JSON.stringify({digest: 'whole'})})).json()).generation_id);
  expect(id).toBeTruthy();
  made.push(id);
  return id;
}
test.afterEach(async ({page}) => {
  if (!made.length) return;
  await page.goto('/#new');
  await page.evaluate(async ids => { for (const id of ids) await fetch(`/api/generations/${id}`, {method: 'DELETE', headers: {'x-distill': token}}); }, made.splice(0));
});

const reading = id => `/api/generations/${id}/page/reading`;
const opacity = locator => locator.evaluate(node => { let value = 1; for (let at = node; at; at = at.parentElement) value *= Number(getComputedStyle(at).opacity); return value; });
const idea = (page, name) => page.locator(`.note-idea[data-idea="${name}"]`);

test('notes wait in the margin until the person points at the text', async ({page}) => {
  const errors = watch(page);
  await page.setViewportSize({width: 1440, height: 900});
  await page.goto(reading(await digestPiece(page)));
  const colour = idea(page, 'u_colour'), where = colour.locator('.digest-meta .source-link'), summary = colour.locator('.note-summary');
  await expect(summary).toBeVisible();
  await page.mouse.move(2, 2);
  await expect.poll(() => opacity(where)).toBe(0);
  const text = await summary.boundingBox(), note = await where.boundingBox();
  expect(note.x).toBeGreaterThanOrEqual(text.x + text.width);
  await summary.hover();
  await expect.poll(() => opacity(where)).toBe(1);
  // The keyboard reaches them too.
  await page.mouse.move(2, 2);
  await expect.poll(() => opacity(where)).toBe(0);
  await colour.locator('.quotes-button').focus();
  await expect.poll(() => opacity(where)).toBe(1);
  // Opened quotes stay with their note.
  await colour.locator('.quotes-button').click();
  await page.locator('body').click({position: {x: 2, y: 2}});
  await page.mouse.move(2, 2);
  await expect.poll(() => opacity(where)).toBe(1);
  expect(errors).toEqual([]);
});

test('every note of a stop stands inside the window, the card of the paper too', async ({page}) => {
  const id = await digestPiece(page);
  for (const width of [1440, 1280, 1180]) {
    await page.setViewportSize({width, height: 900});
    await page.goto(reading(id));
    await expect(idea(page, 'u_colour')).toBeAttached();
    const out = await page.evaluate(() => [...document.querySelectorAll('#chapter-notes .digest-meta')].filter(node => node.getClientRects().length).filter(node => node.getBoundingClientRect().right > document.documentElement.clientWidth).length);
    expect(out, `at ${width} px`).toBe(0);
  }
});

test('a claim of the study carries no label, another kind of claim always does', async ({page}) => {
  await page.setViewportSize({width: 1440, height: 900});
  await page.goto(reading(await digestPiece(page)));
  await expect(idea(page, 'u_colour').locator('.claim-mark')).toBeHidden();
  await page.locator('.depth input').last().check({force: true});
  const other = idea(page, 'u_apple').locator('.claim-mark');
  await other.scrollIntoViewIfNeeded();
  await page.mouse.move(2, 2);
  await expect(other).toBeVisible();
  await expect.poll(() => opacity(other)).toBe(1);
});

test('the words of the original look unlike the words Distill wrote, and the page says which is which', async ({page}) => {
  await page.goto(reading(await digestPiece(page)));
  await expect(page.locator('.focus-legend')).toContainText('Chữ gốc');
  const colour = idea(page, 'u_colour');
  await colour.locator('.quotes-button').click();
  const look = locator => locator.evaluate(node => { const style = getComputedStyle(node); return {font: style.fontFamily, back: style.backgroundColor, ink: style.color}; });
  const quote = await look(colour.locator('.note-quotes blockquote').first()), ours = await look(colour.locator('.note-summary'));
  expect(quote.font).not.toBe(ours.font);
  expect(quote.ink).not.toBe(ours.ink);
  expect(quote.back).not.toBe(ours.back);
});

test('the quote button says what it opens', async ({page}) => {
  await page.goto(reading(await digestPiece(page)));
  await expect(idea(page, 'u_colour').locator('.quotes-button')).toHaveText(/^Xem câu gốc/);
});

test('pinned notes stay in view, and the app keeps the choice', async ({page}) => {
  await page.setViewportSize({width: 1440, height: 900});
  const id = await digestPiece(page);
  await page.goto(`/#reader/${id}`);
  const frame = page.frameLocator('#reader-frame'), where = frame.locator('.note-idea[data-idea="u_colour"] .digest-meta .source-link');
  await expect(where).toBeAttached();
  await frame.getByRole('radio', {name: 'Luôn hiện'}).check({force: true});
  await page.mouse.move(2, 2);
  await expect.poll(() => opacity(where)).toBe(1);
  await page.reload();
  await expect(frame.getByRole('radio', {name: 'Luôn hiện'})).toBeChecked();
  await expect.poll(() => opacity(where)).toBe(1);
  await frame.getByRole('radio', {name: 'Khi rê chuột'}).check({force: true});
  await page.mouse.move(2, 2);
  await expect.poll(() => opacity(where)).toBe(0);
});

test('the choice of the notes stands at the right, above the notes, and stays while reading', async ({page}) => {
  await page.setViewportSize({width: 1440, height: 900});
  await page.goto(reading(await digestPiece(page)));
  const choice = page.locator('.focus-notes'), summary = idea(page, 'u_colour').locator('.note-summary');
  await expect(choice).toBeVisible();
  const at = await choice.boundingBox(), text = await summary.boundingBox();
  expect(at.x).toBeGreaterThanOrEqual(text.x + text.width);
  expect(at.x + at.width).toBeLessThanOrEqual(1440);
  // It covers no text of the overview, and it is still there at the end of the page.
  const title = await page.locator('#overview h1').boundingBox();
  expect(title.x + title.width).toBeLessThanOrEqual(at.x);
  await page.evaluate(() => window.scrollTo({top: document.body.scrollHeight / 2, behavior: 'instant'}));
  await expect(choice).toBeInViewport({ratio: 1});
  // The other views are two columns wide and keep their width: the choice steps aside for them.
  const views = page.locator('.learning-layout');
  expect((await views.boundingBox()).width).toBeGreaterThan(700);
  await views.evaluate(node => node.scrollIntoView({block: 'start', behavior: 'instant'}));
  await expect(choice).toBeHidden();
  await page.evaluate(() => window.scrollTo({top: 0, behavior: 'instant'}));
  await expect(choice).toBeVisible();
  // A narrow window has no right column: the choice goes back under the reading level.
  await page.setViewportSize({width: 700, height: 900});
  await expect.poll(() => choice.evaluate(node => Boolean(node.closest('.focus-side-holder')))).toBe(false);
});

test('the original words take the place of the notes, move nothing, and give the place back', async ({page}) => {
  const errors = watch(page);
  await page.setViewportSize({width: 1440, height: 900});
  await page.goto(reading(await digestPiece(page)));
  const colour = idea(page, 'u_colour'), summary = colour.locator('.note-summary'), quotes = colour.locator('.note-quotes'), choice = page.locator('.focus-notes');
  const place = () => page.evaluate(() => [...document.querySelectorAll('.route,.note-idea,.note-summary')].map(node => { const box = node.getBoundingClientRect(); return [box.x, box.y + scrollY, box.width, box.height].map(Math.round).join(); }));
  await summary.scrollIntoViewIfNeeded();
  await summary.hover();
  const before = await place();
  await colour.locator('.quotes-button').click();
  await expect(quotes.locator('blockquote').first()).toBeVisible();
  expect(await place()).toEqual(before);
  const text = await summary.boundingBox(), side = await quotes.boundingBox();
  expect(side.x).toBeGreaterThanOrEqual(text.x + text.width);
  expect(side.x + side.width).toBeLessThanOrEqual(1440);
  // The cross gives the place back.
  await quotes.getByRole('button', {name: 'Đóng bản gốc'}).click();
  await expect(quotes).toBeHidden();
  await expect(colour.locator('.quotes-button')).toHaveAttribute('aria-expanded', 'false');
  await expect(choice).toBeVisible();
  expect(await place()).toEqual(before);
  // So does Escape, and reading on.
  await colour.locator('.quotes-button').click();
  await expect(quotes).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(quotes).toBeHidden();
  await colour.locator('.quotes-button').click();
  await expect(quotes).toBeVisible();
  await page.evaluate(() => window.scrollTo({top: document.body.scrollHeight, behavior: 'instant'}));
  await expect(quotes).toBeHidden();
  expect(errors).toEqual([]);
});

test('the main column holds only the text of Distill; the original of a section opens at the right', async ({page}) => {
  const errors = watch(page);
  await page.setViewportSize({width: 1440, height: 900});
  await page.goto(reading(await digestPiece(page)));
  await expect(page.locator('.stop-texts:has(details)')).not.toHaveCount(0);
  await expect(page.locator('.stop-texts.to-side:visible')).toHaveCount(0);
  const colour = idea(page, 'u_colour'), stop = page.locator('.chapter-note', {has: colour}), texts = stop.locator('.stop-texts'), source = stop.locator('.side-source');
  await source.click();
  await expect(texts.locator('.source-row p').first()).toBeVisible();
  const text = await colour.locator('.note-summary').boundingBox(), side = await texts.boundingBox();
  expect(side.x).toBeGreaterThanOrEqual(text.x + text.width);
  await texts.getByRole('button', {name: 'Đóng bản gốc'}).click();
  await expect(texts).toBeHidden();
  await expect(source).toBeFocused();
  // From a quote to its place in the section: the column changes, the text stays.
  await colour.locator('.quotes-button').click();
  const before = await page.evaluate(() => scrollY);
  await colour.locator('.note-quotes').getByRole('button', {name: 'Xem câu này trong mục'}).first().click();
  await expect(page.locator('.stop-texts.in-side .source-row.highlight').first()).toBeInViewport();
  await expect(colour.locator('.note-quotes')).toBeHidden();
  expect(await page.evaluate(() => scrollY)).toBe(before);
  await page.keyboard.press('Escape');
  await expect(page.locator('.in-side')).toHaveCount(0);
  await expect(page.locator('.stop-texts details[open]')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('a narrow window puts the notes under the text', async ({page}) => {
  await page.setViewportSize({width: 700, height: 900});
  await page.goto(reading(await digestPiece(page)));
  const colour = idea(page, 'u_colour'), summary = colour.locator('.note-summary'), where = colour.locator('.digest-meta .source-link');
  await summary.hover();
  await expect.poll(() => opacity(where)).toBe(1);
  const text = await summary.boundingBox(), note = await where.boundingBox();
  expect(note.y).toBeGreaterThanOrEqual(text.y + text.height - 1);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
});

test('the exported file reads the same way, and the saved page is as it was', async ({page}, info) => {
  const errors = watch(page);
  await page.setViewportSize({width: 1440, height: 900});
  const id = await digestPiece(page);
  const file = info.outputPath('page.html');
  fs.writeFileSync(file, await (await page.request.get(`/api/generations/${id}/export`)).text());
  await page.goto(`file:///${file.replace(/\\/g, '/')}`);
  const where = idea(page, 'u_colour').locator('.digest-meta .source-link');
  await expect(where).toBeAttached();
  await page.mouse.move(2, 2);
  await expect.poll(() => opacity(where)).toBe(0);
  await expect(idea(page, 'u_colour').locator('.claim-mark')).toBeHidden();
  await expect(page.locator('.focus-legend')).toBeVisible();
  // On paper nothing can be pointed at: the notes are printed.
  await page.emulateMedia({media: 'print'});
  await expect.poll(() => opacity(where)).toBe(1);
  await page.emulateMedia({media: 'screen'});
  await page.goto(`/api/generations/${id}/page`);
  await expect(idea(page, 'u_colour').locator('.claim-mark')).toBeVisible();
  await expect(idea(page, 'u_colour').locator('.quotes-button')).not.toHaveText(/Xem câu gốc/);
  expect(errors).toEqual([]);
});

test('a page without a route keeps one width, has the choice on its notes and the boxes about the source at its end', async ({page}) => {
  const errors = watch(page);
  await page.setViewportSize({width: 1500, height: 900});
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  const library = await (await page.request.get('/api/library')).json();
  await page.goto(reading(library.generations.find(item => item.title === 'Coffee process figures').id));
  await expect(page.locator('#chapter-notes')).toBeVisible();
  const widths = await page.locator('#visuals > .visual-section').evaluateAll(list => [...new Set(list.map(node => Math.round(node.getBoundingClientRect().width)))]);
  expect(widths).toHaveLength(1);
  await expect(page.locator('.section-tools:not(.mode-toggle) > button:visible')).toHaveCount(0);
  await expect(page.locator('#chapter-notes .focus-notes')).toBeVisible();
  await expect(page.locator('#reader > #source-browser ~ .limitation-box')).toHaveCount(2);
  expect(errors).toEqual([]);
});

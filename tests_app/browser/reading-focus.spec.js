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
  await expect(idea(page, 'u_colour').locator('.quotes-button')).toHaveText(/^Xem nguyên văn/);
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
  await expect(idea(page, 'u_colour').locator('.quotes-button')).not.toHaveText(/Xem nguyên văn/);
  expect(errors).toEqual([]);
});

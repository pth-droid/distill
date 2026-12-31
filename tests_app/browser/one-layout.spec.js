// Change one-layout: a page made from a recording or a video reads in the layout of a page made from a document. The chapters
// are the route at the left, the chapter notes come before the drawings, and the words of the original open at the right.
const fs = require('node:fs');
const {pathToFileURL} = require('node:url');
const {test, expect} = require('@playwright/test');
const {noSideways, watch} = require('./document-tools');

async function open(page, width) {
  await page.setViewportSize({width, height: 900});
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  const library = await (await page.request.get('/api/library')).json();
  const id = library.generations.find(item => item.title === 'Coffee process figures').id;
  await page.goto(`/api/generations/${id}/page/reading`);
  await expect(page.locator('main.has-route')).toBeVisible();
}
const inSide = page => page.locator('.stop-texts.in-side');

test('a wide window: route, notes before drawings, the original at the right', async ({page}) => {
  const errors = watch(page);
  await open(page, 1500);
  const chapters = page.locator('#chapter-notes .chapter-note'), links = page.locator('.route-stop .route-link');
  await expect(links).toHaveCount(await chapters.count());
  await expect(links.nth(1).locator('small')).toHaveText('5:00');
  expect(await page.evaluate(() => Boolean(document.getElementById('chapter-notes').compareDocumentPosition(document.getElementById('visuals')) & Node.DOCUMENT_POSITION_FOLLOWING))).toBe(true);
  await expect(page.locator('#view-nav a[href="#chapter-notes"]')).toHaveCount(0);
  await expect(page.locator('.focus-side-holder .focus-notes')).toBeVisible();
  await expect(page.locator('.route-column > #source-browser ~ .limitation-box')).toHaveCount(2);
  await expect(page.locator('.section-tools:not(.mode-toggle) > button:visible')).toHaveCount(0);
  expect(await noSideways(page)).toBeLessThanOrEqual(0);

  await links.nth(1).click();
  await expect(page.locator('.route-stop.here')).toHaveCount(1);
  await expect(page.locator('#chapter-2 .chapter-head h3')).toBeInViewport();

  // The button beside a chapter's name opens its words; it is still there after another level of detail.
  await page.locator('#chapter-notes .mode-toggle button').first().click();
  await expect(page.locator('.side-source')).toHaveCount(await chapters.count());
  await page.locator('#chapter-2 .side-source').click();
  await expect(inSide(page).locator('.side-quotes-head')).toContainText(/transcript|Lời gốc/);
  await expect(inSide(page).locator('.source-row').first()).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(inSide(page)).toHaveCount(0);

  // A time in the notes opens the words at that place, and the page stays where it is.
  const citation = page.locator('#chapter-2 .note-idea .inline-citation').first(), before = await page.evaluate(() => scrollY);
  await citation.evaluate(node => node.click());
  await expect(inSide(page).locator('.app-found')).toBeInViewport();
  expect(Math.abs(await page.evaluate(() => scrollY) - before)).toBeLessThan(5);
  await expect(page.locator('#source-browser')).not.toHaveAttribute('open', '');

  // An idea opens the panel under the chapters, and the panel leads back.
  await page.keyboard.press('Escape');
  const idea = page.locator('#chapter-1 .note-idea-title').first();
  await idea.click();
  await expect(page.locator('#detail-panel .back-link')).toBeInViewport();
  await page.locator('#detail-panel .back-link').click();
  await expect(idea).toBeFocused();
  expect(errors).toEqual([]);
});

test('a narrow window: the route is a bar at the top and the words open under their chapter', async ({page}) => {
  const errors = watch(page);
  await open(page, 390);
  await expect(page.locator('.route-bar')).toBeVisible();
  expect(await noSideways(page)).toBeLessThanOrEqual(0);
  await page.locator('.route-bar').click();
  await page.locator('.route-stop .route-link').nth(1).click();
  await expect(page.locator('#chapter-2 .chapter-head h3')).toBeInViewport();
  await page.locator('#chapter-2 .source-text > summary').click();
  await expect(page.locator('#chapter-2 .stop-texts .source-row').first()).toBeVisible();
  await page.locator('#chapter-2 .source-text > summary').click();
  // A time in the notes opens the words under its chapter, and "Back" returns to the note.
  await page.locator('#chapter-2 .note-idea .inline-citation').first().evaluate(node => { node.scrollIntoView({block: 'start', behavior: 'instant'}); node.click(); });
  await expect(page.locator('#chapter-2 .stop-texts .app-found')).toBeInViewport();
  await expect(page.locator('#source-browser')).not.toHaveAttribute('open', '');
  expect(await noSideways(page)).toBeLessThanOrEqual(0);
  expect(errors).toEqual([]);
});

test('the exported file has the same layout', async ({page}, info) => {
  const errors = watch(page);
  await open(page, 1500);
  const exported = page.url().replace('/page/reading', '/export');
  const answer = await page.request.get(exported);
  expect(answer.ok()).toBe(true);
  // Opened as a person opens it: from the disk.
  const file = info.outputPath('piece.html');
  fs.writeFileSync(file, await answer.text());
  await page.goto(pathToFileURL(file).href);
  await expect(page.locator('main.has-route .route-stop').first()).toBeVisible();
  await expect(page.locator('.focus-side-holder .focus-notes')).toBeVisible();
  expect(errors).toEqual([]);
});

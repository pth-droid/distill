const {test, expect} = require('@playwright/test');
const fs = require('node:fs');
const path = require('node:path');
const {pathToFileURL} = require('node:url');

// Change front-summary: a deck opens with its short version, then its chapters. The browser server writes these decks
// before the suite starts (engine/src/test_pages.rs, write_front_summary): the coffee piece, invented text.
// FRONT_SHOTS is a folder where the first test keeps a screenshot of each slide. It is not set in a normal run.
const DIR = path.resolve('.feasibility/front-summary');
const fixture = name => pathToFileURL(path.join(DIR, `${name}.html`)).href;
const SHOTS = process.env.FRONT_SHOTS || '';

function watch(page) {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  return errors;
}

test('the deck goes from the question to the answer, and every slide fits', async ({page}) => {
  const errors = watch(page);
  await page.setViewportSize({width: 1280, height: 720});
  for (const name of ['deck', 'deck-en', 'deck-long']) {
    await page.goto(fixture(name));
    const kinds = await page.locator('.slide').evaluateAll(slides => slides.map(slide => slide.className.match(/kind-(\w+)/)[1]));
    expect(kinds).toEqual(['title', 'question', 'points', 'stats', 'columns', 'stats', 'agenda', 'divider', 'points', 'divider', 'points', 'recap', 'limits']);
    for (let number = 1; number <= kinds.length; number += 1) {
      await page.evaluate(n => { location.hash = `#slide-${n}`; }, number);
      const slide = page.locator(`#slide-${number}`);
      await expect(slide).toHaveClass(/is-current/);
      expect(await slide.locator('.slide').evaluate(node => node.classList.contains('cut')), `${name} slide ${number} is cut`).toBe(false);
      if (SHOTS) {
        fs.mkdirSync(SHOTS, {recursive: true});
        await page.waitForTimeout(700);
        await page.screenshot({path: path.join(SHOTS, `${name}-${String(number).padStart(2, '0')}.png`)});
      }
    }
  }
  expect(errors).toEqual([]);
});

test('the agenda after the short version says in its notes that one may stop there', async ({page}) => {
  await page.goto(fixture('deck'));
  const agenda = page.locator('.slide-frame:has(.kind-agenda)');
  await expect(agenda).toHaveAttribute('id', 'slide-7');
  await expect(agenda.locator('h2')).toHaveText('Phần chi tiết');
  await expect(agenda.locator('.notes')).toContainText('bạn có thể dừng ở đây');
  await expect(agenda.locator('.slide')).not.toContainText('dừng ở đây');
  await page.goto(fixture('deck-en'));
  await expect(agenda.locator('h2')).toHaveText('The details');
  await expect(agenda.locator('.notes')).toContainText('you can stop here');
});

test('the editor names the short version, and counts the parts as the audience does', async ({page}) => {
  await page.setViewportSize({width: 1280, height: 720});
  await page.goto(fixture('deck-edit'));
  const label = page.locator('.edit-shell, body').getByText(/^Slide \d+ · |^Part \d+ divider$/).first();
  const at = async number => { await page.evaluate(n => { location.hash = `#slide-${n}`; }, number); };
  await at(3);
  await expect(label).toHaveText('Slide 3 · summary');
  await at(8);
  await expect(label).toHaveText('Part 1 divider');
  await at(9);
  await expect(label).toHaveText('Slide 9 · part 1');
  await at(11);
  await expect(label).toHaveText('Slide 11 · part 2');
});

// The app around a deck: the page of a made deck is answered with the fixture, so the dialog sees a real deck message.
async function openWith(page, name) {
  const deck = fs.readFileSync(path.join(DIR, `${name}.html`), 'utf8');
  await page.route(/\/api\/generations\/[^/]+\/page/, route => route.fulfill({contentType: 'text/html; charset=utf-8', body: deck}));
  await page.goto('/#library');
  await expect(page.locator('.page-card').first()).toBeVisible();
  await page.evaluate(() => openPage(state.library[0].id, true));
  await expect(page.frameLocator('#reader-frame').locator('#counter')).toContainText('1 / ');
}

test('Export offers the short version of a deck that has one, and asks for it by name', async ({page}) => {
  await openWith(page, 'deck-hidden');
  await page.locator('#reader-export').click();
  const dialog = page.locator('#export-dialog'), short = dialog.getByRole('radio', {name: 'The short version: slides 1 to 5, and the slide with limits and source'});
  await expect(short).toBeVisible();
  let asked = '';
  await page.route(/\/slides\/export\?/, route => { asked = route.request().url(); return route.fulfill({contentType: 'application/pdf', headers: {'content-disposition': 'attachment; filename="x-summary.pdf"'}, body: '%PDF-1.4'}); });
  await short.check();
  const wait = page.waitForEvent('download');
  await page.locator('#export-go').click();
  expect((await wait).suggestedFilename()).toBe('x-summary.pdf');
  expect(new URL(asked).searchParams.get('slide')).toBe('summary');
});

test('a deck without a short version does not offer it, also after one that has it', async ({page}) => {
  await openWith(page, 'deck');
  await page.locator('#reader-export').click();
  await page.locator('#export-dialog').getByRole('radio', {name: /The short version/}).check();
  await page.locator('#export-cancel').click();
  await page.unroute(/\/api\/generations\/[^/]+\/page/);
  const plain = fs.readFileSync(path.resolve('.feasibility/review-notes/deck.html'), 'utf8');
  await page.route(/\/api\/generations\/[^/]+\/page/, route => route.fulfill({contentType: 'text/html; charset=utf-8', body: plain}));
  await page.evaluate(() => openPage(state.library[0].id, true));
  await expect(page.frameLocator('#reader-frame').locator('.kind-objectives')).toHaveCount(1);
  await page.locator('#reader-export').click();
  await expect(page.locator('#export-summary-row')).toBeHidden();
  await expect(page.locator('[name="export-slide"][value="current"]')).toBeChecked();
});

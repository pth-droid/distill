const {test, expect} = require('@playwright/test');

const srt = '1\n00:00:10,000 --> 00:00:15,000\nHeating affects reaction speed.\n\n2\n00:01:20,000 --> 00:01:25,000\nDevelopment time changes aroma.\n';

// One lecture made through the app, shared by the tests below.
async function lectureId(page) {
  const title = `Deck chrome ${Date.now()}`;
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  await page.getByRole('button', {name: 'Lecture slides', exact: true}).click();
  await page.getByRole('button', {name: 'Transcript file', exact: true}).click();
  await page.locator('#source-file').setInputFiles({name: 'deck.srt', mimeType: 'text/plain', buffer: Buffer.from(srt.replace('Heating', `Heating (${title})`))});
  await page.locator('#import-title').fill(title);
  await page.getByRole('button', {name: 'Create lecture slides'}).click();
  await expect(page.locator('#job-detail')).toContainText('Your lecture slides are ready.', {timeout: 20000});
  const library = await (await page.request.get('/api/library')).json();
  return library.generations.find(item => item.title === title || item.metadata?.title === title)?.id
    ?? library.generations.find(item => item.metadata?.output_format === 'lecture').id;
}

test('presenting: the bars float over a full-window slide and fade out after 5 s at rest', async ({page}) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const id = await lectureId(page);
  await page.setViewportSize({width: 1600, height: 900});
  await page.clock.install();
  await page.goto(`/api/generations/${id}/page`);
  const root = page.locator('html'), bar = page.locator('.deck-bar'), nav = page.locator('.deck-nav');
  await expect(root).toHaveClass(/chrome-auto/);
  await expect(bar).toHaveCSS('opacity', '1');
  // The slide takes the whole window, edge to edge.
  const box = await page.locator('.slide-frame.is-current .slide-box').boundingBox();
  expect([Math.round(box.width), Math.round(box.height)]).toEqual([1600, 900]);
  await page.clock.runFor(4000);
  await expect(root).not.toHaveClass(/chrome-hidden/);
  await page.clock.runFor(1100);
  await expect(root).toHaveClass(/chrome-hidden/);
  await expect(bar).toHaveCSS('opacity', '0');
  await expect(nav).toHaveCSS('opacity', '0');
  // Going on with the keyboard keeps the screen clean; moving the pointer brings the bars back.
  await page.keyboard.press('ArrowRight');
  await expect(root).toHaveClass(/chrome-hidden/);
  await page.mouse.move(400, 400);
  await page.mouse.move(420, 420);
  await expect(root).not.toHaveClass(/chrome-hidden/);
  await expect(bar).toHaveCSS('opacity', '1');
  // A pointer resting on a bar keeps the bars.
  await page.mouse.move(800, 15);
  await page.clock.runFor(6000);
  await expect(root).not.toHaveClass(/chrome-hidden/);
  // Presenter notes keep the bars fixed in place.
  await page.locator('#notes-toggle').click();
  await expect(root).not.toHaveClass(/chrome-auto/);
  await page.locator('#notes-toggle').click();
  await expect(root).toHaveClass(/chrome-auto/);
  expect(errors).toEqual([]);
});

test('slide editor: rail thumbnails stay inside their card when the column narrows', async ({page}) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const id = await lectureId(page);
  await page.setViewportSize({width: 1400, height: 900});
  await page.goto(`/api/generations/${id}/slides/edit`);
  await expect(page.locator('.rail-shot .slide').first()).toBeVisible();
  await expect(page.locator('html')).not.toHaveClass(/chrome-auto/);
  // A wide slide number (a look's mono type, or a scroll bar) narrows the thumbnail column.
  await page.addStyleTag({content: '.rail-number{font-size:1.2rem!important;letter-spacing:.2em!important}'});
  await expect.poll(() => page.evaluate(() => [...document.querySelectorAll('.rail-open')].every(open => {
    const card = open.getBoundingClientRect(), shot = open.querySelector('.rail-shot').getBoundingClientRect();
    const slide = open.querySelector('.rail-shot .slide').getBoundingClientRect();
    return shot.right <= card.right - 2 + .5 && Math.abs(slide.width - shot.width) < 2.5;
  }))).toBe(true);
  expect(errors).toEqual([]);
});

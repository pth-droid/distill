const {test, expect} = require('@playwright/test');

// T1 of docs/changes/slide-editing.md: remove a slide's title (AC-S1) and blocks (AC-S2), and give one deck another look (AC-S3).
const srt = '1\n00:00:10,000 --> 00:00:15,000\nHeating affects reaction speed.\n\n2\n00:01:20,000 --> 00:01:25,000\nDevelopment time changes aroma.\n';

async function openDeck(page, name) {
  const title = `${name} ${Date.now()}`;
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  await page.getByRole('button', {name: 'Lecture slides', exact: true}).click();
  await page.getByRole('button', {name: 'Transcript file', exact: true}).click();
  await page.locator('#source-file').setInputFiles({name: 'remove.srt', mimeType: 'text/plain', buffer: Buffer.from(srt.replace('Heating', `Heating (${title})`))});
  await page.locator('#import-title').fill(title);
  await page.getByRole('button', {name: 'Create lecture slides'}).click();
  await expect(page.locator('#job-detail')).toContainText('Your lecture slides are ready.', {timeout: 20000});
  await page.getByRole('button', {name: 'Present lecture slides'}).click();
  return page.frameLocator('#reader-frame');
}

test('edit slides: remove blocks and a title, put one back, and save; the rest re-arranges', async ({page}) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const deck = await openDeck(page, 'Remove deck');
  const status = page.locator('#edit-status'), save = page.getByRole('button', {name: 'Save changes'});
  await expect(deck.locator('#counter')).toHaveText('1 / 7');
  for (let step = 0; step < 3; step++) await deck.locator('#next').click();
  await expect(page.locator('#reader-look')).toBeVisible();
  await page.getByRole('button', {name: 'Edit slides'}).click();
  await expect(deck.locator('html')).toHaveClass(/editing/);
  await expect(page.locator('#reader-look')).toBeHidden();
  const slide = deck.locator('.slide-frame.is-current');
  const heading = (await slide.locator('h2').textContent()).trim();
  const controls = slide.locator('.edit-remove');
  await expect(controls).toHaveCount(2);
  // Labels follow the deck's language (this deck is Vietnamese).
  await expect(controls.first()).toHaveAttribute('aria-label', 'Xoá ý này');
  // Two objectives are all the deck may keep, so they offer no control.
  await expect(deck.locator('[data-remove^="objectives."]')).toHaveCount(0);

  // A remove control is a toggle: pressed, its block fades and is struck through; Esc on it puts the block back.
  await controls.first().focus();
  await page.keyboard.press('Enter');
  await expect(controls.first()).toHaveAttribute('aria-pressed', 'true');
  await expect(controls.first()).toHaveAttribute('aria-label', 'Giữ lại ý này');
  await expect(slide.locator('.slide-content .removed')).toHaveCount(1);
  await expect(status).toHaveText('1 change not saved yet.');
  await expect(save).toBeEnabled();
  await page.keyboard.press('Escape');
  await expect(controls.first()).toHaveAttribute('aria-pressed', 'false');
  await expect(slide.locator('.slide-content .removed')).toHaveCount(0);
  await expect(status).toHaveText(/^Click a text on a slide/);
  await expect(save).toBeDisabled();

  // Removing every point would break the slide, so it says so at once and cannot be saved.
  await controls.first().click();
  await controls.last().click();
  await expect(status).toHaveText('Slide 4: a slide needs at least one point. Delete the whole slide instead.');
  await expect(status).toHaveClass(/error/);
  await expect(save).toBeDisabled();
  await controls.last().click();
  await expect(status).toHaveText('1 change not saved yet.');

  // The title goes from the slide tools, by keyboard; it still names the slide.
  const titleTool = deck.getByRole('button', {name: 'Remove title'});
  await titleTool.focus();
  await page.keyboard.press('Space');
  await expect(deck.locator('.tool-title')).toHaveAttribute('aria-pressed', 'true');
  await expect(deck.locator('.tool-title')).toHaveText('Show title');
  await expect(slide.locator('h2')).toHaveClass(/title-removed/);
  await expect(status).toHaveText('2 changes not saved yet.');
  await save.click();
  await expect(page.locator('#notice')).toHaveText('Slides saved.');

  // The deck is drawn again from what is left: slide 4 has no heading but is still named, and one point.
  await expect(page.locator('#edit-bar')).toBeHidden();
  await expect(deck.locator('#counter')).toHaveText('4 / 7');
  const fourth = deck.locator('.slide-frame').nth(3);
  await expect(fourth.locator('h2')).toHaveCount(0);
  await expect(fourth.locator('.slide')).toHaveClass(/untitled/);
  await expect(fourth).toHaveAttribute('aria-label', `4 / 7: ${heading}`);
  await expect(fourth.locator('.slide-content li, .slide-content .col')).toHaveCount(1);
  await expect(deck.locator('#outline')).toContainText(heading);

  // Edit mode opens with the title ready to bring back; Undo brings back the title and the point.
  await page.getByRole('button', {name: 'Edit slides'}).click();
  await expect(deck.locator('html')).toHaveClass(/editing/);
  await expect(deck.locator('.tool-title')).toHaveAttribute('aria-pressed', 'true');
  await expect(deck.locator('.slide-frame.is-current h2')).toHaveClass(/title-hidden/);
  await deck.getByRole('button', {name: /^Undo/}).click();
  await expect(page.locator('#notice')).toHaveText('Undone.');
  await expect(deck.locator('.tool-title')).toHaveAttribute('aria-pressed', 'false');
  await expect(deck.locator('.slide-frame.is-current .edit-remove')).toHaveCount(2);
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  expect(errors).toEqual([]);
});

test('deck look: the Look dialog shows the deck in another look and keeps the slide in view', async ({page}) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const deck = await openDeck(page, 'Look deck');
  await deck.locator('#next').click();
  await deck.locator('#next').click();
  await expect(deck.locator('#counter')).toHaveText('3 / 7');
  await page.getByRole('button', {name: 'Look', exact: true}).click();
  const dialog = page.locator('#deck-look-dialog');
  await expect(dialog).toBeVisible();
  await expect(dialog.locator('[data-deck-look]')).toHaveCount(7);
  // The deck's look is pressed and takes focus.
  const pressed = dialog.locator('[data-deck-look][aria-pressed=true]');
  await expect(pressed).toHaveAttribute('data-deck-look', 'forest');
  await expect(pressed).toBeFocused();
  await dialog.getByRole('button', {name: /Navy and ivory/}).click();
  await expect(dialog.locator('[data-deck-look="navy"]')).toHaveAttribute('aria-pressed', 'true');
  await dialog.getByRole('button', {name: 'Use this look'}).click();
  await expect(page.locator('#notice')).toHaveText('These slides now show in Navy and ivory.');
  await expect(dialog).toBeHidden();
  await expect(deck.locator('html')).toHaveAttribute('data-look', 'navy');
  await expect(deck.locator('#counter')).toHaveText('3 / 7');
  // Edit mode opens in the deck's look too.
  await page.getByRole('button', {name: 'Edit slides'}).click();
  await expect(deck.locator('html')).toHaveClass(/editing/);
  await expect(deck.locator('html')).toHaveAttribute('data-look', 'navy');
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  // Cancel leaves the look unchanged.
  await page.getByRole('button', {name: 'Look', exact: true}).click();
  await expect(dialog.locator('[data-deck-look][aria-pressed=true]')).toHaveAttribute('data-deck-look', 'navy');
  await dialog.getByRole('button', {name: 'Cancel'}).click();
  await expect(dialog).toBeHidden();
  expect(errors).toEqual([]);
});

const {test, expect} = require('@playwright/test');

// T2 of docs/changes/slide-editing.md: insert bars (AC-S4), a blank slide from a template (AC-S5) and slides written by
// the AI (AC-S6). The fixture provider answers the AI: one points slide per paragraph of the content.
const srt = '1\n00:00:10,000 --> 00:00:15,000\nHeating affects reaction speed.\n\n2\n00:01:20,000 --> 00:01:25,000\nDevelopment time changes aroma.\n';

async function openDeck(page, name) {
  const title = `${name} ${Date.now()}`;
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  await page.getByRole('button', {name: 'Lecture slides', exact: true}).click();
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles({name: 'add.srt', mimeType: 'text/plain', buffer: Buffer.from(srt.replace('Heating', `Heating (${title})`))});
  await page.locator('#import-title').fill(title);
  await page.getByRole('button', {name: 'Create lecture slides'}).click();
  await expect(page.locator('#job-detail')).toContainText('Your lecture slides are ready.', {timeout: 20000});
  await page.getByRole('button', {name: 'Present lecture slides'}).click();
  const deck = page.frameLocator('#reader-frame');
  await expect(deck.locator('#counter')).toHaveText('1 / 7');
  return {deck, title};
}

async function editAt(page, deck, slide) {
  for (let step = 1; step < slide; step++) await deck.locator('#next').click();
  await page.getByRole('button', {name: 'Edit slides'}).click();
  await expect(deck.locator('html')).toHaveClass(/editing/);
}

test('insert bars and a blank template: placeholders are marked, counted and typed over; the deck does not mark them', async ({page}) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const {deck} = await openDeck(page, 'Template deck');
  await editAt(page, deck, 4);
  const status = page.locator('#edit-status');

  // A content slide has a bar on both edges, a part's opening slide only on its bottom edge, other slides none.
  const content = deck.locator('.slide-frame[data-slide]'), dividers = deck.locator('.slide-frame[data-divider]');
  const contentCount = await content.count(), dividerCount = await dividers.count();
  expect(contentCount).toBeGreaterThan(0);
  await expect(deck.locator('.insert-add')).toHaveCount(contentCount * 2 + dividerCount);
  await expect(deck.locator('.slide-frame:not([data-slide]):not([data-divider]) .insert-add')).toHaveCount(0);
  await expect(dividers.first().locator('.insert-before')).toHaveCount(0);
  // Labels follow the deck's language (this deck is Vietnamese); the bar shows on hover and keyboard focus.
  const slide = deck.locator('.slide-frame.is-current');
  const after = slide.locator('.insert-after .insert-add');
  await expect(after).toHaveAttribute('aria-label', 'Chèn slide sau slide này');
  await expect(after).toContainText('Chèn slide ở đây');
  await expect(slide.locator('.insert-after')).toHaveCSS('opacity', '0');
  await slide.locator('.slide-box').hover();
  await expect(slide.locator('.insert-after')).toHaveCSS('opacity', '1');
  await page.mouse.move(2, 2);
  await after.focus();
  await expect(slide.locator('.insert-after')).toHaveCSS('opacity', '1');
  await page.keyboard.press('Enter');

  // The chooser: nine templates with a schematic each, and Write with AI.
  const dialog = page.locator('#insert-dialog');
  await expect(dialog).toBeVisible();
  await expect(page.locator('#insert-where')).toHaveText('The new slide goes after slide 4, in part 1.');
  await expect(dialog.locator('[data-template]')).toHaveCount(9);
  await expect(dialog.locator('[data-template] .tpl')).toHaveCount(9);
  await expect(dialog.locator('[data-template]').first()).toBeFocused();
  await dialog.locator('[data-template="stats"]').click();
  await expect(page.locator('#notice')).toHaveText('Blank slide added. Type over its marked placeholder texts.');

  // The new slide is in view, its texts marked as placeholders and counted on the status line.
  const added = deck.locator('.slide-frame.is-current');
  await expect(added.locator('.kind-stats, .layout-stats').first()).toBeAttached();
  await expect(added.locator('[data-field$=".title"]').first()).toHaveText('Tiêu đề slide');
  const marked = added.locator('.slide [data-field].placeholder-text');
  expect(await marked.count()).toBeGreaterThanOrEqual(7);
  await expect(status).toHaveText('7 placeholder texts left on added slides.');
  await expect(added.locator('.added-mark')).toHaveText('Người trình bày bổ sung');
  // Typing over a text takes its mark off (a figure may show as its number and unit, two pieces of one text), and a figure
  // typed on an added stats slide saves.
  const figure = added.locator('[data-field$=".entries.0.label"]').first();
  await figure.focus();
  await page.keyboard.press('Control+A');
  await page.keyboard.type('42');
  await expect(figure).not.toHaveClass(/placeholder-text/);
  await expect(status).toHaveText('1 change not saved yet. 6 placeholder texts left on added slides.');
  await page.getByRole('button', {name: 'Save changes'}).click();
  await expect(page.locator('#notice')).toHaveText('Slide text saved.');

  // The presented deck marks the slide as added and its placeholders as nothing special.
  await expect(deck.locator('html')).not.toHaveClass(/editing/);
  await expect(deck.locator('#counter')).toHaveText('5 / 8');
  const shown = deck.locator('.slide-frame').nth(4);
  await expect(shown.locator('.placeholder-text')).toHaveCount(0);
  await expect(shown).toContainText('42');
  await expect(shown.locator('.added-mark')).toHaveText('Người trình bày bổ sung');
  await expect(deck.locator('.kind-limits')).toContainText('không đối chiếu với nguồn');

  // Edit mode marks the placeholders still left; Undo twice takes the typing, then the slide, out again.
  await page.getByRole('button', {name: 'Edit slides'}).click();
  await expect(deck.locator('html')).toHaveClass(/editing/);
  await expect(status).toHaveText('6 placeholder texts left on added slides.');
  await deck.getByRole('button', {name: /^Undo/}).click();
  await expect(page.locator('#notice')).toHaveText('Undone.');
  await deck.getByRole('button', {name: /^Undo/}).click();
  await expect(page.locator('#notice')).toHaveText('Undone.');
  await expect(deck.locator('.slide-frame')).toHaveCount(7);
  await expect(status).toHaveText(/^Click a text on a slide/);
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  expect(errors).toEqual([]);
});

test('write with AI: a queued job adds the slides as one step, Undo takes them out, and the Jobs view names it', async ({page}) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const {deck, title} = await openDeck(page, 'AI deck');
  await editAt(page, deck, 4);
  const status = page.locator('#edit-status');
  // A text change not saved yet goes in with the request.
  const heading = deck.locator('.slide-frame.is-current h2 [data-field]').first();
  await heading.click();  // selects the block; the next click works on its text
  await heading.click();
  await page.keyboard.press('End');
  await page.keyboard.type(' (sửa)');
  await expect(status).toHaveText('1 change not saved yet.');
  await deck.locator('.slide-frame.is-current .slide-box').hover();
  await deck.locator('.slide-frame.is-current .insert-after .insert-add').click();
  await page.locator('#insert-ai').click();

  const dialog = page.locator('#add-slides-dialog');
  await expect(dialog).toBeVisible();
  await expect(page.locator('#insert-dialog')).toBeHidden();
  await expect(page.locator('#add-slides-where')).toHaveText('They go after slide 4, in part 1.');
  await expect(page.locator('#add-slides-provider')).toContainText('Written by');
  // The deck was written by Codex, which does not charge, so there is no paid-use box.
  await expect(page.locator('#add-slides-paid-row')).toBeHidden();
  await expect(page.locator('#add-slides-content')).toHaveAttribute('maxlength', '4000');
  await page.getByRole('button', {name: 'Add slides'}).click();
  await expect(page.locator('#add-slides-error')).toHaveText('Type what the new slides should cover.');
  await page.locator('#add-slides-content').fill('Rang nhẹ\nGiữ hương gốc\nVị chua sáng\n\nRang đậm\nVị đắng rõ');
  await expect(page.locator('#add-slides-count')).toContainText('56 of 4000 characters.');
  await page.getByRole('button', {name: 'Add slides'}).click();
  await expect(dialog).toBeHidden();

  // The worker writes and puts in the slides; edit mode opens again at the first new one.
  await expect(page.locator('#notice')).toHaveText('2 slides added. Change any text on them, or remove them with Undo.', {timeout: 20000});
  await expect(deck.locator('.slide-frame')).toHaveCount(9);
  const first = deck.locator('.slide-frame.is-current');
  await expect(first.locator('h2')).toContainText('Rang nhẹ');
  await expect(first.locator('.added-mark')).toHaveText('Người trình bày bổ sung');
  await expect(deck.locator('.slide-frame').nth(3).locator('h2')).toContainText('(sửa)');
  await expect(page.locator('#edit-add-stop')).toBeHidden();
  // Undo takes both new slides out in one step, and keeps the saved text change.
  await deck.getByRole('button', {name: /^Undo/}).click();
  await expect(page.locator('#notice')).toHaveText('Undone.');
  await expect(deck.locator('.slide-frame')).toHaveCount(7);
  await expect(deck.locator('.slide-frame').nth(3).locator('h2')).toContainText('(sửa)');
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();

  // The Jobs view names the job and offers the slides, without export, details or transcript recovery.
  await page.goto('/#jobs');
  const row = page.locator('.job-item', {hasText: `Adding slides to`}).first();
  await expect(row).toContainText(title);
  await expect(row).toContainText('Slides added');
  await row.click();
  const detail = page.locator('#job-detail');
  await expect(detail.locator('h2')).toContainText('Adding slides to');
  await expect(detail.getByRole('button', {name: 'Open the slides'})).toBeVisible();
  await expect(detail.getByText('Export HTML')).toHaveCount(0);
  await expect(detail.getByText('Generation details')).toHaveCount(0);
  await expect(detail.getByText('Import a replacement transcript')).toHaveCount(0);
  await detail.getByRole('button', {name: 'Open the slides'}).click();
  await expect(page.locator('#reader-edit')).toBeVisible();
  expect(errors).toEqual([]);
});

test('write with AI: while the job runs the slides are read-only with progress and Stop, and Stop adds nothing', async ({page}) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const {deck} = await openDeck(page, 'Stop deck');
  await editAt(page, deck, 4);
  const status = page.locator('#edit-status');
  await deck.locator('[data-tool="add"]').click();
  await expect(page.locator('#insert-where')).toHaveText('The new slide goes after slide 4, in part 1.');
  await page.locator('#insert-ai').click();
  // The fixture provider holds content that starts with WAIT: for a few seconds.
  await page.locator('#add-slides-content').fill('WAIT: a slide that never comes');
  await page.getByRole('button', {name: 'Add slides'}).click();
  await expect(status).toHaveText(/^Adding slides… \S/);
  await expect(page.locator('#edit-add-stop')).toBeVisible();
  await expect(deck.locator('html')).toHaveClass(/adding/);
  await expect(deck.locator('.insert-bar').first()).toBeHidden();
  await expect(deck.locator('[data-tool="add"]')).toBeDisabled();
  await expect(deck.locator('.slide-frame.is-current h2 [data-field]').first()).toHaveAttribute('contenteditable', 'false');
  await page.locator('#edit-add-stop').click();
  await expect(status).toHaveText('Adding slides stopped. Nothing was added.', {timeout: 20000});
  await expect(page.locator('#edit-add-stop')).toBeHidden();
  await expect(deck.locator('html')).not.toHaveClass(/adding/);
  await expect(deck.locator('.slide-frame.is-current h2 [data-field]').first()).not.toHaveAttribute('contenteditable', 'false');
  await expect(deck.locator('.slide-frame')).toHaveCount(7);
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  expect(errors).toEqual([]);
});

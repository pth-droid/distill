const {test, expect} = require('@playwright/test');

// M1 of docs/changes/editor-finishing.md: select a block of a slide, give it a new place in its list, move a part of the
// slide with guides, and add a block to a list.
const srt = '1\n00:00:10,000 --> 00:00:15,000\nHeating affects reaction speed.\n\n2\n00:01:20,000 --> 00:01:25,000\nDevelopment time changes aroma.\n';

async function openEditor(page, name) {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.setViewportSize({width: 1500, height: 950});
  const title = `${name} ${Date.now()}`;
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  await page.getByRole('button', {name: 'Lecture slides', exact: true}).click();
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles({name: 'arrange.srt', mimeType: 'text/plain', buffer: Buffer.from(srt.replace('Heating', `Heating (${title})`))});
  await page.locator('#import-title').fill(title);
  await page.getByRole('button', {name: 'Create lecture slides'}).click();
  await expect(page.locator('#job-detail')).toContainText('Your lecture slides are ready.', {timeout: 20000});
  await page.getByRole('button', {name: 'Present lecture slides'}).click();
  const deck = page.frameLocator('#reader-frame');
  await expect(deck.locator('#counter')).toHaveText('1 / 7');
  for (let step = 1; step < 4; step++) await deck.locator('#next').click();
  await page.getByRole('button', {name: 'Edit slides'}).click();
  await expect(deck.locator('html')).toHaveClass(/editing/);
  return {deck, errors, slide: deck.locator('.slide-frame.is-current .slide')};
}

// A blank slide from a template goes in after slide 4 and is in view.
async function addSlide(page, deck, template) {
  await deck.locator('[data-tool="add"]').click();
  await page.locator(`#insert-dialog [data-template="${template}"]`).click();
  await expect(page.locator('#notice')).toHaveText('Blank slide added. Type over its marked placeholder texts.');
  await expect(deck.locator('.slide-frame.is-current [data-field$=".title"]').first()).toHaveText('Tiêu đề slide');
}

// The texts of a list on the slide in view, in the order the records hold them.
const texts = (slide, part) => slide.locator(`[data-field*=".${part}."]`).evaluateAll(nodes => [...nodes]
  .sort((a, b) => a.dataset.field.localeCompare(b.dataset.field, 'en', {numeric: true})).map(node => node.textContent));

async function centre(locator) {
  const box = await locator.boundingBox();
  return [box.x + box.width / 2, box.y + box.height / 2];
}
async function drag(page, from, to, {steps = 8, before} = {}) {
  await page.mouse.move(...from);
  await page.mouse.down();
  await page.mouse.move(...to, {steps});
  if (before) await before();
  await page.mouse.up();
}

test('a click selects a block, a second click places the caret, and Esc or the background clears the selection', async ({page}) => {
  const {deck, errors, slide} = await openEditor(page, 'Select deck');
  await addSlide(page, deck, 'points');
  const outline = deck.locator('.block-outline'), tools = deck.locator('.block-tools');
  const second = slide.locator('[data-field$=".points.1"]');
  await expect(outline).toBeHidden();
  await second.click();
  await expect(outline).toBeVisible();
  await expect(tools).toBeVisible();
  await expect(second).not.toBeFocused();
  await expect(tools.locator('[data-block="grip"]')).toHaveAttribute('aria-label', /Chuyển ý này \(2 trên 3\)/);
  // The outline is on the block.
  const [text, line] = [await second.boundingBox(), await outline.boundingBox()];
  expect(line.x).toBeLessThanOrEqual(text.x);
  expect(line.y + line.height).toBeGreaterThanOrEqual(text.y + text.height - 1);
  // The second click works on the text, at the place of the click.
  await second.click();
  await expect(second).toBeFocused();
  await page.keyboard.press('End');
  await page.keyboard.type(' mới');
  await expect(second).toHaveText(/ mới$/);
  await expect(page.locator('#edit-status')).toContainText('1 change not saved yet.');
  // Esc puts the text back as it did, then goes to the toolbar; a second Esc clears the selection.
  await page.keyboard.press('Escape');
  await expect(second).not.toHaveText(/ mới$/);
  await expect(tools.locator('[data-block="grip"]')).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(outline).toBeHidden();
  // Remove is on the toolbar, and the slide's background clears the selection.
  await second.click();
  await tools.locator('[data-block="remove"]').click();
  await expect(slide.locator('.removed')).toHaveCount(1);
  await expect(tools.locator('[data-block="remove"]')).toHaveAttribute('aria-pressed', 'true');
  await tools.locator('[data-block="remove"]').click();
  await expect(slide.locator('.removed')).toHaveCount(0);
  const box = await slide.boundingBox();
  await page.mouse.click(box.x + 8, box.y + box.height - 120);
  await expect(outline).toBeHidden();
  // The title is a block too, and Tab reaches a block through its text.
  await slide.locator('h2').click();
  await expect(outline).toBeVisible();
  await page.keyboard.press('Escape');
  await slide.locator('[data-field$=".points.0"]').focus();
  await expect(outline).toBeVisible();
  // Another slide has no selection from this one.
  await page.keyboard.press('Escape');
  await deck.locator('#prev').click();
  await expect(outline).toBeHidden();
  expect(errors).toEqual([]);
});

test('a block takes a new place by a drag and from the keyboard; the others make room, and Undo puts it back', async ({page}) => {
  const {deck, errors, slide} = await openEditor(page, 'Reorder deck');
  await addSlide(page, deck, 'steps');
  expect(await texts(slide, 'points')).toEqual(['Bước 1', 'Bước 2', 'Bước 3']);
  const at = n => slide.locator(`[data-field$=".points.${n}"]`);
  const start = await centre(at(0)), last = await centre(at(2)), middle = await centre(at(1));
  await drag(page, start, last, {before: async () => {
    // Room is made and the landing place shows; nothing is saved yet.
    await expect(deck.locator('.block-slot')).toBeVisible();
    await expect.poll(async () => { const now = await centre(at(1)); return Math.hypot(now[0] - middle[0], now[1] - middle[1]); }).toBeGreaterThan(10);
  }});
  await expect(page.locator('#notice')).toHaveText('Block moved in its list.');
  await expect.poll(() => texts(slide, 'points')).toEqual(['Bước 2', 'Bước 3', 'Bước 1']);
  // The moved block is selected again and the keyboard goes on from there.
  await expect(deck.locator('[data-block="grip"]')).toBeFocused();
  await page.keyboard.press('Alt+ArrowUp');
  await expect.poll(() => texts(slide, 'points')).toEqual(['Bước 2', 'Bước 1', 'Bước 3']);
  await expect(deck.locator('[data-block="grip"]')).toBeFocused();
  await expect(deck.locator('[data-block="grip"]')).toHaveAttribute('aria-label', /2 trên 3/);
  // From inside a text too, with text that is not saved yet.
  await at(1).click();
  await page.keyboard.press('Control+A');
  await page.keyboard.type('Xay hạt');
  await page.keyboard.press('Alt+ArrowDown');
  await expect.poll(() => texts(slide, 'points')).toEqual(['Bước 2', 'Bước 3', 'Xay hạt']);
  await page.keyboard.press('Alt+ArrowDown');
  await expect(deck.locator('.block-say')).toHaveText('Đã ở cuối danh sách.');
  // A drag that ends where it began changes nothing, and Esc ends a drag.
  const history = await deck.locator('[data-tool="undo"]').textContent();
  await page.mouse.move(...await centre(at(0)));
  await page.mouse.down();
  await page.mouse.move(...await centre(at(2)), {steps: 5});
  await page.keyboard.press('Escape');
  await page.mouse.up();
  await expect(deck.locator('.block-slot')).toBeHidden();
  expect(await slide.locator('[data-shifted]').count()).toBe(0);
  await expect(deck.locator('[data-tool="undo"]')).toHaveText(history);
  for (let n = 0; n < 3; n++) {
    await deck.locator('[data-tool="undo"]').click();
    await expect(deck.locator('[data-tool="redo"]')).toHaveText(`Redo (${n + 1})`);
  }
  await expect.poll(() => texts(slide, 'points')).toEqual(['Bước 1', 'Bước 2', 'Bước 3']);
  expect(errors).toEqual([]);
});

test('columns, points of a column and table rows take new places; an objective does too, and a refused edit puts the blocks back', async ({page}) => {
  const {deck, errors, slide} = await openEditor(page, 'Columns deck');
  await addSlide(page, deck, 'table');
  // A cell is in its row and its column: the row is selected first, the column from the toolbar.
  await slide.locator('[data-field$=".columns.1.points.0"]').click();
  await page.keyboard.press('Alt+ArrowDown');
  await expect.poll(() => slide.locator('[data-field$=".columns.1.points.0"]').textContent()).toBe('Hàng 2');
  await slide.locator('[data-field$=".columns.0.heading"]').click();
  await page.keyboard.press('ArrowRight');
  await expect.poll(() => slide.locator('[data-field$=".heading"]').allTextContents()).toEqual(['Cột 2', 'Cột 1', 'Cột 3']);
  await slide.locator('[data-field$=".columns.1.points.0"]').click();
  await deck.locator('[data-block="wider"]').click();
  await expect(deck.locator('[data-block="grip"]')).toHaveAttribute('aria-label', /Chuyển cột này/);

  // The objectives are a list outside the parts.
  await page.keyboard.press('Escape');
  await deck.locator('.rail-open').nth(1).click();
  const objectives = slide.locator('[data-field^="objectives."]');
  const before = await objectives.allTextContents();
  await objectives.first().click();
  await page.keyboard.press('Alt+ArrowDown');
  await expect.poll(() => texts(slide, 'nothing').then(() => objectives.allTextContents())).toEqual([before[1], before[0], ...before.slice(2)]);
  // The server refuses the edit: the blocks go back and the editor works on.
  await page.route('**/slides/structure', route => route.fulfill({status: 409, contentType: 'application/json', body: '{"detail":"Refused for the test."}'}));
  const from = await centre(objectives.first()), to = await centre(objectives.last());
  await drag(page, from, to);
  await expect(page.locator('#notice')).toHaveText('Refused for the test.');
  await expect(slide.locator('[data-shifted]')).toHaveCount(0);
  await page.unroute('**/slides/structure');
  await objectives.first().focus();
  await page.keyboard.press('Alt+ArrowDown');
  await expect.poll(() => objectives.allTextContents()).toEqual(before);
  expect(errors).toEqual([]);
});

// How far a part of the slide in view stands off its layout place, in canvas pixels; empty when it was not moved.
const offsetOf = (slide, part) => slide.evaluate((node, name) => node.classList.contains(`moved-${name}`)
  ? ['x', 'y'].map(axis => parseFloat(node.style.getPropertyValue(`--${name}-${axis}`))) : [], part);

test('a title moves off its place with guides, free with Alt, along one axis with Shift, by the arrow keys, and goes back', async ({page}) => {
  const {deck, errors, slide} = await openEditor(page, 'Move deck');
  await addSlide(page, deck, 'steps');
  const title = slide.locator('h2'), scale = (await slide.boundingBox()).width / 1280;
  const home = await title.boundingBox();
  const word = [home.x + 40, home.y + home.height / 2];
  // Near its own height it stays in line with its place: only the other axis moves, to the grid or a line.
  await title.click({position: {x: 40, y: home.height / 2}});
  await page.mouse.move(...word);
  await page.mouse.down();
  await page.mouse.move(word[0] + 203 * scale, word[1] + 3 * scale, {steps: 6});
  await expect(slide.locator('h2[data-shifted]')).toHaveCount(1);
  await page.mouse.up();
  await expect(page.locator('#notice')).toHaveText('Block moved. Reset position puts it back.');
  await expect.poll(() => offsetOf(slide, 'title')).not.toEqual([]);
  const first = await offsetOf(slide, 'title');
  expect(first[1]).toBe(0);
  expect(Math.abs(first[0] - 203)).toBeLessThanOrEqual(12);
  // The page draws it there, and the block is selected again.
  await expect.poll(async () => Math.abs((await title.boundingBox()).x - home.x - first[0] * scale)).toBeLessThan(1);
  await expect(deck.locator('[data-block="reset"]')).toBeVisible();
  // One step of an arrow key is one step of the grid; several steps are one edit.
  await expect(deck.locator('[data-block="grip"]')).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await expect.poll(() => offsetOf(slide, 'title')).toEqual([first[0] + 16, 0]);
  await expect(deck.locator('[data-tool="undo"]')).toHaveText('Undo (3)');
  // Alt: no snap. The numbers are where the pointer let go.
  const at = await title.boundingBox(), from = [at.x + 40, at.y + at.height / 2];
  await page.mouse.move(...from);
  await page.mouse.down();
  await page.keyboard.down('Alt');
  await page.mouse.move(from[0] + 51 * scale, from[1] + 3 * scale, {steps: 6});
  await expect(deck.locator('.block-guide')).toHaveCount(0);
  await page.mouse.up();
  await page.keyboard.up('Alt');
  await expect.poll(async () => (await offsetOf(slide, 'title'))[1]).toBeGreaterThanOrEqual(2);
  const free = await offsetOf(slide, 'title');
  expect(Math.abs(free[0] - first[0] - 67)).toBeLessThanOrEqual(1);
  // Shift: one axis only.
  const now = await title.boundingBox(), grab = [now.x + 40, now.y + now.height / 2];
  await page.mouse.move(...grab);
  await page.mouse.down();
  await page.keyboard.down('Shift');
  await page.mouse.move(grab[0] + 100 * scale, grab[1] + 40 * scale, {steps: 6});
  await page.mouse.up();
  await page.keyboard.up('Shift');
  await expect.poll(async () => (await offsetOf(slide, 'title'))[0]).toBeGreaterThan(free[0] + 50);
  expect((await offsetOf(slide, 'title'))[1]).toBe(free[1]);
  // Undo takes back one move; Reset position the rest.
  await deck.locator('[data-tool="undo"]').click();
  await expect.poll(() => offsetOf(slide, 'title')).toEqual(free);
  await title.click({position: {x: 40, y: home.height / 2}});
  await deck.locator('[data-block="reset"]').click();
  await expect(page.locator('#notice')).toHaveText('Back on the layout place.');
  await expect.poll(() => offsetOf(slide, 'title')).toEqual([]);
  await expect(deck.locator('[data-tool="reset"]')).toBeDisabled();
  expect(errors).toEqual([]);
});

test('a drop on other text is refused and goes back; a whole chain moves as one; a layout change clears the moves and says so', async ({page}) => {
  const {deck, errors, slide} = await openEditor(page, 'Safe deck');
  await addSlide(page, deck, 'steps');
  const title = slide.locator('h2'), home = await title.boundingBox();
  const word = [home.x + 40, home.y + home.height / 2];
  const middle = await centre(slide.locator('[data-field$=".points.0"]'));
  await title.click({position: {x: 40, y: home.height / 2}});
  await drag(page, word, [word[0], middle[1]], {before: () => expect(deck.locator('.block-outline')).toHaveAttribute('data-unsafe', '')});
  await expect(deck.locator('.block-say')).toHaveText(/^Không đặt được:/);
  await expect.poll(async () => (await title.boundingBox()).y).toBeCloseTo(home.y, 0);
  expect(await offsetOf(slide, 'title')).toEqual([]);
  // The whole list, from the toolbar of one of its blocks, by the keyboard: every step moves.
  await slide.locator('[data-field$=".points.1"]').click();
  await deck.locator('[data-block="wider"]').click();
  const steps = slide.locator('[data-field*=".points."]');
  const before = await steps.evaluateAll(nodes => nodes.map(node => node.getBoundingClientRect().y));
  const scale = (await slide.boundingBox()).width / 1280;
  await page.keyboard.press('ArrowUp');
  await expect.poll(() => offsetOf(slide, 'list')).toEqual([0, -8]);
  const after = await steps.evaluateAll(nodes => nodes.map(node => node.getBoundingClientRect().y));
  after.forEach((y, index) => expect(y - before[index]).toBeCloseTo(-8 * scale, 0));
  // A new order inside the moved chain keeps the offset.
  await slide.locator('[data-field$=".points.0"]').click();
  await page.keyboard.press('Alt+ArrowDown');
  await expect.poll(() => texts(slide, 'points')).toEqual(['Bước 2', 'Bước 1', 'Bước 3']);
  expect(await offsetOf(slide, 'list')).toEqual([0, -8]);
  // Another layout: the moves mean nothing there.
  await deck.locator('[data-tool="layout"]').click();
  await page.locator('.layout-option[data-layout="points"]').click();
  await page.locator('#layout-apply').click();
  await expect(page.locator('#notice')).toContainText('The moved blocks of this slide are back on their layout places.');
  expect(await offsetOf(slide, 'list')).toEqual([]);
  // Reset positions on the slide tools bar, on a slide that is not in a part.
  await deck.locator('.rail-open').nth(1).click();
  await slide.locator('h2').click();
  await page.keyboard.press('ArrowRight');
  await expect.poll(() => offsetOf(slide, 'title')).toEqual([8, 0]);
  await deck.locator('[data-tool="reset"]').click();
  await expect.poll(() => offsetOf(slide, 'title')).toEqual([]);
  expect(errors).toEqual([]);
});

test('a list with room has an Add control at its end; the new block is a placeholder, Undo takes it out, and a full list has none', async ({page}) => {
  const {deck, errors, slide} = await openEditor(page, 'Grow deck');
  await addSlide(page, deck, 'pyramid');
  const add = part => deck.locator(`.block-add[data-add$=".${part}"]:visible`);
  await expect(add('entries')).toHaveAttribute('aria-label', 'Thêm mục');
  const labels = slide.locator('[data-field*=".entries."][data-field$=".label"]');
  await expect(labels).toHaveCount(3);
  await add('entries').click();
  await expect(page.locator('#notice')).toHaveText('Block added. Type over its placeholder text.');
  await expect(labels).toHaveCount(4);
  await expect(slide.locator('[data-field$=".entries.3.label"]')).toHaveText('Tầng 4');
  await expect(slide.locator('[data-field$=".entries.3.label"]')).toHaveClass(/placeholder-text/);
  await expect(deck.locator('[data-block="grip"]')).toHaveAttribute('aria-label', /4 trên 4/);
  // From the keyboard; a pyramid holds at most five.
  await add('entries').focus();
  await page.keyboard.press('Enter');
  await expect(labels).toHaveCount(5);
  await expect(add('entries')).toHaveCount(0);
  await deck.locator('[data-tool="undo"]').click();
  await expect(labels).toHaveCount(4);
  await expect(add('entries')).toHaveCount(1);

  // A table takes a row and a column, each cell a placeholder.
  await addSlide(page, deck, 'table');
  await expect(add('rows')).toHaveCount(1);
  await add('rows').click();
  await expect(slide.locator('[data-field$=".columns.2.points.2"]')).toHaveText('Hàng 3');
  await add('columns').click();
  await expect(slide.locator('[data-field$=".columns.3.heading"]')).toHaveText('Cột 4');
  await expect(slide.locator('[data-field$=".columns.3.points.2"]')).toHaveClass(/placeholder-text/);
  await expect(add('columns')).toHaveCount(0);

  // An objective: marked until it is typed over and saved.
  await deck.locator('.rail-open').nth(1).click();
  const objectives = slide.locator('[data-field^="objectives."]'), held = await objectives.count();
  await deck.locator('.block-add[data-add="objectives"]').click();
  await expect(objectives).toHaveCount(held + 1);
  await expect(objectives.last()).toHaveText(`Mục tiêu ${held + 1}`);
  await expect(objectives.last()).toHaveClass(/placeholder-text/);
  await objectives.last().click();
  await objectives.last().click();
  await page.keyboard.press('Control+A');
  await page.keyboard.type('Tự pha một ly');
  await expect(objectives.last()).not.toHaveClass(/placeholder-text/);
  await page.getByRole('button', {name: 'Save changes'}).click();
  await expect(deck.locator('html')).not.toHaveClass(/editing/);
  await page.getByRole('button', {name: 'Edit slides'}).click();
  await deck.locator('.rail-open').nth(1).click();
  await expect(objectives.last()).toHaveText('Tự pha một ly');
  await expect(objectives.last()).not.toHaveClass(/placeholder-text/);
  expect(errors).toEqual([]);
});

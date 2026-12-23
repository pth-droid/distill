// Change editor-finishing, M2: the interactive page in edit mode, on a finished page made by the test engine.
const {test, expect} = require('@playwright/test');
const fs = require('node:fs/promises');
const path = require('node:path');
const pictures = process.env.DISTILL_PAGE_EDIT_PICTURES;

async function picture(target, name) {
  if (!pictures) return;
  await fs.mkdir(pictures, {recursive: true});
  await target.screenshot({path: path.join(pictures, name + '.png'), animations: 'disabled'});
}

// Makes the page and opens it in the reader. Returns its id and the reader's frame.
async function openPiece(page, language = 'en') {
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  const id = await page.evaluate(async language => {
    const response = await fetch('/api/_test/page-piece', {method: 'POST', headers: {'x-distill': token, 'content-type': 'application/json'}, body: JSON.stringify({language})});
    if (!response.ok) throw new Error(await response.text());
    return (await response.json()).generation_id;
  }, language);
  await page.evaluate(id => openPage(id, false), id);
  const reader = page.frameLocator('#reader-frame');
  await expect(reader.locator('h1')).toBeVisible();
  return {id, reader};
}

async function startEdit(page, reader) {
  await page.getByRole('button', {name: 'Edit page'}).click();
  await expect(reader.locator('html')).toHaveClass(/editing/);
}

const status = page => page.locator('#edit-status');
const save = page => page.getByRole('button', {name: 'Save changes'});
const exported = async (page, id) => (await page.request.get(`/api/generations/${id}/export`)).text();

test('edit page: every text changes in place, is checked, saved and drawn again; undo and redo step through it', async ({page}) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const {id, reader} = await openPiece(page);
  const title = await reader.locator('h1').textContent();
  await expect(page.getByRole('button', {name: 'Edit slides'})).toBeHidden();
  await startEdit(page, reader);
  await expect(page.locator('#reader-export')).toBeHidden();
  await expect(page.locator('#page-edit')).toBeHidden();
  await expect(status(page)).toHaveText('Click a text to change it. Select an idea to change its texts.');
  await expect(save(page)).toBeDisabled();

  const heading = reader.locator('[data-field="title"]');
  await heading.fill('My own page title');
  await expect(status(page)).toHaveText('1 change not saved yet.');
  // An empty text names its place and cannot be saved; Esc puts it back.
  const question = reader.locator('[data-field="main_question"]');
  const asked = await question.textContent();
  await question.fill('');
  await expect(status(page)).toHaveText('Main question: a text is empty. Type it, or press Esc in it to put it back.');
  await expect(save(page)).toBeDisabled();
  await question.press('Escape');
  await expect(question).toHaveText(asked);

  // An idea: its texts are changed in its panel, and its card shows the new title at once.
  await reader.locator('#view-1 [data-unit-id="heat"]').click();
  const idea = reader.locator('[data-field="idea.heat.title"]');
  await idea.fill('x'.repeat(181));
  await expect(status(page)).toHaveText(/^Idea “x+…”: a text is too long, 181 of 180 characters\.$/);
  await idea.fill('Three ways to heat a bean');
  await expect(reader.locator('#view-1 [data-unit-id="heat"] strong')).toHaveText('Three ways to heat a bean');
  await reader.locator('[data-field="idea.heat.explanation"]').fill('Line one.\nLine two.');
  await reader.locator('[data-field="idea.heat.caveat.1"]').fill('Lamp roasters are for homes.');
  // Another idea and back: the change is still there.
  await reader.locator('#view-1 [data-unit-id="drying"]').click();
  await reader.locator('#view-1 [data-unit-id="heat"]').click();
  await expect(idea).toHaveText('Three ways to heat a bean');
  await reader.locator('[data-field="view.steps.title"]').fill('The roast in order');
  await expect(reader.locator('#view-nav')).toContainText('The roast in order');
  await reader.locator('.limitation-box summary', {hasText: 'limitations'}).click();
  await reader.locator('[data-field="limitations.1"]').fill('It covers one roast only.');
  // The source's own words offer nothing to type in.
  await expect(reader.locator('.evidence-entry [data-field], #source-browser [data-field], time[data-field]')).toHaveCount(0);
  await expect(status(page)).toHaveText('6 changes not saved yet.');
  await save(page).click();
  await expect(page.locator('#notice')).toHaveText('Page saved.');
  await expect(page.locator('#edit-bar')).toBeHidden();
  await expect(page.locator('#reader-export')).toBeVisible();
  await expect(reader.locator('h1')).toHaveText('My own page title');
  // The page opens again at the idea that was open, and nothing on it can be typed in.
  await expect(reader.locator('#detail-content h2')).toHaveText('Three ways to heat a bean');
  await expect(reader.locator('.detail-explanation')).toContainText('Line one.\nLine two.');
  await expect(reader.locator('[data-field]')).toHaveCount(0);
  const file = await exported(page, id);
  for (const text of ['My own page title', 'The roast in order', 'Lamp roasters are for homes.', 'It covers one roast only.']) expect(file).toContain(text);
  expect(file).not.toContain(title);
  expect(file).not.toContain('distill-page');

  await startEdit(page, reader);
  await reader.getByRole('button', {name: 'Undo (1)'}).click();
  await expect(page.locator('#notice')).toHaveText('Undone.');
  await expect(reader.locator('h1')).toHaveText(title);
  await reader.getByRole('button', {name: 'Redo (1)'}).click();
  await expect(page.locator('#notice')).toHaveText('Redone.');
  await expect(reader.locator('h1')).toHaveText('My own page title');
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  await expect(reader.locator('html')).not.toHaveClass(/editing/);
  expect(errors).toEqual([]);
});

test('edit page: unsaved changes ask before they go, and a page changed elsewhere saves nothing', async ({page}) => {
  const {id, reader} = await openPiece(page);
  await startEdit(page, reader);
  const conclusion = reader.locator('[data-field="main_conclusion"]');
  await conclusion.fill('A conclusion that is not kept');
  await expect(status(page)).toHaveText('1 change not saved yet.');
  page.once('dialog', dialog => { expect(dialog.message()).toBe('Discard your changes to this page?'); dialog.dismiss(); });
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  await expect(conclusion).toHaveText('A conclusion that is not kept');
  page.once('dialog', dialog => dialog.dismiss());
  await page.getByRole('button', {name: 'Back to library'}).click();
  await expect(page.locator('#edit-bar')).toBeVisible();

  // The same page saved in another window in the meantime.
  await page.evaluate(async id => {
    const version = pageEdit.edit.version;
    await json(`/api/generations/${id}/page/edits`, {method: 'PUT', body: JSON.stringify({version, changes: [{field: 'title', text: 'Changed elsewhere'}]})});
  }, id);
  await save(page).click();
  await expect(page.locator('#notice')).toHaveText('This page changed in another window. Cancel, then edit it again.');
  await expect(conclusion).toHaveText('A conclusion that is not kept');
  page.once('dialog', dialog => dialog.accept());
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  await expect(reader.locator('h1')).toHaveText('Changed elsewhere');
  await expect(reader.locator('.conclusion')).not.toContainText('A conclusion that is not kept');
});

test('edit page: it opens and closes at the place being read', async ({page}) => {
  const {reader} = await openPiece(page);
  const top = () => reader.locator('#chapter-2').evaluate(node => Math.round(node.getBoundingClientRect().top));
  await reader.locator('#chapter-2').evaluate(node => { document.documentElement.style.scrollBehavior = 'auto'; scrollTo(0, scrollY + node.getBoundingClientRect().top - 60); });
  await expect.poll(() => page.evaluate(() => pageEdit.place?.part)).toMatch(/^chapter:/);
  await expect.poll(() => page.evaluate(() => pageEdit.place?.offset)).toBe(60);
  await startEdit(page, reader);
  await expect.poll(async () => Math.abs(await top() - 60)).toBeLessThan(4);
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  await expect(reader.locator('html')).not.toHaveClass(/editing/);
  await expect.poll(async () => Math.abs(await top() - 60)).toBeLessThan(4);
});

test('edit page: a page without its records says so and stays open', async ({page}) => {
  await page.goto('/#library');
  await page.locator('.page-card').last().getByRole('button', {name: /Explore/}).click();
  const reader = page.frameLocator('#reader-frame');
  await expect(reader.locator('h1')).toBeVisible();
  await page.getByRole('button', {name: 'Edit page'}).click();
  await expect(page.locator('#notice')).toHaveText('The records of this page cannot be read again, so it cannot be edited.');
  await expect(page.locator('#edit-bar')).toBeHidden();
  await expect(reader.locator('h1')).toBeVisible();
});

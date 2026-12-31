// The questions before a step that loses something are asked by the app's own dialog, not by the system's box.
const {test, expect, makePiece} = require('./summary-video-tools.js');
const {answer} = require('./app-dialog');

const title = 'Asked before it goes';

test('deleting a saved version asks in the app: Cancel and Esc keep it, Delete removes it', async ({page}) => {
  const id = await makePiece(page, title);
  const system = [];
  page.on('dialog', dialog => { system.push(dialog.message()); dialog.dismiss(); });
  await page.goto('/#library');
  const card = page.locator(`#library-grid [data-card="${id}"]`);
  const remove = card.locator('[data-delete]');
  const dialog = page.getByRole('alertdialog');

  await card.hover();
  await remove.click();
  await expect(dialog).toContainText(title);
  // Enter straight away must not delete: the focus starts on Cancel.
  await expect(dialog.getByRole('button', {name: 'Cancel'})).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(dialog).toBeHidden();

  await card.hover();
  await remove.click();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(card).toBeVisible();

  await card.hover();
  await remove.click();
  await answer(page, true, 'Delete this saved version?');
  await expect(card).toHaveCount(0);
  expect(system).toEqual([]);
});

test('leaving unsaved page changes by Back asks first, and the answer decides', async ({page}) => {
  const id = await makePiece(page, 'Left by Back');
  await page.goto('/#library');
  await page.locator(`#library-grid [data-card="${id}"]`).click();
  await page.locator('#page-edit').click();
  const frame = page.frameLocator('#reader-frame'), field = frame.locator('[data-field="title"]');
  await field.fill('A change that is not saved');
  await expect(page.locator('#edit-status')).toHaveText('1 change not saved yet.');
  await page.goBack();
  await answer(page, false, 'Discard your changes to this page?');
  await expect(page.locator('#edit-bar')).toBeVisible();
  await expect(field).toHaveText('A change that is not saved');
  await expect(page).toHaveURL(new RegExp(`#reader/${id}$`));
  await page.goBack();
  await answer(page, true);
  await expect(page).toHaveURL(/#library$/);
  await expect(page.locator('#view-library')).toBeVisible();
  await expect(page.locator('#edit-bar')).toBeHidden();
});

test('Undo with unsaved changes asks before it drops them', async ({page}) => {
  const id = await makePiece(page, 'Undo asks');
  await page.goto('/#library');
  await page.locator(`#library-grid [data-card="${id}"]`).click();
  await page.locator('#page-edit').click();
  const frame = page.frameLocator('#reader-frame'), field = frame.locator('[data-field="title"]');
  await field.fill('A saved title');
  await page.locator('#edit-save').click();
  await expect(page.locator('#edit-bar')).toBeHidden();
  await page.locator('#page-edit').click();
  await field.fill('A title that is not saved');
  await expect(page.locator('#edit-status')).toHaveText('1 change not saved yet.');
  await frame.getByRole('button', {name: /^Undo/}).click();
  await answer(page, false, 'Undo and drop unsaved changes?');
  await expect(field).toHaveText('A title that is not saved');
  await frame.getByRole('button', {name: /^Undo/}).click();
  await answer(page, true);
  await expect(field).toHaveText('Undo asks');
});

test('removing a connection asks in the app', async ({page}) => {
  await page.goto('/#settings/ai');
  await expect(page.locator('#create-button')).toBeEnabled();
  await page.getByRole('button', {name: 'Add connection'}).click();
  await page.locator('#connection-name').fill('Asked first');
  await page.locator('#connection-endpoint').fill('http://127.0.0.1:1234/v1');
  await page.locator('#connection-model').fill('any-model');
  await page.locator('#connection-key').fill('test-key-for-isolated-browser');
  await page.getByRole('button', {name: 'Save connection', exact: true}).click();
  await expect(page.locator('#connection-editor')).toBeHidden();
  const card = page.locator('.api-connection', {hasText: 'Asked first'});
  await card.locator('summary').click();
  await card.getByRole('button', {name: 'Remove connection', exact: true}).click();
  await answer(page, false, 'Remove Asked first?');
  await expect(card).toHaveCount(1);
  await card.getByRole('button', {name: 'Remove connection', exact: true}).click();
  await answer(page, true);
  await expect(card).toHaveCount(0);
});

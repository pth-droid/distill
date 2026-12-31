'use strict';
// The app asks in its own dialog (askSure in ui/app.js), never in the box of the system.
const {expect} = require('@playwright/test');

async function answer(page, yes, title) {
  const dialog = page.getByRole('alertdialog');
  await expect(dialog).toBeVisible();
  if (title) await expect(dialog.locator('#confirm-title')).toHaveText(title);
  await dialog.locator(yes ? '#confirm-yes' : '#confirm-no').click();
  await expect(dialog).toBeHidden();
}

module.exports = {answer};

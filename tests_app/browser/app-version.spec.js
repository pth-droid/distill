const {test, expect} = require('@playwright/test');

// Change app-version: Settings says which copy of Distill this is, so a person can tell an upgrade from the copy
// they had. The engine gives the facts in GET /api/health.
const health = app => ({status: 'ok', worker: 'external', storage: 'C:\\library', app});
const stub = (page, app) => page.route('**/api/health', route => route.fulfill({json: health(app)}));

test('settings show the release number that the engine reports', async ({page, request}) => {
  const answer = await (await request.get('/api/health')).json();
  expect(answer.app.version).toMatch(/^\d+\.\d+\.\d+$/);
  await page.goto('/#settings/library');
  // The engine of the browser tests is not made by package.ps1, so it has no build mark.
  await expect(page.locator('#app-version')).toHaveText(`Distill ${answer.app.version} · development build`);
  await expect(page.locator('#app-version-problem')).toBeHidden();
});

test('a packaged copy shows its release number, its build mark and its build day', async ({page}) => {
  await stub(page, {version: '9.8.7', build: 'abc1234', built: '2026-12-24', shell: '9.8.7'});
  await page.goto('/#settings/library');
  await expect(page.locator('#app-version')).toHaveText('Distill 9.8.7 · build abc1234 · 2026-12-24');
  await expect(page.locator('#app-version-problem')).toBeHidden();
});

test('settings say so when the window and the engine come from different releases', async ({page}) => {
  await stub(page, {version: '9.8.7', build: 'abc1234', built: '2026-12-24', shell: '9.8.6'});
  await page.goto('/#settings/library');
  await expect(page.locator('#app-version')).toHaveText('Distill 9.8.7 · build abc1234 · 2026-12-24');
  const problem = page.locator('#app-version-problem');
  await expect(problem).toBeVisible();
  await expect(problem).toHaveText('The window is release 9.8.6 and the engine is release 9.8.7. Install Distill again, so that both parts are the same release.');
});

test('settings say that the version could not be read when the engine does not answer', async ({page}) => {
  await page.route('**/api/health', route => route.fulfill({status: 500, json: {detail: 'broken'}}));
  await page.goto('/#settings/library');
  await expect(page.locator('#app-version')).toHaveText('The version of this copy could not be read.');
  await expect(page.locator('#app-version-problem')).toBeHidden();
});

test('an answer from an older engine, with no facts about the copy, is not shown as a version', async ({page}) => {
  await page.route('**/api/health', route => route.fulfill({json: {status: 'ok', worker: 'external', storage: 'C:\\library'}}));
  await page.goto('/#settings/library');
  await expect(page.locator('#app-version')).toHaveText('The version of this copy could not be read.');
});

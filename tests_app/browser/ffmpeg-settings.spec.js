const {test, expect} = require('@playwright/test');

// The engine's answers are stubbed, so the checks do not depend on FFmpeg being on this computer.
const status = (extra = {}) => ({ready: false, installing: false, installed_by_app: false, release: '9.1', download_mb: 119, ...extra});

async function stub(page, state) {
  await page.route('**/api/tools/ffmpeg', route => route.fulfill({json: state.current}));
  await page.route('**/api/tools/ffmpeg/install', route => {
    state.installs += 1;
    if (state.fail) return route.fulfill({status: 502, json: {detail: 'FFmpeg could not be downloaded. Check the internet connection and try again.'}});
    state.current = status({ready: true, installed_by_app: true});
    return route.fulfill({json: state.current});
  });
}

test('settings offer to install FFmpeg when it is missing, and then show it ready', async ({page}) => {
  const state = {current: status(), installs: 0, fail: false};
  await stub(page, state);
  await page.goto('/#settings/library');
  await expect(page.locator('#ffmpeg-status')).toContainText('FFmpeg is not installed');
  await expect(page.locator('#ffmpeg-status')).toContainText('119 MB');
  await expect(page.locator('#ffmpeg-install')).toBeVisible();

  await page.locator('#ffmpeg-install').click();
  await expect(page.locator('#notice')).toContainText('FFmpeg installed.');
  await expect(page.locator('#ffmpeg-status')).toHaveText('FFmpeg is ready. Distill installed it.');
  await expect(page.locator('#ffmpeg-install')).toBeHidden();
  expect(state.installs).toBe(1);
});

test('a failed FFmpeg install tells the person why and leaves the button to try again', async ({page}) => {
  const state = {current: status(), installs: 0, fail: true};
  await stub(page, state);
  await page.goto('/#settings/library');
  await page.locator('#ffmpeg-install').click();
  await expect(page.locator('#notice')).toContainText('Check the internet connection');
  await expect(page.locator('#ffmpeg-status')).toContainText('FFmpeg is not installed');
  await expect(page.locator('#ffmpeg-install')).toBeEnabled();
});

test('settings say FFmpeg is ready, with no button, when the computer already has it', async ({page}) => {
  const state = {current: status({ready: true}), installs: 0, fail: false};
  await stub(page, state);
  await page.goto('/#settings/library');
  await expect(page.locator('#ffmpeg-status')).toHaveText('FFmpeg is ready.');
  await expect(page.locator('#ffmpeg-install')).toBeHidden();
});

const {test, expect} = require('@playwright/test');

// The group of downloadable parts and the speech model row (change speech-engine-updates, AC-14, AC-15). The model
// answers are stubbed: no test downloads or removes a model.
const COHERE = 'cohere-transcribe-2.0-q8', QWEN = 'qwen3-asr-1.7b-q8';
const SIZES = {[COHERE]: 2352361856, [QWEN]: 2185030624};
const model = (extra = {}, id = COHERE) => ({id, present: false, size: SIZES[id], downloading: false, percent: null, own: true, removable: false, error: null, ...extra});

// `state.current` is the Cohere row; Qwen stays as `state.other`.
async function stub(page, state) {
  await page.route('**/api/tools/speech-models', route => {
    const answer = state.current;
    // A running download moves on each time Settings reads it.
    if (answer.downloading) state.current = answer.percent >= 60 ? model({present: true, removable: true}) : {...answer, percent: answer.percent + 30};
    return route.fulfill({json: {models: [answer, state.other]}});
  });
  await page.route(`**/api/tools/speech-models/${COHERE}`, route => {
    state.removals += 1;
    if (state.busy) return route.fulfill({status: 409, json: {detail: 'Wait for the local transcription to finish, then try again.'}});
    state.current = model();
    return route.fulfill({json: state.current});
  });
  await page.route(`**/api/tools/speech-models/${COHERE}/download`, route => {
    state.downloads += 1;
    state.current = model({downloading: true, percent: 30});
    return route.fulfill({json: state.current});
  });
}

const start = (extra = {}) => ({current: model(extra), other: model({}, QWEN), downloads: 0, removals: 0, busy: false});
const row = page => page.locator(`[data-speech-model="${COHERE}"]`);

test('one group holds the YouTube downloader, FFmpeg, the speech engine and the speech model', async ({page}) => {
  await stub(page, start());
  await page.goto('/#settings/library');
  const group = page.getByRole('group', {name: 'Downloadable parts'});
  await expect(group.getByRole('heading', {level: 4})).toHaveText(['YouTube downloader', 'FFmpeg', 'Speech engine', 'Speech model: Cohere', 'Speech model: Qwen3-ASR']);
  await expect(group.getByRole('checkbox', {name: /Use the graphics card/})).toBeVisible();
  await expect(group.locator('#ytdlp-check')).toBeVisible();
  await expect(group.locator('#backup-button')).toHaveCount(0);
  await expect(page.locator('#backup-button')).toBeVisible();
});

test('the speech model is downloaded on request with progress, and removed after a confirmation', async ({page}) => {
  const state = start();
  await stub(page, state);
  await page.goto('/#settings/library');
  const text = row(page).locator('.model-status');
  await expect(text).toHaveText('Not on this computer. The download is about 2.4 GB.');
  await expect(text).toHaveAttribute('aria-live', 'polite');
  await expect(row(page).locator('.model-remove')).toBeHidden();

  await row(page).locator('.model-download').click();
  await expect(text).toContainText('Downloading the speech model: 30%');
  await expect(row(page).locator('.model-download')).toBeHidden();
  await expect(text).toHaveText('On this computer. It takes 2.4 GB.', {timeout: 10000});
  expect(state.downloads).toBe(1);

  page.once('dialog', dialog => dialog.dismiss());
  await row(page).locator('.model-remove').click();
  expect(state.removals).toBe(0);
  await expect(text).toContainText('On this computer');

  page.once('dialog', dialog => {
    expect(dialog.message()).toContain('Remove the Cohere Transcribe 2.0 speech model');
    dialog.accept();
  });
  await row(page).locator('.model-remove').click();
  await expect(page.locator('#notice')).toContainText('Cohere Transcribe 2.0 model removed.');
  await expect(text).toContainText('Not on this computer');
});

test('a refused removal or a failed download says why', async ({page}) => {
  const state = {...start({present: true, removable: true}), busy: true};
  await stub(page, state);
  await page.goto('/#settings/library');
  page.once('dialog', dialog => dialog.accept());
  await row(page).locator('.model-remove').click();
  await expect(page.locator('#notice')).toContainText('Wait for the local transcription');
  await expect(row(page).locator('.model-status')).toContainText('On this computer');

  state.current = model({error: 'The local speech model failed its integrity check. Try again.'});
  await page.goto('/#settings/defaults');
  await page.goto('/#settings/library');
  await expect(row(page).locator('.model-status')).toContainText('failed its integrity check');
  await expect(row(page).locator('.model-download')).toBeVisible();
});

test('each model has its own row, and the second is untouched by the first', async ({page}) => {
  const state = start({present: true, removable: true});
  state.other = model({present: true, removable: true}, QWEN);
  await stub(page, state);
  await page.goto('/#settings/library');
  await expect(page.locator(`[data-speech-model="${QWEN}"] .model-status`)).toHaveText('On this computer. It takes 2.2 GB.');
  await expect(page.getByRole('button', {name: 'Remove the Qwen3-ASR model'})).toBeVisible();
  page.once('dialog', dialog => dialog.accept());
  await page.getByRole('button', {name: 'Remove the Cohere Transcribe 2.0 model'}).click();
  await expect(row(page).locator('.model-status')).toContainText('Not on this computer');
  await expect(page.locator(`[data-speech-model="${QWEN}"] .model-status`)).toContainText('On this computer');
});

test('Cohere is the model on this computer until another is chosen and saved', async ({page}) => {
  await page.goto('/#settings/audio');
  const pick = page.getByLabel('Model on this computer');
  await expect(pick).toHaveValue(COHERE);
  await pick.selectOption(QWEN);
  await page.getByRole('button', {name: 'Save preferences'}).click();
  await page.reload();
  await expect(pick).toHaveValue(QWEN);
  await pick.selectOption(COHERE);
  await page.getByRole('button', {name: 'Save preferences'}).click();
});

test('a model folder named by DISTILL_MODEL_DIR has no remove button', async ({page}) => {
  await stub(page, start({present: true, own: false}));
  await page.goto('/#settings/library');
  await expect(row(page).locator('.model-status')).toContainText('DISTILL_MODEL_DIR');
  await expect(row(page).locator('.model-remove')).toBeHidden();
});

test('the buttons of every part stand beside its words, at the same right edge', async ({page}) => {
  await stub(page, start());
  await page.route(/\/api\/tools\/speech-engine(\?.*)?$/, route => route.fulfill({json: {installed: true, version: '0.7.0', source: 'downloaded', previous: '0.6.0', graphics_card: false, problem: null, fixed: false, changing: false, latest: '0.8.0', update_available: true}}));
  await page.goto('/#settings/library');
  await expect(page.locator('#speech-update')).toBeVisible();
  await expect(row(page).locator('.model-download')).toBeVisible();
  // Measured at one moment: a status above that arrives later moves every row below it.
  const rows = await page.evaluate(() => ['downloader', 'speech', 'model'].map(name => {
    const panel = document.querySelector(`.${name}-panel`);
    const [buttons, words] = [panel.querySelector('.button-row'), panel.querySelector('h4')].map(part => part.getBoundingClientRect());
    return {edge: Math.round(buttons.right), beside: buttons.left >= words.right, drop: Math.round(buttons.top - words.top)};
  }));
  expect(rows).toEqual([rows[0], rows[0], rows[0]]);
  expect(rows[0].beside).toBe(true);
  await page.locator('.part-group').screenshot({path: test.info().outputPath('wide.png')});
  await page.setViewportSize({width: 390, height: 900});
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await page.locator('.speech-panel').screenshot({path: test.info().outputPath('narrow.png')});
});

const {test, expect} = require('@playwright/test');
const fs = require('node:fs');
const path = require('node:path');

// Task I3 of change ai-illustrations: the click path of a picture for one slide, in the editor. The engine runs with a
// stand-in for Claude Code (tests_app/fixtures/fake-claude.js) that draws by code, so no model is called. A marker in the
// wish chooses what the stand-in does: FIXTURE:wait (a pause, so the progress shows), FIXTURE:slow (it never ends, so Stop
// is needed), FIXTURE:refuse (a drawing the check refuses), FIXTURE:limit and FIXTURE:login (the answers of a spent
// limit and a missing sign-in). Set I3_SHOTS to a folder to keep a screenshot of each step.
const SHOTS = process.env.I3_SHOTS || '';
async function shoot(page, name) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, {recursive: true});
  await page.screenshot({path: path.join(SHOTS, `${name}.png`)});
}

const WORDS = {
  vi: {
    title: 'Picture slides fixture (vi)', make: 'Thêm ảnh minh họa', again: 'Tạo lại ảnh', remove: 'Xóa ảnh', submit: 'Tạo ảnh', yes: 'Đồng ý, tạo ảnh', no: 'Không', stop: 'Dừng',
    wishLabel: 'Bạn muốn ảnh vẽ gì? (không bắt buộc)', count0: '0 / 300 ký tự', placeholder: /cái cây có nhiều nhánh/,
    cost: /giới hạn sử dụng của gói thuê bao Claude Code/, tick: /Không hỏi lại trong lần chỉnh sửa này/, done: /Ảnh đã được đặt vào slide/, stopped: /Đã dừng\. Không có ảnh nào được tạo/,
    limit: /Gói thuê bao đã hết lượt dùng/, refused: /AI đã vẽ hai lần/, login: /Claude Code chưa đăng nhập/, missing: /Không tìm thấy Claude Code trên máy này/,
    tooMany: /Slide này có hơn 4 ý/, capText: /Bài này đã có 20 ảnh, đã tới mức 20/, running: /Đang vẽ ảnh/, retry: 'Thử lại',
  },
  en: {
    title: 'Picture slides fixture (en)', make: 'Add illustration', again: 'Make the picture again', remove: 'Remove picture', submit: 'Make the picture', yes: 'Yes, make it', no: 'No', stop: 'Stop',
    wishLabel: 'What should the picture show? (optional)', count0: '0 of 300 characters', placeholder: /a tree with branches/,
    cost: /usage limits of your Claude Code subscription/, tick: /Do not ask again in this editing session/, done: /The picture is on the slide/, stopped: /Stopped\. No picture was made/,
    limit: /The usage limit of your subscription was reached/, refused: /The AI drew twice/, login: /Claude Code is not signed in/, missing: /Claude Code was not found on this computer/,
    tooMany: /more than 4 points/, capText: /already has 20 pictures, and the cap is 20/, running: /Drawing the picture/, retry: 'Try again',
  },
};
// What is no money figure: no currency sign, no code of a currency, no price.
const MONEY = /[$€£₫¥]|\b(?:USD|VND|EUR)\b|\d\s?(?:đ|đồng|dollars?|euros?)\b/i;

async function token(page) { return page.evaluate(() => document.querySelector('meta[name="distill-token"]').content); }
async function settings(page, body) {
  const response = await page.request.put('/api/settings', {headers: {'x-distill': await token(page), 'content-type': 'application/json'}, data: body});
  expect(response.ok(), await response.text()).toBe(true);
}

test.beforeEach(async ({page}) => {
  await page.goto('/');
  await settings(page, {illustration_provider: 'claude_code'});
});
test.afterEach(async ({page}) => {
  await page.goto('/');
  await settings(page, {illustration_provider: 'off'});
});

// A fresh piece with its deck (the slides of tests_app/fixtures/spec-pages.json: 0.0, 1.0 and 2.0 hold pictures, 0.1 is
// steps with 4 points, 0.3 a quote, 0.5 points with 5, 0.2 a compare, 0.4 columns), open in the editor.
async function openEditor(page, language) {
  const words = WORDS[language];
  const made = await page.evaluate(async body => {
    const token = document.querySelector('meta[name="distill-token"]').content;
    const response = await fetch('/api/_test/picture-piece', {method: 'POST', headers: {'x-distill': token, 'content-type': 'application/json'}, body: JSON.stringify(body)});
    return {ok: response.ok, text: await response.text()};
  }, {language});
  expect(made.ok, made.text).toBe(true);
  const piece = JSON.parse(made.text).generation_id;
  await page.goto('/#library');
  await page.reload();
  await page.locator('.page-card').filter({hasText: words.title}).first().getByRole('button', {name: /Present/}).click();
  await expect(page.locator('#reader-frame')).toHaveAttribute('src', new RegExp(piece));
  await page.getByRole('button', {name: 'Edit slides'}).click();
  const reader = page.frameLocator('#reader-frame');
  await expect(reader.locator('html')).toHaveClass(/editing/);
  await expect(reader.locator('meta[name="distill-version"]')).toHaveCount(1);
  return {reader: () => page.frameLocator('#reader-frame'), piece};
}
async function select(page, at) {
  const reader = page.frameLocator('#reader-frame');
  await reader.locator(`.rail-item[data-at="${at}"] .rail-open`).click();
  await expect(reader.locator('.slide-frame.is-current')).toHaveAttribute('data-slide', at);
  await expect(reader.locator('.tools-name')).toContainText('Slide');
}
const tool = (page, name) => page.frameLocator('#reader-frame').locator(`[data-tool="${name}"]`);
const slideOf = (page, at) => page.frameLocator('#reader-frame').locator(`.slide-frame[data-slide="${at}"]`);
const pictureOf = (page, at) => slideOf(page, at).locator('.slide.kind-picture .picture-slide-frame img');
const dialog = page => page.locator('#picture-dialog');
const sourceOf = async (page, at) => (await pictureOf(page, at).getAttribute('src')) || '';
const decoded = locator => locator.evaluate(node => node.naturalWidth > 0 && node.naturalHeight > 0);

// Opens the dialog on the slide, types the wish, and asks. Returns once the card shows.
async function ask(page, words, wish) {
  await tool(page, 'picture').click();
  await expect(dialog(page)).toBeVisible();
  if (wish) await dialog(page).getByLabel(words.wishLabel).fill(wish);
  await dialog(page).getByRole('button', {name: words.submit}).click();
}

for (const language of ['vi', 'en']) {
  const words = WORDS[language];

  test(`editor ${language}: the command shows only where a picture can go, with the right words`, async ({page}) => {
    await page.setViewportSize({width: 1280, height: 900});
    await openEditor(page, language);
    // Steps with four points, a quote and a points slide: Add illustration, and no Remove picture.
    for (const at of ['0.1', '0.3', '0.5']) {
      await select(page, at);
      await expect(tool(page, 'picture')).toBeVisible();
      await expect(tool(page, 'picture')).toHaveText(words.make);
      await expect(tool(page, 'picture')).toBeEnabled();
      await expect(tool(page, 'unpicture')).toBeHidden();
    }
    // A picture slide: Make the picture again, and Remove picture.
    await select(page, '0.0');
    await expect(tool(page, 'picture')).toHaveText(words.again);
    await expect(tool(page, 'unpicture')).toBeVisible();
    await expect(tool(page, 'unpicture')).toHaveText(words.remove);
    // A compare, columns, a timeline, a pyramid, a funnel, stats and a table: no command at all.
    for (const at of ['0.2', '0.4', '1.4', '1.5', '2.4', '2.5', '3.4']) {
      await select(page, at);
      await expect(tool(page, 'picture'), `slide ${at}`).toBeHidden();
      await expect(tool(page, 'unpicture'), `slide ${at}`).toBeHidden();
    }
    // Both are plain buttons of the toolbar, with a name that a screen reader reads.
    const reader = page.frameLocator('#reader-frame');
    await select(page, '0.1');
    await expect(reader.getByRole('toolbar', {name: 'Slide tools'}).getByRole('button', {name: words.make})).toBeVisible();
  });

  test(`editor ${language}: the whole path: wish, card, progress, the finished slide, and Undo`, async ({page}) => {
    await page.setViewportSize({width: 1280, height: 900});
    await openEditor(page, language);
    await select(page, '0.1');
    const before = await slideOf(page, '0.1').locator('[data-field]').allTextContents();
    const pointsBefore = await slideOf(page, '0.1').locator('[data-field*=".points."]').allTextContents();
    const titleBefore = await slideOf(page, '0.1').locator('[data-field$=".title"]').first().textContent();
    expect(pointsBefore).toHaveLength(4);
    await expect(pictureOf(page, '0.1')).toHaveCount(0);

    // The form: the wish is empty, with an example as the hint, and the count is shown.
    await tool(page, 'picture').focus();
    await page.keyboard.press('Enter');
    await expect(dialog(page)).toBeVisible();
    await expect(dialog(page)).toHaveAttribute('lang', language);
    await expect(dialog(page).getByRole('heading', {name: words.make, level: 2})).toBeVisible();
    const wish = dialog(page).getByLabel(words.wishLabel);
    await expect(wish).toBeFocused();
    await expect(wish).toHaveValue('');
    await expect(wish).toHaveAttribute('placeholder', words.placeholder);
    await expect(wish).toHaveAttribute('maxlength', '300');
    await expect(dialog(page).locator('#picture-wish-count')).toHaveText(words.count0);
    await shoot(page, `editor-form-${language}`);
    // Escape closes the form and nothing was asked.
    await page.keyboard.press('Escape');
    await expect(dialog(page)).toBeHidden();
    await expect(tool(page, 'picture')).toBeVisible();

    // Make it, with a pause in the tool so that the progress can be seen.
    await tool(page, 'picture').click();
    await wish.fill('FIXTURE:wait a tree with branches, one for each step');
    await dialog(page).getByRole('button', {name: words.submit}).click();
    const card = dialog(page).locator('#picture-card');
    await expect(card).toBeVisible();
    await expect(card).toBeFocused();
    await expect(card).toContainText('Claude Code');
    await expect(card).toContainText(words.cost);
    await expect(card).toContainText(language === 'vi' ? '0 / 20' : '0 of 20');
    expect(await card.innerText()).not.toMatch(MONEY);
    await expect(dialog(page).getByLabel(words.tick)).not.toBeChecked();
    await shoot(page, `editor-card-${language}`);
    // Nothing was made yet: the slide is as it was.
    await expect(pictureOf(page, '0.1')).toHaveCount(0);
    await dialog(page).getByRole('button', {name: words.yes}).click();
    const progress = dialog(page).locator('#picture-progress');
    await expect(progress).toBeVisible();
    await expect(progress).toContainText(words.running);
    await expect(dialog(page).getByRole('button', {name: words.stop})).toBeVisible();
    await shoot(page, `editor-progress-${language}`);
    await expect(dialog(page)).toBeHidden({timeout: 30000});
    await expect(page.locator('#notice')).toContainText(words.done);

    // The slide is now the picture layout, with its title and its four points, and a picture that decodes.
    await expect(pictureOf(page, '0.1')).toHaveCount(1);
    expect(await decoded(pictureOf(page, '0.1'))).toBe(true);
    expect(await slideOf(page, '0.1').locator('.picture-points [data-field]').allTextContents()).toEqual(pointsBefore);
    await expect(slideOf(page, '0.1').locator('[data-field$=".title"]').first()).toHaveText(titleBefore);
    await expect(slideOf(page, '0.1').locator('.picture-label')).toBeVisible();
    await select(page, '0.1');
    await expect(tool(page, 'picture')).toHaveText(words.again);
    await expect(tool(page, 'unpicture')).toBeVisible();
    await page.waitForTimeout(600);
    await shoot(page, `editor-finished-${language}`);

    // Undo goes back to the slide as it was: no picture.
    await tool(page, 'undo').click();
    await expect(pictureOf(page, '0.1')).toHaveCount(0);
    await expect(slideOf(page, '0.1').locator('[data-field]')).toHaveText(before);
  });

  test(`editor ${language}: make again keeps the one before for Undo, and Remove picture can be undone`, async ({page}) => {
    await openEditor(page, language);
    await select(page, '0.0');
    await expect(pictureOf(page, '0.0')).toHaveCount(1);
    const first = await sourceOf(page, '0.0');
    await ask(page, words, '');
    await dialog(page).getByRole('button', {name: words.yes}).click();
    await expect(dialog(page)).toBeHidden({timeout: 30000});
    await expect(page.locator('#notice')).toContainText(words.done);
    const second = await sourceOf(page, '0.0');
    expect(second).toMatch(/^data:image\/svg\+xml;base64,/);
    expect(second).not.toBe(first);
    // Undo: the picture before.
    await tool(page, 'undo').click();
    await expect(pictureOf(page, '0.0')).toHaveAttribute('src', first);
    // Remove picture: the slide is the slide of points again, and Undo brings the picture back.
    await select(page, '0.0');
    await tool(page, 'unpicture').click();
    await expect(slideOf(page, '0.0').locator('.slide.kind-picture')).toHaveCount(0);
    await expect(slideOf(page, '0.0').locator('.slide.kind-points')).toHaveCount(1);
    await expect(tool(page, 'picture')).toHaveText(words.make);
    await expect(tool(page, 'unpicture')).toBeHidden();
    await tool(page, 'undo').click();
    await expect(pictureOf(page, '0.0')).toHaveAttribute('src', first);
  });

  test(`editor ${language}: a drawing that fails the check twice, a spent limit and a missing sign-in say it plainly`, async ({page}) => {
    await page.setViewportSize({width: 1280, height: 900});
    await openEditor(page, language);
    await select(page, '0.3');
    for (const [marker, expected, shot] of [['FIXTURE:refuse', words.refused, true], ['FIXTURE:limit', words.limit, false], ['FIXTURE:login', words.login, false]]) {
      await ask(page, words, `${marker} wish`);
      await dialog(page).getByRole('button', {name: words.yes}).click();
      const alert = dialog(page).getByRole('alert');
      await expect(alert).toBeVisible({timeout: 30000});
      await expect(alert).toContainText(expected);
      // The slide did not change, and no picture was put on it.
      await expect(pictureOf(page, '0.3')).toHaveCount(0);
      if (shot) await shoot(page, `editor-error-${language}`);
      // Try again goes back to the form with the wish kept.
      await dialog(page).getByRole('button', {name: words.retry}).click();
      await expect(dialog(page).getByLabel(words.wishLabel)).toHaveValue(`${marker} wish`);
      await dialog(page).getByRole('button', {name: language === 'vi' ? 'Hủy' : 'Cancel'}).click();
      await expect(dialog(page)).toBeHidden();
    }
  });

  test(`editor ${language}: a slide with more than four points is refused before any call, and no point is cut`, async ({page}) => {
    await openEditor(page, language);
    await select(page, '0.5');
    const before = await slideOf(page, '0.5').locator('[data-field]').allTextContents();
    expect(await slideOf(page, '0.5').locator('[data-field*=".points."]').count()).toBe(5);
    await ask(page, words, 'wish');
    const alert = dialog(page).getByRole('alert');
    await expect(alert).toContainText(words.tooMany);
    await expect(dialog(page).locator('#picture-card')).toBeHidden();
    await dialog(page).getByRole('button', {name: language === 'vi' ? 'Đóng' : 'Close'}).click();
    await expect(slideOf(page, '0.5').locator('[data-field]')).toHaveText(before);
    await expect(pictureOf(page, '0.5')).toHaveCount(0);
  });

  test(`editor ${language}: Stop ends the make, and Escape does not close the dialog while it runs`, async ({page}) => {
    await openEditor(page, language);
    await select(page, '0.3');
    await ask(page, words, 'FIXTURE:slow wish');
    await dialog(page).getByRole('button', {name: words.yes}).click();
    await expect(dialog(page).locator('#picture-progress')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(dialog(page)).toBeVisible();
    await expect(dialog(page).getByRole('button', {name: words.stop})).toBeFocused();
    await dialog(page).getByRole('button', {name: words.stop}).click();
    await expect(dialog(page)).toBeHidden({timeout: 20000});
    await expect(page.locator('#notice')).toContainText(words.stopped);
    await expect(pictureOf(page, '0.3')).toHaveCount(0);
  });
}

test('editor vi: "do not ask again" holds for this editing session only, and never in storage', async ({page}) => {
  const words = WORDS.vi;
  await openEditor(page, 'vi');
  await select(page, '0.1');
  await ask(page, words, 'cây nhiều nhánh');
  await dialog(page).getByLabel(words.tick).check();
  await dialog(page).getByRole('button', {name: words.yes}).click();
  await expect(dialog(page)).toBeHidden({timeout: 30000});
  // The next make, on another slide, goes straight to the progress: no card.
  await select(page, '0.3');
  await tool(page, 'picture').click();
  await dialog(page).getByRole('button', {name: words.submit}).click();
  await expect(dialog(page)).toBeHidden({timeout: 30000});
  await expect(pictureOf(page, '0.3')).toHaveCount(1);
  // The tick is in the memory of the page: no storage holds it.
  expect(await page.evaluate(() => JSON.stringify([{...localStorage}, {...sessionStorage}, document.cookie]))).not.toMatch(/claude_code|illustration/i);
  // Leave the editor and open it again: the editing session is over, so the card is asked again.
  await page.locator('#edit-cancel').click();
  await page.getByRole('button', {name: 'Edit slides'}).click();
  await expect(page.frameLocator('#reader-frame').locator('html')).toHaveClass(/editing/);
  await expect(page.frameLocator('#reader-frame').locator('meta[name="distill-version"]')).toHaveCount(1);
  await select(page, '1.1');
  await tool(page, 'picture').click();
  await dialog(page).getByRole('button', {name: words.submit}).click();
  await expect(dialog(page).locator('#picture-card')).toBeVisible();
  await expect(dialog(page).locator('#picture-card')).toContainText('2 / 20');
  await dialog(page).getByRole('button', {name: words.no}).click();
  await expect(dialog(page)).toBeHidden();
  await expect(pictureOf(page, '1.1')).toHaveCount(0);
});

test('editor vi: at the cap the card asks again and offers no tick (the answer of the engine, as the page shows it)', async ({page}) => {
  const words = WORDS.vi;
  await page.setViewportSize({width: 1280, height: 900});
  await openEditor(page, 'vi');
  await select(page, '0.1');
  // The cap is 20 pictures made for a piece. The engine's own gate is tested in Rust; here the page shows the card it
  // would send at the cap.
  await page.route('**/api/generations/*/slides/picture', route => {
    if (route.request().method() !== 'POST') return route.fallback();
    return route.fulfill({status: 200, contentType: 'application/json', body: JSON.stringify({status: 'ask', card: {
      kind: 'illustrations', piece: 'x', approved: false, declined: false, provider: 'claude_code', provider_label: 'Claude Code', model: 'claude-sonnet-5-5',
      endpoint: 'local', made: 20, cap: 20, over_cap: true, estimate: {known: false}, subscription: true, leaves_machine: true, reason: ''}})});
  });
  await ask(page, words, '');
  const card = dialog(page).locator('#picture-card');
  await expect(card).toContainText(words.capText);
  await expect(card).toContainText('claude-sonnet-5-5');
  await expect(dialog(page).locator('#picture-tick-row')).toBeHidden();
  expect(await card.innerText()).not.toMatch(MONEY);
  await shoot(page, 'editor-card-cap-vi');
});

test('editor vi: a tool that is not on the computer is said plainly', async ({page}) => {
  const words = WORDS.vi;
  await openEditor(page, 'vi');
  await select(page, '0.1');
  // The engine of this test run always finds its stand-in, so the end of a run with no tool is given to the page.
  await page.route('**/api/generations/*/slides/picture', route => {
    if (route.request().method() === 'POST') return route.fulfill({status: 202, contentType: 'application/json', body: JSON.stringify({status: 'running', run: {id: 'r1', state: 'running'}})});
    return route.fulfill({status: 200, contentType: 'application/json', body: JSON.stringify({run: {id: 'r1', state: 'failed', error: {code: 'missing_dependency', message: 'Claude Code could not start.'}}, made: 0, cap: 20, enabled: true})});
  });
  await ask(page, words, '');
  const alert = dialog(page).getByRole('alert');
  await expect(alert).toContainText(words.missing);
});

test('editor en: a make that is already running is followed, and Stop ends it', async ({page}) => {
  const words = WORDS.en;
  await openEditor(page, 'en');
  await select(page, '0.3');
  const headers = {'x-distill': await token(page), 'content-type': 'application/json'};
  const piece = (await page.locator('#reader-frame').getAttribute('src')).match(/generations\/([^/]+)\//)[1];
  const version = await page.frameLocator('#reader-frame').locator('meta[name="distill-version"]').getAttribute('content');
  const url = `/api/generations/${piece}/slides/picture`;
  const body = {version, slide: [0, 3], wish: 'FIXTURE:slow wish'};
  const asked = await (await page.request.post(url, {headers, data: body})).json();
  expect(asked.status).toBe('ask');
  const started = await page.request.post(url, {headers, data: {...body, answer: {...asked.card, approved: true}}});
  expect(started.status()).toBe(202);
  // A second make at once is refused by the engine.
  const second = await page.request.post(url, {headers, data: {...body, answer: {...asked.card, approved: true}}});
  expect(second.status()).toBe(409);
  expect((await second.json()).code).toBe('busy');
  // The editor opens its form and finds the make: the progress shows, with Stop.
  await tool(page, 'picture').click();
  await expect(dialog(page).locator('#picture-progress')).toBeVisible();
  await expect(dialog(page).locator('#picture-wish-row')).toBeHidden();
  await dialog(page).getByRole('button', {name: words.stop}).click();
  await expect(dialog(page)).toBeHidden({timeout: 20000});
  await expect(page.locator('#notice')).toContainText(words.stopped);
  const status = await (await page.request.get(url)).json();
  expect(status.run.state).toBe('cancelled');
});

test('editor en: text that is not saved yet is saved only when the call goes ahead, and is kept', async ({page}) => {
  const words = WORDS.en;
  await openEditor(page, 'en');
  await select(page, '0.1');
  const point = slideOf(page, '0.1').locator('[data-field*=".points."]').first();
  const original = (await point.textContent()) || '';
  await point.click();  // selects the block; the next click works on its text
  await point.click();
  await page.keyboard.press('End');
  await page.keyboard.type(' (edited)');
  await expect(page.locator('#edit-status')).toContainText('1 change not saved yet');
  // The person says No on the card: no call, and the text is still waiting for Save.
  await ask(page, words, 'wish');
  await expect(dialog(page).locator('#picture-card')).toBeVisible();
  await dialog(page).getByRole('button', {name: words.no}).click();
  await expect(dialog(page)).toBeHidden();
  await expect(page.locator('#edit-status')).toContainText('1 change not saved yet');
  // Yes: the text is saved with the request, and the slide that comes back holds it.
  await tool(page, 'picture').click();
  await dialog(page).getByRole('button', {name: words.submit}).click();
  await dialog(page).getByRole('button', {name: words.yes}).click();
  await expect(dialog(page)).toBeHidden({timeout: 30000});
  await expect(page.locator('#notice')).toContainText(words.done);
  await expect(page.locator('#notice')).toContainText('Your text changes were saved.');
  await expect(slideOf(page, '0.1').locator('.picture-points [data-field]').first()).toHaveText(`${original} (edited)`);
  await expect(page.locator('#edit-status')).not.toContainText('not saved yet');
});

// Part B of change local-sources-r2 (B1, AC-B5): the card of a service that bills the person's own account says so, and
// shows the price per picture, or says that none is set. The card is the first thing the editor shows; no call is made
// here, whatever the connection points at.
async function api(page, method, url, data) {
  return page.evaluate(async ([method, url, data]) => {
    const token = document.querySelector('meta[name="distill-token"]').content;
    const response = await fetch(url, {method, headers: {'x-distill': token, 'content-type': 'application/json'}, body: data === undefined ? undefined : JSON.stringify(data)});
    let body = null;
    try { body = await response.json(); } catch { body = null; }
    return {status: response.status, ok: response.ok, body};
  }, [method, url, data]);
}

for (const [protocol, name, price, sentence] of [
  ['gemini', 'Gemini Test', 0.04, 'Price per picture: USD 0.04.'],
  ['openai', 'Images Test', null, 'Price not set.'],
]) {
  test(`editor en: the card of a ${protocol} connection says that each picture is billed, and ${price === null ? 'that no price is set' : 'shows the price'}`, async ({page}) => {
    const words = WORDS.en;
    await page.goto('/');
    const created = await api(page, 'POST', '/api/connections', {
      name, endpoint: 'http://127.0.0.1:9/v1', model: 'image-model', protocol, api_key: 'test-key-never-sent', price_per_picture: price,
    });
    expect(created.status, JSON.stringify(created.body)).toBe(201);
    const id = created.body.id;
    try {
      expect((await api(page, 'PUT', '/api/settings', {illustration_provider: id})).ok).toBe(true);
      await page.setViewportSize({width: 1280, height: 900});
      await openEditor(page, 'en');
      await select(page, '0.1');
      await ask(page, words, 'a plant');
      const card = dialog(page).locator('#picture-card');
      await expect(card).toBeVisible();
      const facts = card.locator('#picture-card-facts');
      await expect(facts).toContainText(name);
      await expect(facts).toContainText(`Each picture is billed to your ${name} account.`);
      await expect(facts).toContainText(sentence);
      // A paid card never speaks of a subscription.
      await expect(facts).not.toContainText(/subscription|usage limits/i);
      await shoot(page, `editor-card-${protocol}`);
      // No is a no: nothing was made, nothing was sent (the address above cannot answer anyway).
      await dialog(page).getByRole('button', {name: words.no}).click();
      await expect(dialog(page)).toBeHidden();
      await expect(pictureOf(page, '0.1')).toHaveCount(0);
    } finally {
      await page.goto('/');
      await api(page, 'PUT', '/api/settings', {illustration_provider: 'off'});
      await api(page, 'DELETE', `/api/connections/${id}`);
    }
  });
}

// Part B of change local-sources-r2 (B2, AC-B3, AC-B4, AC-B6): a saved Gemini or OpenAI-compatible connection makes the picture
// through the editor. The service is a small server of this test (no real service, key or network): it records what it
// receives and answers with a PNG drawn by code, or with an error.
const http = require('node:http');
const zlib = require('node:zlib');

function pngBytes(width, height, [red, green, blue]) {
  const row = Buffer.alloc(1 + width * 3);
  for (let x = 0; x < width; x += 1) row.set([red, green, blue], 1 + x * 3);
  const raw = Buffer.concat(Array.from({length: height}, () => row));
  const chunk = (kind, data) => {
    const head = Buffer.alloc(8);
    head.writeUInt32BE(data.length, 0);
    head.write(kind, 4, 'latin1');
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(zlib.crc32(Buffer.concat([head.subarray(4), data])), 0);
    return Buffer.concat([head, data, crc]);
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk('IHDR', header), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}

async function fakeService(replyFor) {
  const requests = [];
  const server = http.createServer((request, response) => {
    let text = '';
    request.on('data', piece => { text += piece; });
    request.on('end', () => {
      let body = {};
      try { body = JSON.parse(text); } catch { body = {}; }
      requests.push({url: request.url, headers: request.headers, body});
      const reply = replyFor(requests.length);
      response.writeHead(reply.status || 200, {'content-type': 'application/json'});
      response.end(JSON.stringify(reply.json || {}));
    });
  });
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  return {port: server.address().port, requests, close: () => new Promise(resolve => server.close(resolve))};
}

const answerOf = {
  gemini: bytes => ({candidates: [{content: {parts: [{text: 'Done.'}, {inlineData: {mimeType: 'image/png', data: bytes.toString('base64')}}]}, finishReason: 'STOP'}], modelVersion: 'gemini-fixture-1'}),
  openai: bytes => ({data: [{b64_json: bytes.toString('base64')}]}),
};
const promptOf = (protocol, request) => protocol === 'gemini' ? request.body.contents[0].parts[0].text : request.body.prompt;

// Runs `body` with a saved connection of this protocol that points at the service, chosen as the illustration service.
async function withService(page, protocol, style, replyFor, body) {
  await page.goto('/');
  const service = await fakeService(replyFor);
  const name = protocol === 'gemini' ? 'Gemini Fixture' : 'Images Fixture';
  const price = protocol === 'gemini' ? 0.04 : null;
  const created = await api(page, 'POST', '/api/connections', {
    name, endpoint: `http://127.0.0.1:${service.port}/${protocol === 'gemini' ? 'v1beta' : 'v1'}`, model: 'image-fixture', protocol, api_key: 'test-key-fixture', price_per_picture: price,
  });
  expect(created.status, JSON.stringify(created.body)).toBe(201);
  const id = created.body.id;
  try {
    expect((await api(page, 'PUT', '/api/settings', {illustration_provider: id, illustration_style: style})).ok).toBe(true);
    await page.setViewportSize({width: 1280, height: 900});
    await openEditor(page, 'en');
    await select(page, '0.1');
    await body(service, name);
  } finally {
    await page.goto('/');
    await api(page, 'PUT', '/api/settings', {illustration_provider: 'off', illustration_style: 'illustration'});
    await api(page, 'DELETE', `/api/connections/${id}`);
    await service.close();
  }
}

for (const protocol of ['gemini', 'openai']) {
  for (const style of ['illustration', 'realistic']) {
    test(`editor en: a ${protocol} connection makes a picture in the style ${style}: nothing is sent before the yes, and the slide shows a PNG`, async ({page}) => {
      const words = WORDS.en;
      const bytes = pngBytes(320, 256, [32, 94, 91]);
      await withService(page, protocol, style, () => ({json: answerOf[protocol](bytes)}), async (service, name) => {
        await ask(page, words, 'a tree with branches');
        await expect(dialog(page).locator('#picture-card')).toBeVisible();
        await expect(dialog(page).locator('#picture-card-facts')).toContainText(`Each picture is billed to your ${name} account.`);
        await expect(dialog(page).locator('#picture-card-facts')).toContainText(protocol === 'gemini' ? 'Price per picture: USD 0.04.' : 'Price not set.');
        // A no sends nothing.
        await dialog(page).getByRole('button', {name: words.no}).click();
        await expect(dialog(page)).toBeHidden();
        expect(service.requests).toHaveLength(0);
        // A yes makes the picture.
        await tool(page, 'picture').click();
        await dialog(page).getByLabel(words.wishLabel).fill('a tree with branches');
        await dialog(page).getByRole('button', {name: words.submit}).click();
        expect(service.requests).toHaveLength(0);
        await dialog(page).getByRole('button', {name: words.yes}).click();
        await expect(dialog(page)).toBeHidden({timeout: 30000});
        await expect(page.locator('#notice')).toContainText(words.done);
        const picture = pictureOf(page, '0.1');
        await expect(picture).toHaveCount(1);
        expect(await sourceOf(page, '0.1')).toMatch(/^data:image\/png;base64,/);
        expect(await decoded(picture)).toBe(true);
        await expect(slideOf(page, '0.1').locator('.picture-label')).toHaveText('AI-made illustration');
        // One request, with the key in a header, and the prompt that holds the slide's text and the wish as data.
        expect(service.requests).toHaveLength(1);
        const request = service.requests[0];
        expect(request.headers[protocol === 'gemini' ? 'x-goog-api-key' : 'authorization']).toBe(protocol === 'gemini' ? 'test-key-fixture' : 'Bearer test-key-fixture');
        expect(request.url).toBe(protocol === 'gemini' ? '/v1beta/models/image-fixture:generateContent' : '/v1/images/generations');
        const prompt = promptOf(protocol, request);
        expect(prompt).toContain('a tree with branches');
        expect(prompt).toContain(style === 'illustration' ? 'Make one flat illustration' : 'Make one lifelike picture');
        expect(JSON.stringify(request.body)).not.toContain('test-key-fixture');
        await shoot(page, `editor-${protocol}-${style}`);
      });
    });
  }
}

test('editor en: a service that sends no picture, a picture that is too small, and a service error keep nothing and say so; none is tried again', async ({page}) => {
  const words = WORDS.en;
  const cases = [
    ['a service error', () => ({status: 500, json: {}}), 'temporarily unavailable'],
    ['a refused key', () => ({status: 401, json: {}}), 'API key'],
    ['no picture in the reply', () => ({json: {candidates: [{content: {parts: [{text: 'I cannot draw that.'}]}, finishReason: 'STOP'}]}}), 'did not send a picture'],
    ['a picture that is too small', () => ({json: answerOf.gemini(pngBytes(64, 64, [1, 2, 3]))}), 'smaller than 256 pixels'],
  ];
  for (const [label, reply, text] of cases) {
    await withService(page, 'gemini', 'illustration', reply, async (service, name) => {
      await ask(page, words, 'wish');
      await dialog(page).getByRole('button', {name: words.yes}).click();
      const alert = dialog(page).getByRole('alert');
      await expect(alert, label).toBeVisible({timeout: 30000});
      await expect(alert, label).toContainText(`${name}`);
      await expect(alert, label).toContainText(text);
      await expect(pictureOf(page, '0.1'), label).toHaveCount(0);
      expect(service.requests, label).toHaveLength(1);
      // Try again goes back to the form: nothing is sent by itself.
      await dialog(page).getByRole('button', {name: words.retry}).click();
      await expect(dialog(page).getByLabel(words.wishLabel)).toHaveValue('wish');
      expect(service.requests, label).toHaveLength(1);
    });
  }
});

// Owner, 2026-12-12: a message of the editor that names the Settings section names it "Illustration Image", in either language of the deck.
for (const [language, expected] of [
  ['vi', 'Ảnh minh họa đang tắt. Hãy bật trong Cài đặt, mục Illustration Image.'],
  ['en', 'AI illustrations are turned off. Turn them on in Settings, section Illustration Image.'],
]) {
  test(`editor ${language}: with the service off, the message names the Settings section Illustration Image`, async ({page}) => {
    await openEditor(page, language);
    await api(page, 'PUT', '/api/settings', {illustration_provider: 'off'});
    await select(page, '0.1');
    await tool(page, 'picture').click();
    const alert = dialog(page).getByRole('alert');
    await expect(alert).toBeVisible({timeout: 15000});
    await expect(alert).toHaveText(expected);
    await expect(alert).not.toContainText('Ảnh minh họa do AI tạo');
  });
}

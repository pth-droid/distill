// Change editor-finishing, M3: Ask AI on a block and on a whole slide of a deck. The fixture provider answers: it adds
// " rõ hơn" to each text, drops the last word for "shorter", and misbehaves on the words WAIT, NUMBER and SAME.
const {test, expect} = require('@playwright/test');
const fs = require('node:fs/promises');
const path = require('node:path');
const pictures = process.env.DISTILL_ASK_PICTURES;
const srt = '1\n00:00:10,000 --> 00:00:15,000\nHeating affects reaction speed.\n\n2\n00:01:20,000 --> 00:01:25,000\nDevelopment time changes aroma.\n';

async function picture(page, name) {
  if (!pictures) return;
  await fs.mkdir(pictures, {recursive: true});
  await page.screenshot({path: path.join(pictures, `${name}.png`), animations: 'disabled'});
}

async function openEditor(page, name) {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.setViewportSize({width: 1500, height: 950});
  const title = `${name} ${Date.now()}`;
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  await page.getByRole('button', {name: 'Lecture slides', exact: true}).click();
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles({name: 'ask.srt', mimeType: 'text/plain', buffer: Buffer.from(srt.replace('Heating', `Heating (${title})`))});
  await page.locator('#import-title').fill(title);
  await page.getByRole('button', {name: 'Create lecture slides'}).click();
  await expect(page.locator('#job-detail')).toContainText('Your lecture slides are ready.', {timeout: 20000});
  await page.getByRole('button', {name: 'Present lecture slides'}).click();
  const deck = page.frameLocator('#reader-frame');
  await expect(deck.locator('#counter')).toHaveText('1 / 7');
  for (let step = 1; step < 4; step++) await deck.locator('#next').click();
  await page.getByRole('button', {name: 'Edit slides'}).click();
  await expect(deck.locator('html')).toHaveClass(/editing/);
  await theme(page, deck, 'light');
  const id = await page.evaluate(() => state.readerId);
  return {deck, errors, title, id, slide: deck.locator('.slide-frame.is-current .slide'), box: deck.locator('.ask-box'), tools: deck.locator('.block-tools'), status: page.locator('#edit-status'), notice: page.locator('#notice')};
}
const theme = async (page, deck, value) => { await page.evaluate(value => { document.documentElement.dataset.theme = value; }, value); await deck.locator('html').evaluate((root, value) => { root.dataset.theme = value; }, value); };
const exported = async (page, id) => (await page.request.get(`/api/generations/${id}/export`)).text();
// The app's notice of earlier work, such as the one that tells that a new piece is being made, stays for 12 seconds.
const earlier = page => page.evaluate(() => notice('Your request is saved. Completed work will be kept if processing stops.'));
const ask = async (box, request) => { await box.locator('textarea').fill(request); await box.getByRole('button', {name: 'Gửi'}).click(); };

test('a block: the new text shows in place, nothing is saved before Apply, and one Undo takes it back', async ({page}) => {
  const {deck, errors, id, slide, box, tools, status, notice} = await openEditor(page, 'Ask deck');
  const saved = await exported(page, id), title = slide.locator('h2 [data-field]'), before = await title.textContent();
  await expect(box).toBeHidden();
  await title.click();
  await earlier(page);
  await tools.getByRole('button', {name: 'Nhờ AI viết lại đoạn chữ này'}).click();
  await expect(box).toBeVisible();
  // The box says what happens: a notice of earlier work does not lie over the status line and the answer.
  await expect(notice).toBeHidden({timeout: 2000});
  await expect(tools).toBeHidden();
  await expect(box.locator('[data-quick]')).toHaveText(['Ngắn hơn', 'Đơn giản hơn', 'Trang trọng hơn', 'Sửa câu chữ']);
  await expect(box.locator('[data-quick]').first()).toBeFocused();
  await picture(page, 'deck-ask-form-light');
  // The box stands beside the text, not on it.
  const [text, panel] = [await title.boundingBox(), await box.boundingBox()];
  expect(panel.x >= text.x + text.width || panel.y >= text.y + text.height || panel.x + panel.width <= text.x || panel.y + panel.height <= text.y).toBe(true);
  // Esc closes the box and gives the keyboard back to the toolbar.
  await page.keyboard.press('Escape');
  await expect(box).toBeHidden();
  await expect(tools.locator('[data-block="ask"]')).toBeFocused();
  await page.keyboard.press('Enter');

  await ask(box, 'Nói rõ hơn');
  await expect(title).toHaveText(`${before} rõ hơn`);
  await expect(title).toHaveClass(/ask-after/);
  await expect(notice).toBeHidden({timeout: 1});
  await expect(status).toHaveText('Read the new text, then choose Apply or Discard.');
  await expect(page.locator('#edit-save')).toBeDisabled();
  await expect(title).toHaveAttribute('contenteditable', 'false');
  await expect(deck.locator('[data-tool="undo"]')).toBeDisabled();
  await picture(page, 'deck-ask-answer-light');
  await box.getByRole('button', {name: 'Trước'}).click();
  await expect(title).toHaveText(before);
  await box.getByRole('button', {name: 'Sau', exact: true}).click();
  await expect(title).toHaveText(`${before} rõ hơn`);
  // The deck does not turn and nothing else can be pressed while the answer waits.
  await deck.locator('#next').click();
  await page.keyboard.press('ArrowRight');
  await expect(title).toBeVisible();
  expect(await exported(page, id)).toBe(saved);
  // Esc discards; so does the button.
  await page.keyboard.press('Escape');
  await expect(title).toHaveText(before);
  await expect(box).toBeHidden();
  await expect(status).toHaveText(/^Click a text on a slide/);
  await expect(title).toHaveAttribute('contenteditable', 'plaintext-only');
  expect(await exported(page, id)).toBe(saved);

  // Apply saves it as one step and marks the text.
  await tools.locator('[data-block="ask"]').click();
  await ask(box, 'Nói rõ hơn');
  await box.getByRole('button', {name: 'Áp dụng'}).click();
  await expect(notice).toHaveText('AI text applied and saved. Undo takes it back.');
  await expect(title).toHaveText(`${before} rõ hơn`);
  await theme(page, deck, 'light');
  const mark = deck.locator('.ai-mark');
  await expect(mark).toHaveText('AI sửa');
  await expect(mark).toBeVisible();
  await expect(tools.locator('[data-block="accept"]')).toBeVisible();
  await picture(page, 'deck-ask-mark-light');
  const now = await exported(page, id);
  expect(now).toContain(`${before} rõ hơn`);
  expect(now).not.toMatch(/ai-mark|AI sửa|ask-box|ai_texts/);
  await expect(deck.locator('[data-tool="undo"]')).toHaveText('Undo (1)');
  await deck.locator('[data-tool="undo"]').click();
  await expect(notice).toHaveText('Undone.');
  await expect(title).toHaveText(before);
  await expect(mark).toHaveCount(0);
  expect(await exported(page, id)).toBe(saved);
  expect(errors).toEqual([]);
});

test('the whole slide with unsaved typing; Try again; the mark goes when a person types or accepts', async ({page}) => {
  const {deck, errors, id, slide, box, tools, status, notice} = await openEditor(page, 'Ask slide');
  const texts = slide.locator('[data-field]'), title = slide.locator('h2 [data-field]');
  const first = await texts.allTextContents();
  expect(first.length).toBeGreaterThan(1);
  await title.click();
  await title.click();
  await page.keyboard.press('End');
  await page.keyboard.type(' của tôi');
  await expect(status).toContainText('1 change not saved yet.');
  await deck.getByRole('button', {name: 'Hỏi AI', exact: true}).click();
  await expect(box.locator('.ask-name')).toHaveText('cả slide');
  await ask(box, 'Nói rõ hơn');
  await expect(title).toHaveText(`${first[0]} của tôi rõ hơn`);
  for (const text of await texts.allTextContents()) expect(text).toMatch(/ rõ hơn$/);
  await picture(page, 'deck-ask-slide-light');
  await earlier(page);
  await box.getByRole('button', {name: 'Thử lại'}).click();
  await expect(notice).toBeHidden({timeout: 2000});
  await expect(box.getByRole('button', {name: 'Áp dụng'})).toBeVisible();
  await expect(notice).toBeHidden({timeout: 1});
  // Discard leaves the typing where it was: still there, still not saved.
  await box.getByRole('button', {name: 'Bỏ', exact: true}).click();
  await expect(title).toHaveText(`${first[0]} của tôi`);
  await expect(status).toContainText('1 change not saved yet.');

  await deck.locator('[data-tool="ask"]').click();
  await box.locator('[data-quick="formal"]').click();
  await box.getByRole('button', {name: 'Áp dụng'}).click();
  await expect(notice).toHaveText('AI text applied and saved. Undo takes it back.');
  await expect(deck.locator('.ai-mark:visible')).toHaveCount(first.length);
  await expect(deck.locator('[data-tool="undo"]')).toHaveText('Undo (2)');
  // Typing takes the mark off that text.
  await title.click();
  await title.click();
  await page.keyboard.press('End');
  await page.keyboard.type('!');
  await expect(deck.locator('.ai-mark:visible')).toHaveCount(first.length - 1);
  // Accept takes it off another block at once and keeps the typing.
  await texts.nth(1).click();
  await tools.locator('[data-block="accept"]').click();
  await expect(tools.locator('[data-block="accept"]')).toBeHidden();
  await expect(status).toContainText('1 change not saved yet.');
  await page.getByRole('button', {name: 'Save changes'}).click();
  await expect(notice).toHaveText('Slide text saved.');
  await page.getByRole('button', {name: 'Edit slides'}).click();
  await expect(deck.locator('html')).toHaveClass(/editing/);
  // Undo of the typing, then of the AI's texts: the person's own first typing stays.
  await deck.locator('[data-tool="undo"]').click();
  await expect(title).toHaveText(`${first[0]} của tôi rõ hơn`);
  await deck.locator('[data-tool="undo"]').click();
  await expect(title).toHaveText(`${first[0]} của tôi`);
  await expect(texts.nth(1)).toHaveText(first[1]);
  expect(await exported(page, id)).toContain(`${first[0]} của tôi`);
  expect(errors).toEqual([]);
});

test('a refused answer, Stop, a text the AI keeps, and a deck that changed meanwhile save nothing', async ({page}) => {
  const {deck, errors, id, title: name, slide, box, tools, status} = await openEditor(page, 'Ask refused');
  const saved = await exported(page, id), title = slide.locator('h2 [data-field]'), before = await title.textContent();
  await title.click();
  await tools.locator('[data-block="ask"]').click();
  await box.getByRole('button', {name: 'Gửi'}).click();
  await expect(box.locator('.ask-error')).toHaveText(/^Hãy gõ điều cần đổi/);
  await ask(box, 'NUMBER');
  await expect(box.locator('.ask-error')).toHaveText('Câu trả lời của AI có “987”, không có trong đoạn chữ lẫn trong nguồn. Chưa có gì thay đổi. Hãy thử lại, hoặc tự gõ nếu điều đó đúng.');
  await expect(box.locator('textarea')).toHaveValue('NUMBER');
  await expect(title).toHaveText(before);
  await expect(title).toHaveAttribute('contenteditable', 'plaintext-only');
  await picture(page, 'deck-ask-refused-light');

  await ask(box, 'WAIT');
  await expect(status).toHaveText('The AI is writing. Nothing is saved.');
  await expect(title).toHaveAttribute('contenteditable', 'false');
  await expect(box.locator('.ask-running .ask-note')).toHaveText(/^AI đang viết/);
  await picture(page, 'deck-ask-running-light');
  await box.getByRole('button', {name: 'Dừng'}).click();
  await expect(box.locator('.ask-error')).toHaveText('Đã dừng. Chưa có gì thay đổi.', {timeout: 15000});
  await expect(title).toHaveText(before);

  await ask(box, 'SAME');
  await expect(box.locator('.ask-answer .ask-note')).toHaveText('AI giữ nguyên đoạn chữ.');
  await expect(box.getByRole('button', {name: 'Áp dụng'})).toBeHidden();
  await box.getByRole('button', {name: 'Bỏ', exact: true}).click();

  // The deck changes behind the editor while the answer waits.
  await tools.locator('[data-block="ask"]').click();
  await ask(box, 'Nói rõ hơn');
  await expect(title).toHaveText(`${before} rõ hơn`);
  const field = await title.getAttribute('data-field');
  const changed = await page.evaluate(async ({id, field}) => {
    const {version} = state.edit;
    return (await fetch(`/api/generations/${id}/slides`, {method: 'PUT', headers: {'x-distill': token, 'content-type': 'application/json'}, body: JSON.stringify({version, changes: [{field, span: '', text: 'Chữ của cửa sổ khác'}]})})).status;
  }, {id, field});
  expect(changed).toBe(200);
  const other = await exported(page, id);
  await box.getByRole('button', {name: 'Áp dụng'}).click();
  await expect(box.locator('.ask-error')).toHaveText(/^Đoạn chữ đã thay đổi sau khi bạn yêu cầu/);
  await expect(title).toHaveText(before);
  expect(await exported(page, id)).toBe(other);
  expect(other).not.toBe(saved);

  // The Jobs view names the work, and has no retry and no transcript form for it.
  await page.keyboard.press('Escape');
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  await page.goto('/#jobs');
  // Only the refused one is listed; the finished and the stopped ones are not.
  const asks = page.locator('.job-item').filter({hasText: `Ask AI: ${name}`});
  await expect(asks).toHaveCount(1);
  await asks.click();
  await expect(page.locator('#job-detail')).toContainText('New words for a selected text, asked in the editor');
  await expect(page.locator('#job-detail')).toContainText('“987”');
  await expect(page.locator('#retry-form, #recover-form')).toHaveCount(0);
  await expect(page.locator('#job-detail').getByRole('button', {name: 'Open the slides'})).toBeVisible();
  await picture(page, 'jobs-ask-failed');
  expect(errors).toEqual([]);
});

test('a provider that may charge needs a yes for each request, and leaving edit mode stops the job', async ({page}) => {
  const {deck, errors, slide, box, tools, notice} = await openEditor(page, 'Ask paid');
  const sent = [];
  page.on('request', request => { if (/\/ask$/.test(request.url())) sent.push(request.postDataJSON()); });
  const title = slide.locator('h2 [data-field]'), before = await title.textContent(), dialog = page.locator('#ask-paid-dialog');
  await page.evaluate(() => { for (const item of [...state.library, ...state.recent || []]) if (item.id === state.readerId) { item.provider = 'deepseek'; item.metadata.provider_name = 'DeepSeek'; } });
  await title.click();
  await tools.locator('[data-block="ask"]').click();
  await earlier(page);
  await ask(box, 'Nói rõ hơn');
  await expect(dialog).toBeVisible();
  await expect(notice).toBeHidden({timeout: 2000});
  await expect(dialog).toContainText('DeepSeek wrote this piece and will write the new text.');
  await picture(page, 'ask-paid');
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(box.locator('.ask-form')).toBeVisible();
  expect(sent).toEqual([]);
  await ask(box, 'WAIT');
  await page.getByRole('button', {name: 'Approve and ask'}).click();
  await expect(box.locator('.ask-running .ask-note')).toHaveText(/^AI đang viết/);
  expect(sent.map(body => body.paid_usage_approved)).toEqual([true]);
  await expect(notice).toBeHidden({timeout: 1});
  const job = await page.evaluate(() => asking.job);
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  await expect(deck.locator('html')).not.toHaveClass(/editing/);
  await expect.poll(async () => (await (await page.request.get(`/api/jobs/${job}`)).json()).state, {timeout: 15000}).toBe('cancelled');
  await expect(deck.locator('.slide-frame.is-current h2')).toHaveText(before);
  expect(errors).toEqual([]);
});

test('on a narrow screen the box is a sheet at the bottom, and dark colours keep it readable', async ({page}) => {
  const {deck, errors, slide, box, tools, notice} = await openEditor(page, 'Ask phone');
  const title = slide.locator('h2 [data-field]'), before = await title.textContent();
  await theme(page, deck, 'dark');
  await title.click();
  await tools.locator('[data-block="ask"]').click();
  await ask(box, 'Nói rõ hơn');
  await expect(title).toHaveText(`${before} rõ hơn`);
  await picture(page, 'deck-ask-answer-dark');
  await box.getByRole('button', {name: 'Bỏ', exact: true}).click();

  await page.setViewportSize({width: 390, height: 844});
  const field = await title.getAttribute('data-field'), text = deck.locator(`.slide [data-field="${field}"]`).first();
  await text.scrollIntoViewIfNeeded();
  await text.click();
  await tools.locator('[data-block="ask"]').click();
  await expect(box).toBeVisible();
  const frame = await page.locator('#reader-frame').boundingBox(), sheet = await box.boundingBox();
  expect(Math.abs(sheet.x - frame.x)).toBeLessThan(2);
  expect(Math.abs(sheet.width - frame.width)).toBeLessThan(18);
  expect(Math.abs(sheet.y + sheet.height - frame.y - frame.height)).toBeLessThan(2);
  await picture(page, 'deck-ask-form-phone-dark');
  await box.locator('[data-quick="simpler"]').click();
  await expect(text).toHaveText(`${before} rõ hơn`);
  // The new text can be read above the sheet.
  const [read, over] = [await text.boundingBox(), await box.boundingBox()];
  expect(read.y + read.height).toBeLessThanOrEqual(over.y);
  await picture(page, 'deck-ask-answer-phone-dark');
  await box.getByRole('button', {name: 'Áp dụng'}).click();
  await expect(notice).toHaveText('AI text applied and saved. Undo takes it back.');
  await expect(text).toHaveText(`${before} rõ hơn`);
  expect(errors).toEqual([]);
});

// Change editor-finishing, M3: Ask AI on a text of the interactive page, on a finished page made by the test engine.
// The fixture provider answers (see ask-ai-deck.spec.js).
const {test, expect} = require('@playwright/test');
const fs = require('node:fs/promises');
const path = require('node:path');
const pictures = process.env.DISTILL_ASK_PICTURES;

async function picture(page, name) {
  if (!pictures) return;
  await fs.mkdir(pictures, {recursive: true});
  await page.screenshot({path: path.join(pictures, `${name}.png`), animations: 'disabled'});
}

const made = [];
test.afterEach(async ({page}) => {
  if (!made.length) return;
  await page.goto('/#new');
  await page.evaluate(async ids => {
    for (const id of ids) await fetch(`/api/generations/${id}`, {method: 'DELETE', headers: {'x-distill': token}});
  }, made.splice(0));
});

async function openEditor(page, language = 'en') {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.setViewportSize({width: 1400, height: 900});
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  const id = await page.evaluate(async language => {
    const response = await fetch('/api/_test/page-piece', {method: 'POST', headers: {'x-distill': token, 'content-type': 'application/json'}, body: JSON.stringify({language})});
    if (!response.ok) throw new Error(await response.text());
    return (await response.json()).generation_id;
  }, language);
  made.push(id);
  await page.evaluate(id => openPage(id, false), id);
  const reader = page.frameLocator('#reader-frame');
  await expect(reader.locator('h1')).toBeVisible();
  await page.getByRole('button', {name: 'Edit page'}).click();
  await expect(reader.locator('html')).toHaveClass(/editing/);
  return {id, reader, errors, box: reader.locator('.ask-box'), tools: reader.locator('.ask-tools'), status: page.locator('#edit-status'), notice: page.locator('#notice')};
}
const theme = async (page, reader, value) => { await page.evaluate(value => { document.documentElement.dataset.theme = value; }, value); await reader.locator('html').evaluate((root, value) => { root.dataset.theme = value; }, value); };
const exported = async (page, id) => (await page.request.get(`/api/generations/${id}/export`)).text();
// The app's notice of earlier work, such as the one that tells that a new piece is being made, stays for 12 seconds.
const earlier = page => page.evaluate(() => notice('Your request is saved. Completed work will be kept if processing stops.'));
const ask = async (box, request, button = 'Ask') => { await box.locator('textarea').fill(request); await box.getByRole('button', {name: button, exact: true}).click(); };

test('a text of a page: the answer shows in place, nothing is saved before Apply, and one Undo takes it back', async ({page}) => {
  const {id, reader, errors, box, tools, status, notice} = await openEditor(page);
  await theme(page, reader, 'light');
  const saved = await exported(page, id);
  // An idea in the panel, with typing in another text that is not saved yet.
  await reader.locator('.idea-card .idea-node:visible').first().click();
  const summary = reader.locator('.detail-summary [data-field]'), before = await summary.textContent();
  await reader.locator('[data-field="main_question"]').fill('My own question?');
  await expect(status).toHaveText('1 change not saved yet.');
  await summary.click();
  await expect(tools).toBeVisible();
  await expect(tools.getByRole('button', {name: 'Accept'})).toBeHidden();
  // The keyboard reaches it: Tab from the text, Enter, and Esc back to the text.
  await page.keyboard.press('Tab');
  await expect(tools.getByRole('button', {name: 'Ask AI'})).toBeFocused();
  await earlier(page);
  await page.keyboard.press('Enter');
  await expect(notice).toBeHidden({timeout: 2000});
  await expect(box.locator('[data-quick]')).toHaveText(['Shorter', 'Simpler', 'More formal', 'Fix the wording']);
  await expect(box.locator('.ask-name')).toContainText('Idea “');
  await expect(tools).toBeHidden();
  await picture(page, 'page-ask-form-light');
  await page.keyboard.press('Escape');
  await expect(box).toBeHidden();
  await expect(summary).toBeFocused();
  await expect(tools).toBeVisible();

  await tools.getByRole('button', {name: 'Ask AI'}).click();
  await ask(box, 'Say it more clearly');
  await expect(summary).toHaveText(`${before} more clearly`);
  await expect(status).toHaveText('Read the new text, then choose Apply or Discard.');
  await expect(summary).toHaveAttribute('contenteditable', 'false');
  await expect(page.locator('#edit-save')).toBeDisabled();
  await expect(notice).toBeHidden({timeout: 1});
  await picture(page, 'page-ask-answer-light');
  await earlier(page);
  await box.getByRole('button', {name: 'Try again'}).click();
  await expect(notice).toBeHidden({timeout: 2000});
  await expect(box.getByRole('button', {name: 'Before'})).toBeVisible();
  // Nothing else on the page can be pressed while the answer waits.
  const hides = await reader.locator('.edit-hide[aria-pressed="true"]').count();
  await reader.locator('.detail-panel .edit-hide').first().click();
  expect(await reader.locator('.edit-hide[aria-pressed="true"]').count()).toBe(hides);
  await box.getByRole('button', {name: 'Before'}).click();
  await expect(summary).toHaveText(before);
  expect(await exported(page, id)).toBe(saved);
  await box.getByRole('button', {name: 'Discard'}).click();
  await expect(summary).toHaveText(before);
  await expect(summary).toHaveAttribute('contenteditable', 'plaintext-only');
  await expect(status).toHaveText('1 change not saved yet.');

  await tools.getByRole('button', {name: 'Ask AI'}).click();
  await ask(box, 'Say it more clearly');
  await box.getByRole('button', {name: 'Apply'}).click();
  await expect(notice).toHaveText('AI text applied and saved. Undo takes it back.');
  await expect(summary).toHaveText(`${before} more clearly`);
  await expect(reader.locator('.detail-summary .ai-mark')).toHaveText('AI edit');
  await expect(reader.locator('.detail-summary .ai-mark')).toBeVisible();
  const now = await exported(page, id);
  expect(now).toContain(`${before} more clearly`);
  expect(now).toContain('My own question?');
  expect(now).not.toMatch(/ai-mark|AI edit|ask-box|ai_texts/);
  await theme(page, reader, 'light');
  await summary.click();
  await expect(tools.getByRole('button', {name: 'Accept'})).toBeVisible();
  await picture(page, 'page-ask-mark-light');

  // One Undo takes back the AI's text alone; the next one the person's own typing.
  await reader.getByRole('button', {name: 'Undo (2)'}).click();
  await expect(notice).toHaveText('Undone.');
  await expect(summary).toHaveText(before);
  await expect(reader.locator('[data-field="main_question"]')).toHaveText('My own question?');
  await reader.getByRole('button', {name: 'Undo (1)'}).click();
  await expect(reader.locator('[data-field="main_question"]')).not.toHaveText('My own question?');
  expect(await exported(page, id)).toBe(saved);
  expect(errors).toEqual([]);
});

test('the mark goes when a person types or accepts; a refused answer and Stop change nothing', async ({page}) => {
  const {id, reader, errors, box, tools, notice, status} = await openEditor(page, 'vi');
  const title = reader.locator('[data-field="title"]'), question = reader.locator('[data-field="main_question"]');
  const mark = field => reader.locator(`[data-field="${field}"] + .ai-mark`);
  for (const [text, name] of [[title, 'title'], [question, 'main_question']]) {
    await text.click();
    await tools.getByRole('button', {name: 'Hỏi AI'}).click();
    await box.locator('[data-quick="simpler"]').click();
    await box.getByRole('button', {name: 'Áp dụng'}).click();
    await expect(notice).toHaveText('AI text applied and saved. Undo takes it back.');
    await expect(mark(name)).toBeVisible();
    await expect(mark(name)).toHaveText('AI sửa');
    await page.evaluate(() => { document.getElementById('notice').textContent = ''; });
  }
  // The library and the header take the new title.
  await expect(page.locator('#reader-title')).toHaveText(/ rõ hơn$/);
  await title.click();
  await page.keyboard.press('End');
  await page.keyboard.type('!');
  await expect(mark('title')).toBeHidden();
  await expect(mark('main_question')).toBeVisible();
  await question.click();
  await tools.getByRole('button', {name: 'Chấp nhận'}).click();
  await expect(mark('main_question')).toBeHidden();
  await expect(status).toHaveText('1 change not saved yet.');
  await page.getByRole('button', {name: 'Save changes'}).click();
  await expect(notice).toHaveText('Page saved.');
  await page.getByRole('button', {name: 'Edit page'}).click();
  await expect(reader.locator('.edit-tools')).toBeVisible();
  await expect(reader.locator('.ai-mark')).toHaveCount(0);

  const saved = await exported(page, id), before = await question.textContent();
  await question.click();
  await tools.getByRole('button', {name: 'Hỏi AI'}).click();
  await ask(box, 'NAME', 'Gửi');
  await expect(box.locator('.ask-error')).toContainText('“Zorblatt Quill”, không có trong đoạn chữ lẫn trong nguồn');
  await ask(box, 'WAIT', 'Gửi');
  await expect(box.locator('.ask-running .ask-note')).toHaveText(/^AI đang viết/);
  await expect(question).toHaveAttribute('contenteditable', 'false');
  await page.keyboard.press('Escape');
  await expect(box.locator('.ask-error')).toHaveText('Đã dừng. Chưa có gì thay đổi.', {timeout: 15000});
  await expect(question).toHaveText(before);
  await expect(question).toHaveAttribute('contenteditable', 'plaintext-only');
  expect(await exported(page, id)).toBe(saved);
  expect(errors).toEqual([]);
});

test('on a narrow screen the box is a sheet at the bottom; dark colours', async ({page}) => {
  const {reader, errors, box, tools, notice} = await openEditor(page);
  await theme(page, reader, 'dark');
  await reader.locator('.idea-card .idea-node:visible').first().click();
  const summary = reader.locator('.detail-summary [data-field]'), before = await summary.textContent();
  await summary.click();
  await tools.getByRole('button', {name: 'Ask AI'}).click();
  await picture(page, 'page-ask-form-dark');
  await page.keyboard.press('Escape');
  await page.setViewportSize({width: 390, height: 844});
  await summary.scrollIntoViewIfNeeded();
  await summary.click();
  await tools.getByRole('button', {name: 'Ask AI'}).click();
  const frame = await page.locator('#reader-frame').boundingBox(), sheet = await box.boundingBox();
  expect(Math.abs(sheet.x - frame.x)).toBeLessThan(2);
  expect(Math.abs(sheet.width - frame.width)).toBeLessThan(18);
  expect(Math.abs(sheet.y + sheet.height - frame.y - frame.height)).toBeLessThan(2);
  await picture(page, 'page-ask-form-phone-dark');
  await box.locator('[data-quick="formal"]').click();
  await expect(summary).toHaveText(`${before} more clearly`);
  const read = await summary.boundingBox(), over = await box.boundingBox();
  expect(read.y + read.height).toBeLessThanOrEqual(over.y);
  await picture(page, 'page-ask-answer-phone-dark');
  await box.getByRole('button', {name: 'Apply'}).click();
  await expect(notice).toHaveText('AI text applied and saved. Undo takes it back.');
  await expect(summary).toHaveText(`${before} more clearly`);
  expect(errors).toEqual([]);
});

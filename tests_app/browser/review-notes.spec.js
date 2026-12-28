const {test, expect} = require('@playwright/test');
const fs = require('node:fs');
const path = require('node:path');
const {pathToFileURL} = require('node:url');

// Change small-fixes, item A: a review note names an idea, a relationship or a passage by its words, not by the id the
// app gave it. The browser server writes these pages before the suite starts (engine/src/test_notes.rs through
// engine/src/test_pages.rs): the coffee piece of the other specs, invented text, with notes written the way the
// reviewing model writes them. Two ids in them name nothing in the piece; they go with their punctuation.
//
// REVIEW_NOTES_DIR points the specs at another folder of the same pages (to draw them with another engine build);
// SF_SHOTS is a folder where the last test keeps a screenshot of each case. Neither is set in a normal run.
const DIR = process.env.REVIEW_NOTES_DIR ? path.resolve(process.env.REVIEW_NOTES_DIR) : path.resolve('.feasibility/review-notes');
const fixture = name => pathToFileURL(path.join(DIR, `${name}.html`)).href;
const SHOTS = process.env.SF_SHOTS || '';

// The ids the app writes (idea, synthesised idea, passage, frame read from the screen), as a reader would see them.
const ID = /(^|[^A-Za-z0-9_])(extraction_\d{4,}_[A-Za-z0-9]|s\d{2}g\d{4}_[A-Za-z0-9]|s\d{6}|screen-\d{6})/;

const UNIT = 'Kiểm tra nguồn: Câu về “Truyền nhiệt đối lưu” không có trong 3:30 (xem 1:00).';
const RELATIONSHIP = 'Kiểm tra nguồn: “Lưu lượng gió → tăng truyền nhiệt đối lưu → Truyền nhiệt đối lưu” chỉ là suy luận từ 3:30.';
const CONCLUSION = [
  'Kết luận bỏ phạm vi so sánh: nguồn (6:30) chỉ nói về một đợt rang.',
  'Ngoài ra “Tốc độ tăng nhiệt (RoR)”, 1:00 chưa đủ.',
];
const LIMITS = [
  '“Ba đường truyền nhiệt”: nguồn không nêu số liệu đo (3:30).',
  '“Truyền nhiệt đối lưu → làm RoR tăng → Tốc độ tăng nhiệt (RoR)”: nguồn không nói rõ chiều nhân quả.',
  'Mọi con số là số liệu minh họa để kiểm thử.',
  'Một ý không còn trong bài.',
  'Nhận định này chỉ là lời người nói.',
];
const OLD_LIMIT = 'Authored fixture; numbers are teaching examples, not measurements.';
const HOSTILE = '<img src=x onerror="window.__noteXss=1"> & "q"';

// The frames of the deck by what their slide is: the summary, the limits, and every other one.
const RECAP = '.slide-frame:has(.kind-recap)';
const LIMITS_FRAME = '.slide-frame:has(.kind-limits)';
const CITING = '.slide-frame:not(:has(.kind-recap, .kind-limits))';

// Nothing leaves the machine: the page makes no request and raises no error.
function watch(page, context) {
  const problems = [];
  page.on('pageerror', error => problems.push(error.message));
  page.on('console', message => { if (message.type() === 'error') problems.push(message.text()); });
  page.on('request', request => { if (/^https?:/.test(request.url())) problems.push(`remote request ${request.url()}`); });
  return context.setOffline(true).then(() => problems);
}

const limitsBox = page => page.locator('details.limitation-box', {has: page.locator('summary', {hasText: 'Phạm vi và giới hạn'})});
const idea = (page, title) => page.locator('#chapter-notes .note-idea-title', {hasText: title}).first();
const show = async (page, number) => {
  await page.evaluate(n => { location.hash = `#slide-${n}`; }, number);
  await expect(page.locator(`#slide-${number}`)).toHaveClass(/is-current/);
  await page.waitForTimeout(250);
};

test('page: the overview, the limits and the detail of an idea read in words', async ({page, context}) => {
  const problems = await watch(page, context);
  await page.goto(fixture('page'));
  await expect(page.locator('#global-limitations .caveat p')).toHaveText(CONCLUSION);
  await limitsBox(page).locator('summary').click();
  await expect(limitsBox(page).locator('li')).toHaveText([...LIMITS, OLD_LIMIT]);
  await idea(page, 'Ba đường truyền nhiệt').click();
  await expect(page.locator('#detail-content p.caveat')).toHaveText([UNIT]);
  await idea(page, 'Lưu lượng gió').click();
  await expect(page.locator('#detail-content .relationship-button small').first()).toHaveText(RELATIONSHIP);
  // Nothing the reader can see names an id of the app.
  expect(await page.evaluate(() => document.body.innerText)).not.toMatch(ID);
  expect(problems).toEqual([]);
});

test('page without scripts: the notes under each idea and the source with its time marks', async ({browser}) => {
  const context = await browser.newContext({javaScriptEnabled: false});
  const page = await context.newPage();
  await page.goto(fixture('page'));
  await expect(page.locator('noscript p.caveat, p.caveat')).toHaveText([UNIT]);
  // Each passage has its time in bold, not its id.
  const marks = page.locator('details p > b');
  await expect(marks).toHaveCount(16);
  const texts = await marks.allTextContents();
  expect(texts.slice(0, 3)).toEqual(['0:00', '0:30', '1:00']);
  for (const text of texts) expect(text).toMatch(/^\d+:\d{2}$/);
  expect(await page.evaluate(() => document.body.innerText)).not.toMatch(ID);
  await context.close();
});

test('deck: the speaker notes, the summary slide and the limits slide read in words', async ({page, context}) => {
  await page.setViewportSize({width: 1280, height: 720});
  const problems = await watch(page, context);
  await page.goto(fixture('deck'));
  // The notes of the slide that cites the idea (the first points slide).
  await expect(page.locator(`${CITING} aside.notes ul.caveats li`)).toHaveText([UNIT]);
  // The caveats of the conclusion and the limitations are in the notes of their slides, all of them, not on the slides
  // (change slide-face-notes).
  await expect(page.locator(`${RECAP} aside.notes ul.caveats li`)).toHaveText(CONCLUSION);
  await expect(page.locator('.slide.kind-recap .caveats')).toHaveCount(0);
  await expect(page.locator(`${LIMITS_FRAME} aside.notes ul.limitations li`)).toHaveText([...LIMITS, OLD_LIMIT]);
  await expect(page.locator('.slide.kind-limits li')).toHaveCount(0);
  await expect(page.locator('.slide.kind-limits .limits-line')).toHaveText('Nội dung này có điểm cần lưu ý khi dùng lại, xem ghi chú người trình bày.');
  // The notes are on view in the notes panel, and the words are what the presenter reads.
  await show(page, 6);
  await page.locator('#notes-toggle').click();
  await expect(page.locator('#slide-6 aside.notes ul.caveats li, aside.notes:visible ul.caveats li').first()).toContainText('“Truyền nhiệt đối lưu”');
  expect(await page.evaluate(() => document.documentElement.textContent)).not.toMatch(ID);
  expect(problems).toEqual([]);
});

test('the editor of the deck reads in words too', async ({page}) => {
  const words = async selector => [...new Set(await page.locator(selector).allTextContents())];
  await page.goto(fixture('deck-edit'));
  await expect(page.locator(`${RECAP} aside.notes ul.caveats li`).first()).toBeAttached();
  expect(await words(`${RECAP} aside.notes ul.caveats li`)).toEqual(CONCLUSION);
  expect(await words(`${CITING} aside.notes ul.caveats li`)).toEqual([UNIT]);
  expect(await page.evaluate(() => document.documentElement.textContent)).not.toMatch(ID);
});

test('a title that is markup stays text in the notes of the page and of the deck', async ({page, context}) => {
  const problems = await watch(page, context);
  await page.goto(fixture('page-hostile'));
  await idea(page, 'Ba đường truyền nhiệt').click();
  const note = page.locator('#detail-content p.caveat');
  await expect(note).toContainText(`“${HOSTILE}”`);
  await expect(page.locator('#detail-content img')).toHaveCount(0);
  expect(await page.evaluate(() => window.__noteXss)).toBeUndefined();
  await page.goto(fixture('deck-hostile'));
  await expect(page.locator(`${CITING} aside.notes ul.caveats li`)).toContainText(`“${HOSTILE}”`);
  await expect(page.locator('aside.notes img, .slide img')).toHaveCount(0);
  expect(await page.evaluate(() => window.__noteXss)).toBeUndefined();
  expect(problems).toEqual([]);
});

// A screenshot of each case, to see the notes as a reader does. It asserts nothing, so the same test draws the pages
// of another build: SF_SHOTS=<folder> and, for a build before this change, REVIEW_NOTES_DIR=<its pages>.
test('keeps a screenshot of the page and of the deck when SF_SHOTS is set', async ({page}) => {
  test.skip(!SHOTS, 'SF_SHOTS is not set');
  fs.mkdirSync(SHOTS, {recursive: true});
  await page.setViewportSize({width: 1280, height: 900});
  await page.goto(fixture('page'));
  await limitsBox(page).locator('summary').click();
  await limitsBox(page).scrollIntoViewIfNeeded();
  await page.waitForTimeout(300);
  await page.screenshot({path: path.join(SHOTS, 'page-overview-and-limits.png')});
  await idea(page, 'Ba đường truyền nhiệt').click();
  await page.waitForTimeout(300);
  await page.locator('#detail-content').screenshot({path: path.join(SHOTS, 'page-idea-detail.png')});
  await page.setViewportSize({width: 1600, height: 1000});
  await page.goto(fixture('deck'));
  for (const [number, name] of [[9, 'deck-summary-slide'], [10, 'deck-limits-slide']]) {
    await show(page, number);
    await page.screenshot({path: path.join(SHOTS, `${name}.png`)});
  }
  await show(page, 6);
  await page.locator('#notes-toggle').click();
  await page.waitForTimeout(400);
  await page.screenshot({path: path.join(SHOTS, 'deck-speaker-notes.png')});
});

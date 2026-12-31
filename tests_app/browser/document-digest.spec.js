// Change paper-profile (T8): the digest of a paper on its page and in its editor. The piece is the invented mango paper of the
// engine's test data (test_digest_piece.rs): five stops, one without a question, ideas under ideas, a figure at the stop "Methods".
const {test, expect} = require('@playwright/test');
const fs = require('node:fs');
const path = require('node:path');
const {noSideways, watch} = require('./document-tools');
const pictures = process.env.DISTILL_DOCUMENT_PICTURES;
const picture = async (page, name) => { if (pictures) { fs.mkdirSync(pictures, {recursive: true}); await page.screenshot({path: path.join(pictures, `${name}.png`), animations: 'disabled'}); } };

const made = [];
async function piece(page, digest = 'whole') {
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  const id = await page.evaluate(async digest => (await (await fetch('/api/_test/digest-piece', {method: 'POST', headers: {'x-distill': token, 'Content-Type': 'application/json'}, body: JSON.stringify({digest})})).json()).generation_id, digest);
  expect(id).toBeTruthy();
  made.push(id);
  return id;
}
test.afterEach(async ({page}) => {
  if (!made.length) return;
  await page.goto('/#new');
  await page.evaluate(async ids => { for (const id of ids) await fetch(`/api/generations/${id}`, {method: 'DELETE', headers: {'x-distill': token}}); }, made.splice(0));
});
test.use({viewport: {width: 1700, height: 900}});
const pageOf = id => `/api/generations/${id}/page`;
const LEVELS = ['Cốt lõi', 'Ý chính', 'Chi tiết'];
const level = (page, name) => page.locator('.depth label', {hasText: name});
const stop = (page, at) => page.locator('.chapter-note').nth(at);
/** The texts that a reader sees in the stops, one for each piece of the page. The document's own words are not counted. */
const seen = page => page.evaluate(() => [...document.querySelectorAll('.chapter-list :is(h3,h4,p,dt,.note-idea-title,.claim-mark,.source-link,.card-none,.figure-section)')].filter(node => node.checkVisibility() && !node.closest('.term-note')).map(node => node.textContent.trim()));

test('AC-P17: each level shows what the table says, and a deeper level misses nothing', async ({page}) => {
  const errors = watch(page);
  await page.goto(pageOf(await piece(page)));
  const radio = name => level(page, name).locator('input');
  await expect(page.locator('.depth')).toHaveCount(1);
  await expect(page.locator('.depth legend')).toHaveText('Bạn muốn đọc lướt hay đọc kỹ?');
  await expect(page.locator('.depth label>span')).toHaveText(LEVELS);
  await expect(page.locator('.mode-toggle')).toHaveCount(0);
  await expect(radio('Ý chính')).toBeChecked();
  for (const time of await page.locator('.depth small').allTextContents()) expect(time).toMatch(/^[1-9]\d* phút$/);

  // Main points: the question, the result, the answer, the main ideas with their place, the figure of the stop.
  await expect(stop(page, 0).locator('.stop-question')).toHaveText('Sấy chậm có giữ được màu xoài không?');
  await expect(stop(page, 0).locator('.verdict')).toHaveText('Có.');
  await expect(stop(page, 0).locator('.stop-answer')).toHaveText('Có. Lát sấy ở 45 °C giữ 91,4% màu vàng, lát sấy ở 65 °C chỉ giữ 62,8%.');
  await expect(stop(page, 0).locator('.stop-reply .digest-meta .source-link')).toHaveText('trang 1');
  await expect(stop(page, 4).locator('.stop-answer')).toHaveText(/^Một phần\. Nên, nếu màu/);
  await expect(stop(page, 1).locator('.verdict')).toHaveCount(0);
  await expect(stop(page, 2).locator('.note-idea:visible .note-idea-title')).toHaveText(['Sấy trong tủ, đo màu và Tg']);
  await expect(stop(page, 2).locator('.figure-section')).toBeVisible();
  await expect(page.locator('.paper-card')).toBeVisible();
  const main = await seen(page);

  await level(page, 'Cốt lõi').click();
  await expect(radio('Cốt lõi')).toBeChecked();
  await expect(page.locator('.paper-card')).toBeHidden();
  await expect(page.locator('.stop-figures .figure-section')).toBeHidden();
  await expect(page.locator('.stop-question:visible')).toHaveCount(4);
  await expect(stop(page, 2).locator('.note-idea:visible')).toHaveCount(0);
  // The stop whose question did not pass the checks has no question: it shows its checked ideas at each level.
  await expect(stop(page, 3).locator('.stop-question')).toHaveCount(0);
  await expect(stop(page, 3).locator('.note-idea:visible')).toHaveCount(3);
  const essence = await seen(page);

  await level(page, 'Chi tiết').click();
  await expect(stop(page, 2).locator('.note-idea:visible .note-idea-title')).toHaveText(['Sấy trong tủ, đo màu và Tg', 'Màu được đọc bằng máy', 'Lát dày 5 mm']);
  await expect(stop(page, 2).locator('.stop-more')).toHaveText('Chi tiết trong mục này');
  await expect(stop(page, 2)).toContainText('Chỉ đo màu vàng.');
  await expect(stop(page, 1).locator('.stop-more')).toHaveText('Nghiên cứu khác nói gì');
  await expect(stop(page, 1).locator('.stop-more+.note-ideas .claim-mark')).toHaveText('Nghiên cứu khác [1]');
  const detail = await seen(page);
  const missing = (short, long) => { const left = [...long]; return short.filter(text => { const at = left.indexOf(text); if (at >= 0) left.splice(at, 1); return at < 0; }); };
  expect(essence.length).toBeLessThan(main.length);
  expect(main.length).toBeLessThan(detail.length);
  expect(missing(essence, main)).toEqual([]);
  expect(missing(main, detail)).toEqual([]);
  expect(errors).toEqual([]);
});

test('AC-P15: the card says "not stated" only when the document does not state it', async ({page}) => {
  await page.goto(pageOf(await piece(page)));
  const line = name => page.locator('.paper-card dl>div', {has: page.locator('dt', {hasText: name})});
  await expect(stop(page, 0).locator('.paper-card dt')).toHaveText(['Loại nghiên cứu', 'Hỏi điều gì', 'Nghiên cứu trên gì', 'Làm thế nào', 'Thấy điều gì', 'Tác giả kết luận', 'Giới hạn']);
  await expect(line('Thấy điều gì').locator('dd')).toContainText('Lát sấy ở 45 °C giữ 91,4% màu vàng');
  await expect(line('Thấy điều gì').locator('.source-link').first()).toHaveText('trang 1');
  await expect(line('Giới hạn').locator('dd')).toHaveText('Bài không nêu');
  await expect(line('Làm thế nào').locator('dd')).toHaveText('Distill chưa viết được dòng này đúng với bài. Bài có thể có nêu.');
  await expect(page.locator('.paper-card')).toHaveCount(1);
});

test('AC-P16: every idea says whose claim it is, with a word and an icon, also in the panel and the other views', async ({page}) => {
  await page.goto(pageOf(await piece(page)));
  await level(page, 'Chi tiết').click();
  const mark = id => page.locator(`.note-idea[data-idea="${id}"] .claim-mark`);
  for (const [id, words] of [['u_colour', 'Của bài này'], ['u_apple', 'Nghiên cứu khác [2]'], ['u_sugar', 'Tác giả diễn giải'], ['u_tip', 'Distill thêm'], ['u_end', 'Chưa rõ của ai']]) {
    await expect(mark(id)).toHaveText(words);
    await expect(mark(id).locator('svg')).toBeVisible();
  }
  await expect(page.locator('.note-idea')).toHaveCount(await page.locator('.note-idea .claim-mark').count());
  await expect(page.locator('.idea-node[data-unit-id="u_end"] .claim-mark')).toHaveText('Chưa rõ của ai');
  await page.locator('.idea-node[data-unit-id="u_end"]').click();
  await expect(page.locator('#detail-content>.claim-mark')).toHaveText('Chưa rõ của ai');
});

test('the first use of a term opens its meaning with mouse and keys, and says where the meaning is from', async ({page}) => {
  await page.goto(pageOf(await piece(page)));
  // The word stands in several texts of this level; only its first use is a button.
  const words = page.locator('.term');
  await expect(words).toHaveCount(1);
  const tg = words.first(), note = page.locator('.term-note:visible');
  await expect(tg).toHaveText('Tg');
  await expect(note).toHaveCount(0);
  await tg.click();
  await expect(tg).toHaveAttribute('aria-expanded', 'true');
  await expect(note).toContainText('Nhiệt độ mà chất rắn cứng, giòn bắt đầu mềm ra.');
  await expect(note.locator('.term-from')).toHaveText('Distill thêm, không có trong bài');
  await page.keyboard.press('Escape');
  await expect(note).toHaveCount(0);
  await expect(tg).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(note).toHaveCount(1);
  // Each level has its own first use: here the idea "Goal" of the first stop, and at the highest level the answer of the third.
  for (const [name, place] of [['Chi tiết', '.note-idea[data-idea="u_goal"]'], ['Cốt lõi', '#chapter-3 .stop-answer']]) {
    await level(page, name).click();
    await expect(page.locator(`${place} .term`)).toHaveText('Tg');
    const all = await words.allTextContents();
    expect(new Set(all).size).toBe(all.length);
    await expect(note).toHaveCount(0);
  }
});

test('an idea opens in its place, a link to a hidden idea shows it, and the way back is there', async ({page}) => {
  const errors = watch(page);
  await page.goto(pageOf(await piece(page)));
  const colour = page.locator('.note-idea[data-idea="u_colour"]'), title = colour.locator('.note-idea-title');
  await expect(colour.locator('.note-explanation')).toBeHidden();
  await title.click();
  await expect(title).toHaveAttribute('aria-expanded', 'true');
  await expect(colour.locator('.note-explanation')).toBeVisible();
  await colour.locator('.quotes-button').click();
  await expect(colour.locator('blockquote')).toContainText('kept 91.4% of their yellow colour');
  // Its links to other ideas are in the panel, and the panel leads back to the stop.
  await colour.locator('.idea-panel').click();
  await expect(page.locator('#detail-panel')).toBeInViewport();
  await expect(page.locator('#detail-content h2')).toHaveText('Nhiệt thấp giữ được nhiều màu hơn');
  await expect(page.locator('.back-link')).toContainText('← Về');
  await page.locator('.back-link').click();
  await expect(colour.locator('.idea-panel')).toBeFocused();
  await title.click();
  await expect(colour.locator('.note-explanation')).toBeHidden();

  // The figure of a stop names an idea that Main points hide.
  const meter = page.locator('.note-idea[data-idea="u_meter"]'), link = page.locator('.stop-figures [data-select-unit="u_meter"]').first();
  await expect(meter).toBeHidden();
  await link.evaluate(node => node.scrollIntoView({block: 'center'}));
  await link.click();
  await expect(meter).toBeVisible();
  await expect(meter).toBeInViewport();
  await expect(meter.locator('.note-explanation')).toBeVisible();
  await expect(meter.locator('.note-idea-title')).toBeFocused();
  await expect(level(page, 'Ý chính').locator('input')).toBeChecked();
  await meter.locator('.idea-return').click();
  await expect(link).toBeInViewport();
  // The link of a figure that the level hides shows the level that has it.
  await level(page, 'Cốt lõi').click();
  await page.locator('#view-nav a', {hasText: 'Vùng nhiệt độ sấy'}).click();
  await expect(page.locator('.stop-figures .figure-section')).toBeInViewport();
  await expect(level(page, 'Ý chính').locator('input')).toBeChecked();
  expect(errors).toEqual([]);
});

test('the stop that is read stays in view when the level changes', async ({page}) => {
  await page.goto(pageOf(await piece(page)));
  await page.locator('.route-link').nth(3).click();
  await expect(page.locator('.route-stop').nth(3)).toHaveClass(/here/);
  for (const name of ['Chi tiết', 'Cốt lõi', 'Ý chính']) {
    await level(page, name).click();
    await expect(page.locator('.route-stop').nth(3)).toHaveClass(/here/);
    await expect(stop(page, 3).locator('.chapter-head h3')).toBeInViewport();
  }
});

test('AC-P18: a digest that failed says why in one line above the page of before', async ({page}) => {
  for (const [digest, words] of [['provider', 'Dịch vụ AI không trả về'], ['checks', 'không qua được bước kiểm tra của Distill']]) {
    await page.goto(pageOf(await piece(page, digest)));
    await expect(page.locator('.digest-failed')).toHaveCount(1);
    await expect(page.locator('.digest-failed')).toContainText(words);
    await expect(page.locator('.digest-failed')).toContainText('Trang này chỉ có các ý đã được kiểm tra.');
    await expect(page.locator('.depth,.stop-question,.paper-card,.claim-mark')).toHaveCount(0);
    await expect(page.locator('.mode-toggle')).toHaveCount(1);
    await expect(page.locator('.note-idea-title').first()).toHaveText('Sấy chậm có giữ được màu xoài không?');
  }
  await page.goto(pageOf(await piece(page, 'none')));
  await expect(page.locator('.mode-toggle')).toHaveCount(1);
  await expect(page.locator('.digest-failed,.depth')).toHaveCount(0);
});

test('the library keeps the level of a piece, and a saved file keeps it by itself', async ({page, browser}, testInfo) => {
  const id = await piece(page), frame = page.frameLocator('#reader-frame'), inFrame = name => frame.locator('.depth label', {hasText: name});
  const open = async () => { await page.goto('/#new'); await page.reload(); await page.evaluate(id => openPage(id), id); await expect(frame.locator('.route-stop').first()).toBeVisible(); };
  const kept = () => page.evaluate(async id => (await (await fetch(`/api/generations/${id}/last-stop`)).json()), id);
  await open();
  await expect(inFrame('Ý chính').locator('input')).toBeChecked();
  expect(await kept()).toEqual({stop: null});
  await inFrame('Chi tiết').click();
  await expect.poll(kept).toEqual({stop: null, level: 'detail'});
  await page.evaluate(() => localStorage.clear());
  await open();
  await expect(inFrame('Chi tiết').locator('input')).toBeChecked();
  await expect(frame.locator('.note-idea[data-idea="u_meter"]')).toBeVisible();

  const file = testInfo.outputPath('saved.html');
  fs.writeFileSync(file, await (await page.request.get(pageOf(id))).text());
  const context = await browser.newContext(), saved = await context.newPage(), errors = watch(saved);
  await saved.goto(`file:///${file.replace(/\\/g, '/')}`);
  await expect(level(saved, 'Ý chính').locator('input')).toBeChecked();
  await level(saved, 'Cốt lõi').click();
  await saved.reload();
  await expect(level(saved, 'Cốt lõi').locator('input')).toBeChecked();
  expect(errors).toEqual([]);
  await context.close();
});

test('AC-P19: the texts of the digest are changed, hidden and undone in the editor', async ({page}) => {
  const id = await piece(page), errors = watch(page), reader = page.frameLocator('#reader-frame');
  await page.evaluate(id => openPage(id), id);
  await expect(reader.locator('.route-stop').first()).toBeVisible();
  const edit = async () => { await page.locator('#page-edit').click(); await expect(reader.locator('.edit-tools')).toBeVisible(); await expect(reader.locator('.depth')).toBeVisible(); };
  // The notice of an earlier save can still be on screen, so it does not say that this save is done. The app leaves edit mode,
  // and shows the Edit page button again, only after its PUT succeeded.
  const save = async () => {
    await page.locator('#edit-save').click();
    await expect(page.locator('#page-edit')).toBeVisible();
    await expect(page.locator('#notice')).toContainText('Page saved.');
    await expect(reader.locator('.edit-tools')).toBeHidden();
    await expect(reader.locator('.depth')).toBeVisible();
  };
  const field = name => reader.locator(`[data-field="${name}"]`).first();
  const type = async (name, text) => { await field(name).click(); await page.keyboard.press('Control+A'); await page.keyboard.type(text); };
  await edit();
  await type('digest.stop.chapter_01.question', 'Sấy chậm có giữ màu không?');
  await type('digest.stop.chapter_01.answer', 'Có. Ở 45 °C lát giữ 91,4% màu vàng.');
  await type('digest.card.studied', 'Lát xoài của một giống');
  await type('digest.term.1', 'Nhiệt độ mà vật cứng bắt đầu mềm.');
  await expect(page.locator('#edit-status')).toHaveText('4 changes not saved yet.');
  await picture(page, 'digest-edit');
  await save();
  await expect(reader.locator('.stop-question').first()).toHaveText('Sấy chậm có giữ màu không?');
  await expect(reader.locator('.stop-answer').first()).toHaveText('Có. Ở 45 °C lát giữ 91,4% màu vàng.');
  await expect(reader.locator('.paper-card')).toContainText('Lát xoài của một giống');
  await reader.locator('.term:visible').first().click();
  await expect(reader.locator('.term-note:visible')).toContainText('Nhiệt độ mà vật cứng bắt đầu mềm.');

  // A text that is too long is not saved.
  await edit();
  await type('digest.term.1', 'x'.repeat(241));
  await expect(page.locator('#edit-status')).toHaveText('Meaning of “Tg”: a text is too long, 241 of 240 characters.');
  await page.keyboard.press('Escape');

  const eye = mark => reader.locator(`[data-hide='${JSON.stringify(mark)}']`).first();
  for (const mark of [{part: 'question', id: 'chapter_02'}, {part: 'answer', id: 'chapter_05'}, {part: 'card', id: 'limits'}, {part: 'meaning', id: 'Tg'}]) {
    await eye(mark).click();
    await expect(eye(mark)).toHaveAttribute('aria-pressed', 'true');
  }
  // The quote of an answer is the same part as that quote on an idea.
  await reader.locator('.stop-reply .quotes-button').first().click();
  await reader.locator('.stop-reply .edit-hide').first().click();
  await expect(reader.locator('.note-idea[data-idea="u_colour"] .evidence-entry')).toHaveClass(/part-hidden/);
  await expect(page.locator('#edit-status')).toHaveText('5 changes not saved yet.');
  await save();
  const file = await (await page.request.get(pageOf(id))).text(), exported = await (await page.request.get(`/api/generations/${id}/export`)).text(), release = await page.request.get(`/api/generations/${id}/release`);
  for (const html of [file, exported]) for (const gone of ['Vì sao cần nghiên cứu này?', 'Nên, nếu màu quan trọng', 'vật cứng bắt đầu mềm', 'kept 91.4% of their yellow']) expect(html.includes(gone), gone).toBe(false);
  if (release.ok()) expect(await release.text()).not.toContain('kept 91.4% of their yellow');
  await expect(reader.locator('.paper-card dt')).toHaveCount(6);
  await expect(reader.locator('.term')).toHaveCount(0);

  await edit();
  await reader.getByRole('button', {name: /^Hoàn tác/}).click();
  await expect(page.locator('#notice')).toContainText('Undone.');
  await expect(eye({part: 'meaning', id: 'Tg'})).toHaveAttribute('aria-pressed', 'false');
  await reader.getByRole('button', {name: /^Hoàn tác/}).click();
  await expect(field('digest.stop.chapter_01.question')).toHaveText('Sấy chậm có giữ được màu xoài không?');
  await expect(field('digest.term.1')).toHaveText('Nhiệt độ mà chất rắn cứng, giòn bắt đầu mềm ra.');
  expect(errors).toEqual([]);
});

test('AC-P19: Ask AI writes a text of the digest again', async ({page}) => {
  const id = await piece(page), reader = page.frameLocator('#reader-frame');
  await page.evaluate(id => openPage(id), id);
  await expect(reader.locator('.route-stop').first()).toBeVisible();
  await page.locator('#page-edit').click();
  const answer = reader.locator('[data-field="digest.stop.chapter_01.answer"]').first(), before = await answer.textContent();
  await answer.click();
  await reader.locator('.ask-tools').getByRole('button', {name: 'Hỏi AI'}).click();
  const box = reader.locator('.ask-box');
  await expect(box.locator('.ask-name')).toContainText('Answer of “Tổng quan”');
  await box.locator('textarea').fill('Viết rõ hơn');
  await box.getByRole('button', {name: 'Gửi', exact: true}).click();
  await box.getByRole('button', {name: 'Áp dụng', exact: true}).click({timeout: 20000});
  await expect(reader.locator('[data-field="digest.stop.chapter_01.answer"]+.ai-mark').first()).toBeVisible({timeout: 15000});
  expect(await answer.textContent()).not.toBe(before);
});

test('the page reads at each width in both themes, with clear marks and room for a finger', async ({page}) => {
  test.setTimeout(120000);
  const id = await piece(page), errors = watch(page);
  for (const [width, height] of [[1600, 900], [1280, 900], [900, 900], [375, 812]]) for (const theme of ['light', 'dark']) {
    await page.setViewportSize({width, height});
    await page.goto(pageOf(id));
    if (await page.evaluate(() => document.documentElement.dataset.theme) !== theme) await page.locator('#theme-toggle').click();
    if (width <= 1100) {
      await page.locator('.route-bar').click();
      await expect(page.locator('.depth')).toBeInViewport();
      await picture(page, `digest-${width}-${theme}-route`);
    }
    for (const box of await page.locator('.depth label').evaluateAll(nodes => nodes.map(node => node.getBoundingClientRect().height))) expect(box).toBeGreaterThanOrEqual(44);
    await level(page, 'Chi tiết').click();
    await page.keyboard.press('Escape');
    expect(await noSideways(page), `${width} ${theme}`).toBe(0);
    await page.locator('.term').first().evaluate(node => node.click());
    const low = await page.evaluate(() => {
      const channel = value => { const part = value / 255; return part <= .04045 ? part / 12.92 : ((part + .055) / 1.055) ** 2.4; };
      const light = ([r, g, b]) => .2126 * channel(r) + .7152 * channel(g) + .0722 * channel(b), numbers = colour => colour.match(/[\d.]+/g).map(Number);
      const ground = node => { for (let up = node; up; up = up.parentElement) { const colour = numbers(getComputedStyle(up).backgroundColor); if (colour.length < 4 || colour[3] === 1) return colour; } return [255, 255, 255]; };
      const found = [];
      document.querySelectorAll('.claim-mark,.verdict,.card-none,.term,.term-note,.term-from,.digest-meta,.quotes-button,.depth label span,.depth small,.depth legend,.stop-question,.stop-place,.chapter-head h3,.paper-card dt,.stop-more').forEach(node => {
        if (!node.checkVisibility()) return;
        const [a, b] = [light(numbers(getComputedStyle(node).color)), light(ground(node))].sort((x, y) => y - x), ratio = (a + .05) / (b + .05);
        if (ratio < 4.5) found.push(`${node.className || node.tagName} ${ratio.toFixed(2)}`);
      });
      return found;
    });
    expect(low, `${width} ${theme}`).toEqual([]);
    for (const at of [0, 1, 2, 3]) { await stop(page, at).evaluate(node => node.scrollIntoView({block: 'start', behavior: 'instant'})); await picture(page, `digest-${width}-${theme}-${at}`); }
  }
  // The focus is seen on the switch, a term and a button of quotes.
  await page.setViewportSize({width: 1280, height: 900});
  for (const target of ['.depth input:checked', '.term', '.quotes-button', '.note-idea-title']) {
    await page.locator(target).first().focus();
    await page.keyboard.press('Shift');
    expect(await page.evaluate(() => { const node = document.activeElement.closest('label') || document.activeElement; return getComputedStyle(node).outlineStyle; }), target).toBe('solid');
  }
  expect(errors).toEqual([]);
});

// F24: a stop with many sections shows one closed box for all of them, also without a digest and at each level.
test('many sections of a stop stand in one closed box that every way in opens, at each level and without a digest', async ({page}) => {
  const errors = watch(page), change = {};
  await page.route('**/api/generations/*/page', async route => {
    const answer = await route.fetch(), html = await answer.text();
    const body = html.replace(/(id="learning-data">)([\s\S]*?)(<\/script>)/, (_, start, text, end) => {
      const data = JSON.parse(text);
      data.document.groups.filter(group => !group.aside).forEach(group => { group.stop = 2; });
      change.count = data.document.groups.filter(group => !group.aside && group.ids.length).length;
      data.knowledge.units.forEach(unit => { unit.technical_terms = ['water activity']; });
      return start + JSON.stringify(data).replace(/</g, '\\u003c') + end;
    });
    await route.fulfill({response: answer, body});
  });
  for (const digest of ['whole', 'none']) {
    await page.goto(pageOf(await piece(page, digest)));
    const box = stop(page, 2).locator('.source-texts'), rows = box.locator('.source-text');
    expect(change.count).toBeGreaterThan(2);
    for (const name of digest === 'whole' ? LEVELS : [null]) {
      if (name) await level(page, name).click();
      await expect(page.locator('.source-texts')).toHaveCount(1);
      await expect(box.locator('>summary')).toHaveText(new RegExp(`^Đọc đoạn gốc \\(${change.count} phần\\)trang \\d`));
      await expect(rows).toHaveCount(change.count);
      await expect(page.locator('.source-text:visible')).toHaveCount(0);
      expect(await noSideways(page)).toBe(0);
    }
    if (digest === 'whole') {
      // F26: the terms of an idea are a small line, not larger than the explanation above them.
      const sizes = await page.locator('.note-idea[data-idea="u_colour"]').evaluate(idea => ['.technical-terms', '.digest-meta', '.note-explanation'].map(part => parseFloat(getComputedStyle(idea.querySelector(part)).fontSize)));
      expect(sizes[0]).toBe(sizes[1]);
      expect(sizes[0]).toBeLessThan(sizes[2]);
    }
    // A search result, then the evidence of an idea.
    await page.locator('#source-browser').evaluate(node => { node.open = true; });
    await page.locator('#source-search').fill('browning doubles');
    await page.locator('.source-found').click();
    await expect(box).toHaveAttribute('open', '');
    await expect(box.locator('.source-row.highlight')).toBeFocused();
    await expect(box.locator('.source-row.highlight')).toBeInViewport();
    // An opened box stays open at another level.
    if (digest === 'whole') { await level(page, LEVELS[0]).click(); await expect(box).toHaveAttribute('open', ''); await level(page, LEVELS[1]).click(); }
    await box.evaluate(node => { node.open = false; node.querySelectorAll('.source-text').forEach(row => { row.open = false; }); });
    const colour = page.locator('.note-idea[data-idea="u_colour"]');
    if (digest === 'whole') await colour.locator('.quotes-button').click();
    else await page.locator('.chapter-list .note-quotes').first().locator('summary').first().click();
    await page.locator('.chapter-list').getByRole('button', {name: 'Xem trong tài liệu gốc'}).first().click();
    await expect(box.locator('.source-text[open] .source-row.highlight').first()).toBeInViewport();
  }
  expect(errors).toEqual([]);
});

// F14: "Open the original" puts its button on every place that names its passages.
test('the place of a stop and of a search result name their passages, with a digest and without', async ({page}) => {
  for (const digest of ['whole', 'none']) {
    await page.goto(pageOf(await piece(page, digest)));
    // The first stop has no heading of its own: its first passage is the title of the paper. The others have their headings.
    expect(await page.locator('.stop-place').evaluateAll(nodes => nodes.map(node => node.dataset.placeIds))).toEqual(['s000001', 's000006', 's000008', 's000010', 's000018']);
    await page.locator('#source-browser').evaluate(node => { node.open = true; });
    await page.locator('#source-search').fill('browning doubles');
    await expect(page.locator('.source-found .source-found-place')).toHaveAttribute('data-place-ids', 's000007');
    await expect(page.locator('.source-found .source-found-place')).toHaveText('mục 1, trang 1');
  }
});

test('on paper the chosen level is printed, with the marks', async ({page}) => {
  await page.goto(pageOf(await piece(page)));
  await level(page, 'Cốt lõi').click();
  await page.emulateMedia({media: 'print'});
  await expect(page.locator('.stop-question').first()).toBeVisible();
  await expect(page.locator('.paper-card,.depth,.quotes-button').first()).toBeHidden();
  await page.evaluate(() => dispatchEvent(new Event('beforeprint')));
  await expect(page.locator('#print-reference .claim-mark')).toHaveCount(await page.locator('#print-reference>section').count());
});

test.describe('F44: the lines under a text, in the app window', () => {
  // The script and the sheet of the button are the engine's own files; the test piece has no PDF, so the test puts them in.
  test.use({bypassCSP: true});
  test('a line says the pages once, as the button to the original, beside its quotes', async ({page}) => {
    await page.goto(pageOf(await piece(page)));
    await page.addStyleTag({path: path.join(__dirname, '../../engine/assets/reader/reader-original.css')});
    await page.addScriptTag({path: path.join(__dirname, '../../engine/assets/reader/reader-original.js')});
    await page.evaluate(() => postMessage({type: 'distill-original-on'}, '*'));
    const rows = page.locator('.digest-meta:visible:has(.open-original):has(.quotes-button)');
    await expect(rows.first()).toBeVisible();
    for (const words of await rows.locator('.source-link').allTextContents()) expect(words).toMatch(/^trang [0-9–, ]+$/);
    // The words of the button are nowhere on the page: the place is the button, under a title too.
    expect(await page.locator('.open-original:visible').evaluateAll(nodes => nodes.filter(node => node.textContent === 'Xem trang gốc').map(node => node.parentElement.className || node.parentElement.tagName))).toEqual([]);
    await expect(page.locator('.stop-place>.open-original').first()).toHaveAccessibleName(/, xem trang gốc$/);
    for (const width of [1700, 1000, 700, 390]) {
      await page.setViewportSize({width, height: 900});
      const broken = await rows.evaluateAll(items => items.map(item => {
        const open = item.querySelector('.open-original').getBoundingClientRect(), quotes = item.querySelector('.quotes-button').getBoundingClientRect();
        const level = Math.abs(open.top + open.height / 2 - quotes.top - quotes.height / 2) < 4;
        return level ? null : `button ${Math.round(open.top)}, quotes ${Math.round(quotes.top)}`;
      }).filter(Boolean));
      expect(broken, `at ${width}`).toEqual([]);
    }
    await picture(page, 'digest-place-lines');
  });
});

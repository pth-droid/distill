const {test, expect} = require('@playwright/test');
const fs = require('node:fs');
const path = require('node:path');
const {pathToFileURL} = require('node:url');

// Task F5 of change video-analysis: the screen additions of a piece, on its study page and on its lecture deck.
// The browser server writes these pages before the suite starts (engine/src/test_screen.rs through
// engine/src/test_pages.rs). Every text in them is invented and every frame is drawn by code.
const fixture = name => pathToFileURL(path.resolve(`.feasibility/screen-display/${name}.html`)).href;
// Set F5_SHOTS to a folder to keep a screenshot of each case; the suite writes none otherwise.
const SHOTS = process.env.F5_SHOTS || '';
async function shoot(target, name) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, {recursive: true});
  await target.screenshot({path: path.join(SHOTS, `${name}.png`)});
}

// Nothing leaves the machine: the page makes no request and raises no error.
function watch(page, context) {
  const problems = [];
  page.on('pageerror', error => problems.push(error.message));
  page.on('console', message => { if (message.type() === 'error') problems.push(message.text()); });
  page.on('request', request => { if (/^https?:/.test(request.url())) problems.push(`remote request ${request.url()}`); });
  return context.setOffline(true).then(() => problems);
}

const idea = (page, title) => page.locator('li.note-idea').filter({has: page.locator(':scope > .note-idea-title', {hasText: title})});
const leaf = (page, title) => page.locator('li.note-leaf').filter({has: page.locator('.note-link', {hasText: title})});
const decoded = img => img.evaluate(node => node.naturalWidth > 0 && node.naturalHeight > 0);

test('vi page: an addition sits under its idea with the label, the printed items and the whole frame', async ({page, context}) => {
  const problems = await watch(page, context);
  await page.goto(fixture('page-vi'));
  const crack = idea(page, 'Áp suất trong hạt');
  const block = crack.locator(':scope > .screen-add');
  await expect(block).toHaveCount(1);
  // It follows the summary of its idea and comes before the details of the idea.
  expect(await block.evaluate(node => node.previousElementSibling.className)).toBe('note-summary');
  await expect(block.locator('.screen-label')).toHaveText('Từ màn hình, 2:44');
  // The time is a link to that second of the video, because the page links its captions.
  const link = block.locator('.screen-label a');
  await expect(link).toHaveAttribute('href', 'https://www.youtube.com/watch?v=L_Guz73e6fw&t=164s');
  await expect(link).toHaveAttribute('target', '_blank');
  await expect(link).toHaveAttribute('rel', 'noopener noreferrer');
  // The printed items, as stored: label, printed text, number and unit.
  const rows = block.locator('.screen-items tbody tr');
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(0).locator('td')).toHaveText(['Nhiệt độ ra lò', '210°C', '210 °C']);
  await expect(rows.nth(1).locator('td')).toHaveText(['Thời gian ra lò', '11 phút', '11 phút']);
  // The whole frame is there (a decoded picture), scaled down, with the reason to look at it.
  const picture = block.locator('.screen-frame img');
  await expect(picture).toBeVisible();
  expect(await decoded(picture)).toBe(true);
  await expect(picture).toHaveAttribute('alt', 'Khung hình gốc tại 2:44');
  await expect(block.locator('.screen-frame figcaption')).toContainText('có thể sai: hãy đối chiếu tại đây');
  // Wide screen: the frame is beside the table.
  const [table, frame] = await Promise.all([block.locator('.screen-items').boundingBox(), block.locator('.screen-frame').boundingBox()]);
  expect(frame.x).toBeGreaterThanOrEqual(table.x + table.width - 1);
  await shoot(crack, 'page-vi');
  // A detail of an idea sits at the end of its line, a new idea after the line it follows, marked as from the screen.
  const drying = leaf(page, 'Giai đoạn sấy');
  expect(await drying.evaluate(node => node.lastElementChild.className)).toContain('screen-detail');
  await expect(drying.locator('.screen-add')).toHaveCount(1);
  const maillard = leaf(page, 'Vàng hạt và phản ứng Maillard');
  expect(await maillard.evaluate(node => node.lastElementChild.className)).toContain('screen-new_idea');
  await expect(maillard.locator('.screen-new_idea .screen-title')).toHaveText('Nứt lần 1');
  await expect(maillard.locator('.screen-new_idea .screen-label')).toHaveText('Từ màn hình, 1:38');
  // Evidence is lighter than a detail: smaller and in the muted colour.
  const lighter = await page.evaluate(() => {
    const style = selector => getComputedStyle(document.querySelector(selector));
    const [evidence, detail] = ['.screen-evidence', '.screen-detail'].map(style);
    return {evidence: [evidence.color, evidence.fontSize], detail: [detail.color, detail.fontSize]};
  });
  expect(lighter.evidence[0]).not.toBe(lighter.detail[0]);
  expect(parseFloat(lighter.evidence[1])).toBeLessThan(parseFloat(lighter.detail[1]));
  await expect(page.locator('li.note-leaf .screen-evidence').first()).toBeVisible();
  // The summary line: how many additions and from how many frames.
  await expect(page.locator('#source-meta .screen-summary')).toHaveText('Từ màn hình: 6 mục, từ 6 khung hình');
  expect(problems).toEqual([]);
});

test('struck-out text: the line "Bù lỗ" and the doubtful line are nowhere on the page', async ({page, context}) => {
  const problems = await watch(page, context);
  await page.goto(fixture('page-vi'));
  const everything = await page.evaluate(() => document.documentElement.outerHTML);
  expect(everything).not.toContain('Bù lỗ');
  expect(everything).not.toContain('Nhiệt độ sấy');
  expect(await page.locator('body').innerText()).not.toContain('Bù lỗ');
  // The frame of that slide shows a line struck through: the page keeps the picture that proves it.
  await expect(leaf(page, 'Giai đoạn sấy').locator('.screen-items tbody tr')).toHaveCount(3);
  await expect(leaf(page, 'Giai đoạn sấy').locator('.screen-frame img')).toBeVisible();
  expect(problems).toEqual([]);
});

test('en page: the label, the summary line and a difference in neutral words with both times', async ({page, context}) => {
  const problems = await watch(page, context);
  await page.goto(fixture('page-en'));
  const block = idea(page, 'Áp suất trong hạt').locator(':scope > .screen-add');
  await expect(block.locator('.screen-label')).toHaveText('From the screen, 2:44');
  await expect(block.locator('.screen-items thead th')).toHaveText(['Label', 'Printed text', 'Number']);
  const difference = block.locator('.screen-diff');
  await expect(difference).toHaveCount(1);
  await expect(difference).toHaveText('Nhiệt độ ra lò: The speaker says 196 °C at 2:30; the slide prints 210 °C at 2:44.');
  // Both times link to their second of the video. The note does not say which value is right.
  await expect(difference.locator('a')).toHaveCount(2);
  await expect(difference.locator('a').nth(0)).toHaveAttribute('href', 'https://www.youtube.com/watch?v=L_Guz73e6fw&t=150s');
  await expect(difference.locator('a').nth(1)).toHaveAttribute('href', 'https://www.youtube.com/watch?v=L_Guz73e6fw&t=164s');
  expect(await difference.innerText()).not.toMatch(/wrong|correct|right|error|mistake|incorrect|sai|đúng/i);
  // The idea keeps its own text as it was.
  await expect(idea(page, 'Áp suất trong hạt').locator(':scope > .note-summary')).toContainText('gần 196°C ở phút thứ 9');
  await expect(page.locator('#source-meta .screen-summary')).toHaveText('From the screen: 6 additions, from 6 frames');
  await shoot(difference, 'difference-note-en');
  await shoot(idea(page, 'Áp suất trong hạt'), 'page-en');
  expect(problems).toEqual([]);
});

test('vi page: the difference note says it in Vietnamese and does not say which value is right', async ({page, context}) => {
  const problems = await watch(page, context);
  await page.goto(fixture('page-vi'));
  const note = leaf(page, 'Một shot 36 g trong 28 giây').locator('.screen-diff');
  await expect(note).toHaveText('Lượng nước: Người nói nêu 36 g lúc 7:00; slide in 37 g lúc 7:04.');
  expect(await note.innerText()).not.toMatch(/sai|đúng|chính xác|nhầm/i);
  await shoot(note, 'difference-note-vi');
  expect(problems).toEqual([]);
});

test('narrow screen: the frame goes below the items and nothing runs past the screen', async ({page, context}) => {
  await page.setViewportSize({width: 390, height: 844});
  const problems = await watch(page, context);
  await page.goto(fixture('page-vi'));
  const pressure = idea(page, 'Áp suất 9 bar');
  const block = pressure.locator(':scope > .screen-add');
  await block.scrollIntoViewIfNeeded();
  const [table, frame, whole] = await Promise.all([block.locator('.screen-items').boundingBox(), block.locator('.screen-frame').boundingBox(), block.boundingBox()]);
  expect(frame.y).toBeGreaterThanOrEqual(table.y + table.height - 1);
  expect(frame.x + frame.width).toBeLessThanOrEqual(whole.x + whole.width + 1);
  expect(whole.x + whole.width).toBeLessThanOrEqual(390);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await shoot(pressure, 'page-narrow');
  expect(problems).toEqual([]);
});

for (const scheme of ['light', 'dark']) {
  test(`${scheme} look: the block keeps the colours of the page and every text keeps its contrast`, async ({page, context}) => {
    const problems = await watch(page, context);
    // The page takes its look from the saved choice of the reader (dark when there is none).
    await page.addInitScript(look => localStorage.setItem('visual-learning-theme', look), scheme);
    await page.goto(fixture('page-vi'));
    await expect(page.locator('html')).toHaveAttribute('data-theme', scheme);
    const worst = await page.evaluate(() => {
      const channels = text => (text.match(/[\d.]+/g) || []).slice(0, 4).map(Number);
      const luminance = ([r, g, b]) => [r, g, b].map(c => c / 255).map(c => c <= .03928 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4).reduce((sum, c, i) => sum + c * [.2126, .7152, .0722][i], 0);
      const ratio = (a, b) => { const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p); return (x + .05) / (y + .05); };
      const found = [];
      document.querySelectorAll('.screen-add').forEach(block => {
        const ground = channels(getComputedStyle(block).backgroundColor);
        block.querySelectorAll('.screen-label, .screen-title, td, th, figcaption, .screen-diff, .screen-noframe, .screen-qualifier').forEach(node => {
          if (!node.textContent.trim()) return;
          found.push({node: node.className || node.tagName, ratio: ratio(channels(getComputedStyle(node).color), ground)});
        });
      });
      found.sort((a, b) => a.ratio - b.ratio);
      return {count: found.length, lowest: found[0]};
    });
    expect(worst.count).toBeGreaterThan(20);
    expect(worst.lowest.ratio).toBeGreaterThanOrEqual(4.5);
    await shoot(idea(page, 'Áp suất 9 bar'), `page-${scheme}`);
    expect(problems).toEqual([]);
  });
}

test('the frame can be enlarged by click and closed again', async ({page, context}) => {
  const problems = await watch(page, context);
  await page.goto(fixture('page-vi'));
  const block = idea(page, 'Áp suất 9 bar').locator(':scope > .screen-add');
  const small = await block.locator('.screen-frame img').boundingBox();
  await block.locator('.screen-zoom').click();
  const dialog = page.locator('dialog.screen-dialog');
  await expect(dialog).toBeVisible();
  const big = dialog.locator('img');
  expect(await decoded(big)).toBe(true);
  await expect(big).toHaveAttribute('alt', 'Khung hình gốc tại 5:12');
  expect((await big.boundingBox()).width).toBeGreaterThan(small.width * 1.5);
  await shoot(page, 'page-enlarged');
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  // The button of the dialog closes it too, and a second frame fills the same dialog.
  await idea(page, 'Áp suất trong hạt').locator('.screen-zoom').click();
  await expect(dialog.locator('img')).toHaveAttribute('alt', 'Khung hình gốc tại 2:44');
  await dialog.getByRole('button', {name: 'Đóng'}).click();
  await expect(dialog).toBeHidden();
  expect(problems).toEqual([]);
});

test('the detail panel shows the additions of the selected idea, once, and none for another idea', async ({page, context}) => {
  const problems = await watch(page, context);
  await page.goto(fixture('page-vi'));
  await page.locator('#chapter-notes .note-idea-title', {hasText: 'Áp suất trong hạt'}).click();
  const panel = page.locator('#detail-content');
  await expect(panel.locator('.screen-add')).toHaveCount(1);
  await expect(panel.locator('.screen-add .screen-label')).toHaveText('Từ màn hình, 2:44');
  await expect(panel.locator('.screen-add .screen-diff')).toHaveCount(1);
  // The frame goes below the items in the narrow panel.
  const [table, frame] = await Promise.all([panel.locator('.screen-items').boundingBox(), panel.locator('.screen-frame').boundingBox()]);
  expect(frame.y).toBeGreaterThanOrEqual(table.y + table.height - 1);
  await shoot(panel, 'page-detail-panel');
  // A detail that is only a line of the notes, then an idea without an addition, then the first idea again.
  await page.locator('#chapter-notes .note-link', {hasText: 'Giai đoạn sấy'}).click();
  await expect(panel.locator('.screen-add')).toHaveCount(1);
  await expect(panel.locator('.screen-add .screen-label')).toHaveText('Từ màn hình, 1:02');
  await page.locator('#chapter-notes .note-idea-title', {hasText: 'Hợp chất mất đi'}).click();
  await expect(panel.locator('h2')).toHaveText('Hợp chất mất đi và sinh ra');
  await expect(panel.locator('.screen-add')).toHaveCount(0);
  await page.locator('#chapter-notes .note-idea-title', {hasText: 'Áp suất trong hạt'}).click();
  await expect(panel.locator('.screen-add')).toHaveCount(1);
  expect(problems).toEqual([]);
});

test('the notes keep their additions when the detail level changes', async ({page, context}) => {
  const problems = await watch(page, context);
  await page.goto(fixture('page-vi'));
  await expect(page.locator('#chapter-notes .screen-add')).toHaveCount(6);
  for (const level of ['Gọn', 'Chi tiết', 'Tự động']) {
    await page.locator('#chapter-notes .mode-toggle').getByRole('button', {name: level, exact: true}).click();
    await expect(page.locator('#chapter-notes .screen-add')).toHaveCount(6);
    await expect(idea(page, 'Áp suất trong hạt').locator(':scope > .screen-add')).toHaveCount(1);
  }
  expect(problems).toEqual([]);
});

test('hostile text stays inert: no markup, no script, no link, and the layout holds on a narrow screen', async ({page, context}) => {
  await page.setViewportSize({width: 390, height: 844});
  const problems = await watch(page, context);
  await page.goto(fixture('page-hostile'));
  const pressure = idea(page, 'Áp suất 9 bar');
  const block = pressure.locator(':scope > .screen-add');
  await expect(block).toHaveCount(1);
  // The text is shown as text, as stored.
  await expect(block).toContainText('<img src=x onerror="window.__pwned=1"> &amp; <b>đậm</b> 11%');
  await expect(block).toContainText('<script>window.__pwned=2</script>');
  await expect(block).toContainText('javascript:window.__pwned=4');
  await expect(block).toContainText('{{7*7}} ${8*8}');
  await expect(idea(page, 'Áp suất trong hạt').locator('.screen-new_idea .screen-title')).toHaveText('</style><style>body{display:none}</style>');
  // None of it became an element, a handler or a link, and nothing ran.
  expect(await page.evaluate(() => window.__pwned)).toBeUndefined();
  await expect(page.locator('.screen-add img:not(.screen-zoom img)')).toHaveCount(0);
  await expect(page.locator('.screen-add h1, .screen-add b, .screen-add svg, .screen-add script, .screen-add style')).toHaveCount(0);
  await expect(page.locator('.screen-add [onerror], .screen-add [onclick], .screen-add [onload]')).toHaveCount(0);
  await expect(page.locator('.screen-add a[href^="javascript:"], .screen-add a[href^="data:"]')).toHaveCount(0);
  expect(await page.evaluate(() => getComputedStyle(document.body).display)).not.toBe('none');
  // Only links that the app made: the video, at a second.
  const hrefs = await page.locator('.screen-add a').evaluateAll(list => list.map(a => a.getAttribute('href')));
  for (const href of hrefs) expect(href).toMatch(/^https:\/\/www\.youtube\.com\/watch\?v=L_Guz73e6fw&t=\d+s$/);
  // A very long word wraps in its cell: nothing runs past the block or the screen.
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  const overflow = await page.locator('.screen-add').evaluateAll(list => list.filter(node => node.scrollWidth > node.clientWidth + 1).length);
  expect(overflow).toBe(0);
  await shoot(pressure, 'page-hostile-narrow');
  // And in the detail panel.
  await page.locator('#chapter-notes .note-idea-title', {hasText: 'Áp suất 9 bar'}).click();
  await expect(page.locator('#detail-content .screen-add')).toHaveCount(1);
  expect(await page.evaluate(() => window.__pwned)).toBeUndefined();
  expect(problems).toEqual([]);
});

test('a piece without additions is not changed: no block, no line, no dialog, no screen data', async ({page, context}) => {
  const problems = await watch(page, context);
  await page.goto(fixture('page-plain'));
  await expect(page.locator('.screen-add, .screen-summary, .screen-dialog, .screen-additions')).toHaveCount(0);
  expect(await page.evaluate(() => 'screen' in JSON.parse(document.getElementById('learning-data').textContent))).toBe(false);
  expect(await page.locator('#source-meta').innerText()).not.toContain('màn hình');
  const scripts = await page.evaluate(() => document.scripts.length);
  await page.goto(fixture('page-vi'));
  expect(await page.evaluate(() => document.scripts.length)).toBe(scripts + 1);
  await page.goto(fixture('page-plain'));
  await expect(page.locator('#chapter-notes .note-idea').first()).toBeVisible();
  expect(problems).toEqual([]);
});

test('an addition whose frame is not kept is shown without a picture, with a plain note', async ({page, context}) => {
  const problems = await watch(page, context);
  await page.goto(fixture('page-no-pictures'));
  await expect(page.locator('.screen-add')).toHaveCount(6);
  await expect(page.locator('.screen-add img')).toHaveCount(0);
  await expect(page.locator('.screen-add .screen-noframe')).toHaveCount(6);
  await expect(page.locator('.screen-noframe').first()).toHaveText('Khung hình gốc không được lưu, nên chưa thể đối chiếu phần chữ này với slide.');
  await expect(page.locator('#source-meta .screen-summary')).toHaveText('Từ màn hình: 6 mục, từ 6 khung hình; 6 khung hình gốc không được lưu');
  await shoot(idea(page, 'Áp suất 9 bar'), 'page-no-picture');
  expect(problems).toEqual([]);
});

// The app reader shows a saved page in a sandboxed frame under its own policy (no network, data: pictures only).
// The test route makes finished pieces in the isolated test library (test-fixtures builds only).
async function openPiece(page, variant, language, title, format = 'page') {
  await page.goto('/');
  const made = await page.evaluate(async body => {
    const token = document.querySelector('meta[name="distill-token"]').content;
    const response = await fetch('/api/_test/screen-piece', {method: 'POST', headers: {'x-distill': token, 'content-type': 'application/json'}, body: JSON.stringify(body)});
    return {ok: response.ok, status: response.status, text: await response.text()};
  }, {variant, language, format});
  expect(made.ok, made.text).toBe(true);
  await page.goto('/#library');
  await page.reload();
  await page.locator('.page-card').filter({hasText: title}).first().getByRole('button', {name: format === 'lecture' ? /Present/ : /Explore|Khám phá/}).click();
  return page.frameLocator('#reader-frame');
}

test('the additions work inside the app reader under its sandbox policy', async ({page}) => {
  const problems = [];
  page.on('pageerror', error => problems.push(error.message));
  page.on('console', message => { if (message.type() === 'error') problems.push(message.text()); });
  const reader = await openPiece(page, 'full', 'vi', 'Screen additions fixture (Full, vi)');
  await expect(reader.locator('.screen-add')).toHaveCount(6);
  const picture = reader.locator('.screen-add .screen-frame img').first();
  await expect(picture).toBeVisible();
  expect(await decoded(picture)).toBe(true);
  await expect(reader.locator('#source-meta .screen-summary')).toHaveText('Từ màn hình: 6 mục, từ 6 khung hình');
  await reader.locator('.screen-zoom').first().click();
  await expect(reader.locator('dialog.screen-dialog')).toBeVisible();
  expect(await decoded(reader.locator('dialog.screen-dialog img'))).toBe(true);
  await reader.locator('dialog.screen-dialog').getByRole('button', {name: 'Đóng'}).click();
  await expect(reader.locator('dialog.screen-dialog')).toBeHidden();
  expect(problems).toEqual([]);
});

test('hostile text stays inert inside the app reader too', async ({page}) => {
  const problems = [];
  page.on('pageerror', error => problems.push(error.message));
  const reader = await openPiece(page, 'hostile', 'vi', 'Screen additions fixture (Hostile, vi)');
  await expect(reader.locator('.screen-add')).toHaveCount(2);
  await expect(reader.locator('.screen-detail')).toContainText('<script>window.__pwned=2</script>');
  const frame = await page.locator('#reader-frame').elementHandle().then(handle => handle.contentFrame());
  expect(await frame.evaluate(() => window.__pwned)).toBeUndefined();
  await expect(reader.locator('.screen-add svg, .screen-add script, .screen-add h1')).toHaveCount(0);
  expect(problems).toEqual([]);
});

// ---- the lecture deck (task F5): a slide after the slide of its idea ----

const screenFrames = page => page.locator('.slide-frame').filter({has: page.locator('.slide.kind-screen')});
// A screenshot of the deck in a window larger than its canvas, so the slide shows below the bar of the deck.
async function shootDeck(page, name) {
  if (!SHOTS) return;
  const size = page.viewportSize();
  await page.setViewportSize({width: 1600, height: 1000});
  await page.waitForTimeout(500);
  await shoot(page, name);
  await page.setViewportSize(size);
  await page.waitForTimeout(300);
}
// The deck shows the slide named by its hash; the current frame is the one on view.
async function show(page, frame) {
  const number = await frame.evaluate(node => Number(node.id.replace('slide-', '')));
  await page.evaluate(n => { location.hash = `#slide-${n}`; }, number);
  await expect(page.locator(`#slide-${number}`)).toHaveClass(/is-current/);
  // The deck fits the text of each slide with motion off; let it finish.
  await page.waitForTimeout(250);
  return page.locator(`#slide-${number} .slide`);
}

test('deck vi: a screen slide follows the slide of its idea with the label, the whole frame and the printed figures', async ({page, context}) => {
  await page.setViewportSize({width: 1280, height: 720});
  const problems = await watch(page, context);
  await page.goto(fixture('deck-vi'));
  await expect(page.locator('.slide.kind-screen')).toHaveCount(5);
  // Each follows the last slide that cites its idea: three after the heat slide, two after the pressure slide.
  const order = await page.locator('.slide-frame').evaluateAll(list => list.map(node => node.querySelector('.kind-screen') ? 'screen' : (node.querySelector('h2')?.textContent || '')));
  const heat = order.indexOf('Nhiệt đến hạt theo ba đường'), pressure = order.indexOf('Áp suất và dòng nước');
  expect(order.slice(heat + 1, heat + 4)).toEqual(['screen', 'screen', 'screen']);
  expect(order.slice(pressure + 1, pressure + 3)).toEqual(['screen', 'screen']);
  // The first: drying, a table of which the cited lines are only some cells, so the lines are a list and the frame is the table.
  const slide = await show(page, screenFrames(page).nth(0));
  await expect(slide.locator('.eyebrow')).toHaveText('Từ màn hình, 1:02');
  await expect(slide.locator('h2')).toHaveText('Giai đoạn sấy');
  await expect(slide.locator('.screen-slide-list li')).toHaveText(['Độ ẩm đầu vào 11%', 'Độ ẩm sau sấy 2%theo mẻ thử', 'Thời gian sấy 4 phút']);
  await expect(slide.locator('table')).toHaveCount(0);
  const picture = slide.locator('.screen-slide-frame img');
  await expect(picture).toBeVisible();
  expect(await decoded(picture)).toBe(true);
  await expect(picture).toHaveAttribute('alt', 'Khung hình gốc tại 1:02');
  await expect(slide.locator('.slide-foot a')).toHaveAttribute('href', 'https://www.youtube.com/watch?v=L_Guz73e6fw&t=62s');
  // The frame beside the text, large enough to read: at least a third of the slide.
  const [text, frame, box] = await Promise.all([slide.locator('.screen-slide-text').boundingBox(), slide.locator('.screen-slide-frame').boundingBox(), slide.boundingBox()]);
  expect(frame.x).toBeGreaterThan(text.x + text.width - 1);
  expect(frame.width).toBeGreaterThan(box.width / 3);
  await shootDeck(page, 'deck-slide-vi-list');
  // A table whose every cell is stored is drawn as a table; the difference is in neutral words.
  const shot = await show(page, screenFrames(page).nth(3));
  await expect(shot.locator('h2')).toHaveText('Một shot 36 g trong 28 giây');
  await expect(shot.locator('table.screen-slide-table tr')).toHaveCount(3);
  await expect(shot.locator('.screen-slide-note')).toHaveText('Lượng nước: Người nói nêu 36 g lúc 7:00; slide in 37 g lúc 7:04.');
  await shootDeck(page, 'deck-slide-vi-table-difference');
  // A big number is its printed text, large.
  const big = await show(page, screenFrames(page).nth(1));
  await expect(big.locator('.screen-slide-big')).toHaveText('9,5 phút');
  await expect(big.locator('h2')).toHaveText('Nứt lần 1');
  await shootDeck(page, 'deck-slide-vi-big-number');
  // Nothing was drawn as a chart, and the struck-out line is nowhere.
  await expect(page.locator('.kind-screen svg, .kind-screen canvas')).toHaveCount(0);
  expect(await page.evaluate(() => document.documentElement.outerHTML)).not.toContain('Bù lỗ');
  expect(problems).toEqual([]);
});

test('deck en: the label and the difference in English', async ({page, context}) => {
  await page.setViewportSize({width: 1280, height: 720});
  const problems = await watch(page, context);
  await page.goto(fixture('deck-en'));
  const slide = await show(page, screenFrames(page).nth(3));
  await expect(slide.locator('.eyebrow')).toHaveText('From the screen, 7:04');
  await expect(slide.locator('.screen-slide-note')).toHaveText('Lượng nước: The speaker says 36 g at 7:00; the slide prints 37 g at 7:04.');
  await expect(slide.locator('.screen-slide-frame img')).toHaveAttribute('alt', 'Original frame at 7:04');
  await shootDeck(page, 'deck-slide-en');
  expect(problems).toEqual([]);
});

for (const name of ['deck-vi', 'deck-en', 'deck-vi-paper']) {
  test(`${name}: every screen slide fits the canvas as the deck measures it, with nothing over the foot line`, async ({page, context}) => {
    await page.setViewportSize({width: 1280, height: 720});
    const problems = await watch(page, context);
    await page.goto(fixture(name));
    const count = await page.locator('.slide.kind-screen').count();
    expect(count).toBe(5);
    for (let nth = 0; nth < count; nth++) {
      const slide = await show(page, screenFrames(page).nth(nth));
      // The deck shrinks or cuts a slide that does not fit; a screen slide fits as it is drawn.
      expect(await slide.evaluate(node => [...node.classList].filter(name => ['dense', 'denser', 'cut'].includes(name)))).toEqual([]);
      const spaces = await slide.evaluate(node => {
        const scale = node.getBoundingClientRect().width / node.offsetWidth || 1;
        const foot = node.querySelector('.slide-foot').getBoundingClientRect().top;
        const head = node.querySelector('h2').getBoundingClientRect().bottom;
        const inside = node.querySelector('.screen-slide').getBoundingClientRect();
        const lowest = Math.max(...[...node.querySelectorAll('.screen-slide *')].map(item => item.getBoundingClientRect().bottom));
        return {belowFoot: (lowest - foot) / scale, aboveTitle: (head - inside.top) / scale, overflowX: node.scrollWidth > node.clientWidth + 1};
      });
      expect(spaces.belowFoot, `slide ${nth} runs over the foot line`).toBeLessThanOrEqual(1);
      expect(spaces.aboveTitle, `slide ${nth} starts above its title`).toBeLessThanOrEqual(1);
      expect(spaces.overflowX).toBe(false);
    }
    expect(problems).toEqual([]);
  });
}

test('deck: on a narrow screen and in the phone copy nothing runs sideways and the frame goes below the text', async ({page, context}) => {
  const problems = await watch(page, context);
  for (const [name, width, height] of [['deck-vi', 375, 667], ['deck-vi', 320, 568], ['deck-phone-vi', 375, 667], ['deck-phone-vi', 320, 568]]) {
    await page.setViewportSize({width, height});
    await page.goto(fixture(name));
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), `${name} ${width}`).toBe(true);
    const frame = screenFrames(page).nth(3);
    const slide = await show(page, frame);
    expect(await decoded(slide.locator('.screen-slide-frame img'))).toBe(true);
    const [text, picture, box] = await Promise.all([slide.locator('.screen-slide-text').boundingBox(), slide.locator('.screen-slide-frame').boundingBox(), slide.boundingBox()]);
    if (name === 'deck-vi') {
      // The stacked reading: one column, the frame under the text.
      expect(picture.y).toBeGreaterThanOrEqual(text.y + text.height - 1);
      expect(picture.x + picture.width).toBeLessThanOrEqual(box.x + box.width + 1);
      await shoot(slide, `deck-slide-narrow-${width}`);
    }
  }
  expect(problems).toEqual([]);
});

for (const [look, scheme] of [['deck-vi', 'dark'], ['deck-vi', 'light'], ['deck-vi-paper', 'dark'], ['deck-vi-paper', 'light']]) {
  test(`${look} in the ${scheme} look: the text of a screen slide keeps its contrast`, async ({page, context}) => {
    await page.setViewportSize({width: 1280, height: 720});
    const problems = await watch(page, context);
    await page.addInitScript(value => localStorage.setItem('visual-learning-theme', value), scheme);
    await page.goto(fixture(look));
    await expect(page.locator('html')).toHaveAttribute('data-theme', scheme);
    let lowest = 99;
    for (let nth = 0; nth < 5; nth++) {
      const slide = await show(page, screenFrames(page).nth(nth));
      const found = await slide.evaluate(node => {
        const channels = text => (text.match(/[\d.]+/g) || []).slice(0, 4).map(Number);
        const luminance = ([r, g, b]) => [r, g, b].map(c => c / 255).map(c => c <= .03928 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4).reduce((sum, c, i) => sum + c * [.2126, .7152, .0722][i], 0);
        const ratio = (a, b) => { const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p); return (x + .05) / (y + .05); };
        const ground = channels(getComputedStyle(node).backgroundColor);
        const nodes = [...node.querySelectorAll('.eyebrow, h2, .screen-slide-text *, .screen-slide-frame figcaption, .slide-foot a')].filter(item => [...item.childNodes].some(child => child.nodeType === 3 && child.textContent.trim()));
        return nodes.map(item => ratio(channels(getComputedStyle(item).color), ground));
      });
      expect(found.length).toBeGreaterThan(3);
      lowest = Math.min(lowest, ...found);
    }
    expect(lowest).toBeGreaterThanOrEqual(4.5);
    if (look === 'deck-vi') { await show(page, screenFrames(page).nth(3)); await shootDeck(page, `deck-slide-${scheme}`); }
    expect(problems).toEqual([]);
  });
}

test('hostile text stays inert on the deck', async ({page, context}) => {
  await page.setViewportSize({width: 1280, height: 720});
  const problems = await watch(page, context);
  await page.goto(fixture('deck-hostile'));
  await expect(page.locator('.slide.kind-screen')).toHaveCount(1);
  const slide = await show(page, screenFrames(page).nth(0));
  await expect(slide.locator('h2')).toHaveText('</style><style>body{display:none}</style>');
  expect(await page.evaluate(() => window.__pwned)).toBeUndefined();
  expect(await page.evaluate(() => getComputedStyle(document.body).display)).not.toBe('none');
  await expect(page.locator('.kind-screen img')).toHaveCount(1);
  await expect(page.locator('.kind-screen svg, .kind-screen script, .kind-screen [onerror]')).toHaveCount(0);
  expect(problems).toEqual([]);
});

test('a deck of a piece without additions is not changed: no screen slide, no screen style', async ({page, context}) => {
  const problems = await watch(page, context);
  await page.goto(fixture('deck-plain'));
  await expect(page.locator('.slide.kind-screen')).toHaveCount(0);
  expect(await page.evaluate(() => document.documentElement.outerHTML)).not.toContain('screen-slide');
  await page.goto(fixture('deck-vi'));
  expect(await page.locator('.slide-frame').count()).toBe(15);
  await page.goto(fixture('deck-plain'));
  expect(await page.locator('.slide-frame').count()).toBe(10);
  expect(problems).toEqual([]);
});

test('the deck works inside the app reader under its sandbox policy', async ({page}) => {
  const problems = [];
  page.on('pageerror', error => problems.push(error.message));
  page.on('console', message => { if (message.type() === 'error') problems.push(message.text()); });
  await page.setViewportSize({width: 1280, height: 800});
  const reader = await openPiece(page, 'full', 'vi', 'Screen additions fixture (Full, vi, deck)', 'lecture');
  await expect(reader.locator('.slide.kind-screen')).toHaveCount(5);
  const frame = reader.locator('.slide-frame').filter({has: reader.locator('.slide.kind-screen')}).first();
  await expect(frame.locator('.screen-slide-frame img')).toHaveCount(1);
  expect(await decoded(frame.locator('.screen-slide-frame img'))).toBe(true);
  expect(problems).toEqual([]);
});

test('editing the slides of a deck with screen slides keeps them, in place, with their frames', async ({page}) => {
  const problems = [];
  page.on('pageerror', error => problems.push(error.message));
  page.on('console', message => { if (message.type() === 'error') problems.push(message.text()); });
  await page.setViewportSize({width: 1280, height: 800});
  const deck = await openPiece(page, 'full', 'vi', 'Screen additions fixture (Full, vi, deck)', 'lecture');
  await expect(deck.locator('.slide.kind-screen')).toHaveCount(5);
  const order = () => deck.locator('.slide-frame').evaluateAll(list => list.map(node => node.querySelector('.kind-screen') ? 'screen' : 'slide'));
  const before = await order();
  await page.getByRole('button', {name: /Edit slides|Sửa slide/}).click();
  await expect(deck.locator('html')).toHaveClass(/editing/);
  // The screen slides are not editable: no text of theirs is a field, and none of them offers an insert point.
  await expect(deck.locator('.slide.kind-screen [data-field]')).toHaveCount(0);
  await expect(deck.locator('.slide.kind-screen [contenteditable]')).toHaveCount(0);
  const field = deck.locator('.slide-frame.is-current [data-field]').first();
  await field.click();
  await page.keyboard.press('End');
  await page.keyboard.type(' (đã sửa)');
  await page.getByRole('button', {name: 'Save changes'}).click();
  await expect(page.locator('#notice')).toHaveText('Slide text saved.');
  await expect(deck.locator('html')).not.toHaveClass(/editing/);
  // Drawn again from the saved records: the same screen slides, in the same places, with their frames.
  await expect(deck.locator('.slide-frame').first()).toContainText('(đã sửa)');
  await expect(deck.locator('.slide.kind-screen')).toHaveCount(5);
  expect(await order()).toEqual(before);
  for (const nth of [0, 4]) {
    const picture = deck.locator('.slide.kind-screen').nth(nth).locator('.screen-slide-frame img');
    await expect(picture).toHaveCount(1);
    expect(await decoded(picture)).toBe(true);
  }
  expect(problems).toEqual([]);
});

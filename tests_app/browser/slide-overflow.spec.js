const {test, expect} = require('@playwright/test');
const path = require('node:path');
const {pathToFileURL} = require('node:url');

// Change slide-overflow (AC-S1, AC-S3): text on a slide never lies on top of other text, and content never starts
// above its content area. The decks carry the real length of text that live runs wrote: the conclusion, takeaways
// and caveats of runs 3, 5 and 6, and long points in every lecture layout. The browser server writes them before the
// suite starts (tests_app/browser-server.js, "overflow" in tests_app/fixtures/spec-pages.json).
const page_ = name => pathToFileURL(path.resolve(`.feasibility/overflow-fixtures/${name}.html`)).href;
const DECKS = ['recap-run3', 'recap-run5', 'recap-run6'];
// The run 6 deck drawn with other layout seeds: with the three decks they reach every layout and variant that forty
// seeds draw this text in (52).
const ROTATIONS = ['recap-run6-r0', 'recap-run6-r10', 'recap-run6-r14'];
// A wide screen presents the 1280x720 canvas. A phone reads the deck as stacked cards.
const VIEWS = [
  {name: 'deck 1280x720', width: 1280, height: 720},
  {name: 'deck 375', width: 375, height: 667},
  {name: 'deck 320', width: 320, height: 568},
];

// Known cases: slides whose content is still higher than their area. They no longer start above it or cover the
// title, but they run down over the foot line until a later task of the change makes them fit. Only the kinds of
// problem named here are accepted on them; any other problem fails, and a known case that has no problem fails too,
// so the list stays true.
// The recap slides left the list with S3: a recap over the size budget is now two slides that fit.
const KNOWN = [];

// The measure of the problems is shared with the picture slide spec (./slide-measure.js).
const {measure} = require('./slide-measure');

const RUNS = [
  ...VIEWS.flatMap(view => DECKS.map(deck => ({view, deck}))),
  ...ROTATIONS.map(deck => ({view: VIEWS[0], deck})),
];
for (const {view, deck} of RUNS) {
  test(`slide overflow: ${deck}, ${view.name}: no text covers other text or starts above its content area`, async ({page}) => {
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.setViewportSize({width: view.width, height: view.height});
    await page.goto(page_(deck));
    await page.evaluate(() => document.fonts.ready);
    // Every build step shown and every entrance finished: the slide as the room sees it at its last step.
    // Slides that are not current are hidden while presenting, but laid out in place; they are measured as shown.
    await page.addStyleTag({content: '.slide-frame{visibility:visible!important}'});
    await page.evaluate(() => {
      document.querySelectorAll('.build-pending').forEach(item => item.classList.remove('build-pending'));
      for (const animation of document.getAnimations()) try { animation.finish(); } catch {}
    });
    const problems = await page.evaluate(measure);
    const known = slide => KNOWN.find(item => item.deck.test(deck) && item.kind === slide.slideKind && item.views.includes(view.name));
    const unexpected = problems.filter(item => !known(item)?.accept.includes(item.problem))
      .map(item => `#${item.slide} ${item.layout}: ${item.problem}: "${item.text}"`);
    expect(unexpected).toEqual([]);
    // A known case that has no problem left must leave the list.
    const kinds = await page.evaluate(() => [...document.querySelectorAll('.slide')].map(slide => (slide.className.match(/kind-(\S+)/) || [])[1]));
    const stale = kinds.map((slideKind, index) => ({slide: index + 1, slideKind}))
      .filter(slide => known(slide) && !problems.some(item => item.slide === slide.slide))
      .map(slide => `#${slide.slide} ${slide.slideKind}: ${known(slide).reason}`);
    expect(stale).toEqual([]);
    expect(errors).toEqual([]);
  });
}

// AC-S2 (spec point 3): the real recaps are over the size budget, so each is two slides of kind recap. Slide A holds
// the conclusion and its caveats under the usual title, slide B the takeaways under a title that says it goes on.
// The counter, the slide heads, the outline list and the address agree with the frames; going to slide B from the
// outline tells the workspace its number.
for (const deck of DECKS) {
  test(`slide overflow: ${deck}: the long recap is two slides and every count agrees`, async ({page}) => {
    await page.setViewportSize({width: 1280, height: 720});
    await page.addInitScript(() => {
      window.__sent = [];
      // The deck tells its parent frame the slide it shows; here the page stands in for the workspace.
      Object.defineProperty(window, 'parent', {value: {postMessage: data => window.__sent.push(data)}});
    });
    await page.goto(page_(deck));
    const facts = await page.evaluate(() => {
      const frames = [...document.querySelectorAll('.slide-frame')];
      const recaps = frames.filter(frame => frame.querySelector('.kind-recap'));
      const text = (frame, selector) => frame.querySelector(selector)?.textContent.trim() || '';
      return {
        total: frames.length,
        counter: document.getElementById('counter').textContent,
        heads: frames.map((frame, index) => text(frame, '.slide-head .count') === `${String(index + 1).padStart(2, '0')} / ${String(frames.length).padStart(2, '0')}`),
        outline: [...document.querySelectorAll('#outline [data-go]')].map(button => button.textContent),
        notes: frames.filter(frame => frame.querySelector('.notes')).length,
        recaps: recaps.map(frame => ({
          number: frames.indexOf(frame) + 1,
          title: text(frame, 'h2'),
          conclusion: Boolean(frame.querySelector('.conclusion')),
          caveats: Boolean(frame.querySelector('.slide .caveats')),
          flag: text(frame, '.slide .recap-flag'),
          noted: frame.querySelectorAll('.notes ul.caveats>li').length,
          takeaways: frame.querySelectorAll('.bullets>li, .big-list>li').length,
          notes: text(frame, '.notes'),
        })),
        next: frames[frames.length - 1].querySelector('.kind-limits') !== null,
        limits: {
          face: text(frames[frames.length - 1], '.slide .limits-count p'),
          listed: frames[frames.length - 1].querySelectorAll('.slide li').length,
          noted: frames[frames.length - 1].querySelectorAll('.notes ul.limitations>li').length,
        },
        builds: document.querySelectorAll('.kind-recap ~ * [data-build], .slide-frame:has(.kind-recap, .kind-limits) .notes [data-build]').length,
      };
    });
    // Every slide of these decks fits: none is cut (spec point 4 is only a last resort).
    expect(await page.locator('.slide.cut').count()).toBe(0);
    expect(facts.counter).toBe(`1 / ${facts.total}`);
    expect(facts.heads.every(Boolean)).toBe(true);
    expect(facts.outline.length).toBe(facts.total);
    expect(facts.notes).toBe(facts.total);
    expect(facts.recaps.length).toBe(2);
    const [a, b] = facts.recaps;
    expect(a).toMatchObject({title: 'Điều cần nhớ', conclusion: true, caveats: false, takeaways: 0, number: facts.total - 2,
      flag: 'Kết luận này có điểm cần lưu ý, xem ghi chú người trình bày.'});
    // The long review notes are in the presenter notes, all of them (change slide-face-notes).
    expect(a.noted).toBeGreaterThanOrEqual(2);
    expect(facts.limits.listed).toBe(0);
    expect(facts.limits.noted).toBeGreaterThanOrEqual(5);
    expect(facts.limits.face).toBe(`Có ${facts.limits.noted} điểm cần lưu ý khi dùng lại nội dung này, xem ghi chú người trình bày.`);
    expect(facts.builds).toBe(0);
    expect(b).toMatchObject({title: 'Điều cần nhớ (tiếp)', conclusion: false, caveats: false, flag: '', noted: 0, number: facts.total - 1,
      notes: 'Slide này không có ghi chú.'});
    expect(b.takeaways).toBeGreaterThanOrEqual(5);
    expect(facts.outline.slice(-3)).toEqual(['Điều cần nhớ', 'Điều cần nhớ (tiếp)', 'Giới hạn và nguồn']);
    expect(facts.next).toBe(true);
    // The outline takes the presenter to slide B; the address and the workspace get its number.
    await page.locator('#outline-button').click();
    await page.locator('#outline [data-go]').nth(b.number - 1).click();
    await expect(page.locator('#counter')).toHaveText(`${b.number} / ${facts.total}`);
    expect(new URL(page.url()).hash).toBe(`#slide-${b.number}`);
    const sent = await page.evaluate(() => window.__sent.filter(item => item.type === 'distill-slide').pop());
    expect(sent).toEqual({type: 'distill-slide', slide: b.number});
  });
}

// AC-S5 (spec point 4): a slide that still does not fit after the safe start, both text levels and the split is cut
// at the foot of its content area, with a mark at the cut; nothing is drawn over the foot line or out of the slide.
// The deck "recap-cut" has a conclusion near the schema's limit, so slide A of its summary cannot fit. Its full text
// stays in the stacked reading of the deck (narrow screens), which is never cut.
for (const media of ['screen', 'print']) {
  test(`slide overflow: recap-cut, ${VIEWS[0].name}, ${media}: the slide that cannot fit is cut at its area with a mark`, async ({page}) => {
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.setViewportSize({width: VIEWS[0].width, height: VIEWS[0].height});
    await page.goto(page_('recap-cut'));
    await page.evaluate(() => document.fonts.ready);
    const number = await page.evaluate(() => [...document.querySelectorAll('.slide')].findIndex(slide => slide.querySelector('.conclusion')) + 1);
    await page.evaluate(n => { location.hash = `#slide-${n}`; }, number);
    // The deck's own bars float over the slide's edges while presenting; they are not the slide's text.
    await page.addStyleTag({content: '.slide-frame{visibility:visible!important}.deck-bar,.deck-nav{visibility:hidden!important}'});
    await page.evaluate(() => {
      document.querySelectorAll('.build-pending').forEach(item => item.classList.remove('build-pending'));
      for (const animation of document.getAnimations()) try { animation.finish(); } catch {}
    });
    if (media === 'print') await page.emulateMedia({media: 'print'});
    const facts = await page.evaluate(n => {
      const slides = [...document.querySelectorAll('.slide')];
      const slide = slides[n - 1];
      const content = slide.querySelector('.slide-content'), foot = slide.querySelector('.slide-foot');
      const marks = slide.querySelectorAll('.cut-mark'), mark = marks[0] && getComputedStyle(marks[0]);
      const markBox = marks[0]?.getBoundingClientRect();
      const box = content.getBoundingClientRect(), footBox = foot.getBoundingClientRect(), slideBox = slide.getBoundingClientRect();
      const name = foot.querySelector('.deck-name').getBoundingClientRect();
      const top = document.elementFromPoint(name.left + name.width / 2, name.top + name.height / 2);
      return {
        cut: slides.map((item, index) => item.classList.contains('cut') ? index + 1 : 0).filter(Boolean),
        level: slide.classList.contains('denser'),
        mark: marks.length === 1 && content.contains(marks[0]) ? marks[0].textContent : null,
        markShown: Boolean(mark) && mark.display !== 'none' && mark.visibility !== 'hidden' && markBox.width > 0
          && markBox.bottom <= box.bottom + 1 && markBox.right <= box.right + 1,
        marks: document.querySelectorAll('.cut-mark').length,
        clipped: getComputedStyle(content).overflowY === 'hidden' && content.scrollHeight > content.clientHeight,
        clear: box.bottom <= footBox.top + 1 && box.bottom <= slideBox.bottom,
        footOnTop: Boolean(top && foot.contains(top)),
      };
    }, number);
    expect(facts.cut).toEqual([number]);
    expect(facts).toMatchObject({level: true, mark: '…', markShown: true, marks: 1, clipped: true, clear: true});
    if (media === 'screen') expect(facts.footOnTop).toBe(true);
    // Only lines cut by the content area of that slide, nothing over the title, the foot line or other text.
    const problems = await page.evaluate(measure);
    expect(problems.filter(item => !(item.slide === number && item.problem === 'cut at the slide edge'))).toEqual([]);
    expect(problems.some(item => item.slide === number)).toBe(true);
    expect(errors).toEqual([]);
  });
}

test('slide overflow: recap-cut, stacked reading: the whole text of the slide that is cut on the canvas is there', async ({page}) => {
  await page.setViewportSize({width: 375, height: 667});
  await page.goto(page_('recap-cut'));
  const facts = await page.evaluate(() => {
    const slide = [...document.querySelectorAll('.slide')].find(item => item.querySelector('.conclusion'));
    const content = slide.querySelector('.slide-content'), conclusion = slide.querySelector('.conclusion');
    return {cut: slide.classList.contains('cut'), overflow: getComputedStyle(content).overflowY,
      mark: document.querySelectorAll('.cut-mark, .cut-text').length, length: conclusion.textContent.length,
      end: conclusion.textContent.trim().slice(-39), caveats: slide.querySelectorAll('.caveats>li').length,
      noted: slide.closest('.slide-frame').querySelectorAll('.notes ul.caveats>li').length,
      shown: content.scrollHeight <= content.clientHeight + 1};
  });
  expect(facts).toMatchObject({cut: false, overflow: 'visible', mark: 0, caveats: 0, noted: 3, shown: true});
  expect(facts.length).toBeGreaterThan(1250);
  expect(facts.end).toBe('cũng không nêu ngân sách cho từng việc.');
});

// AC-S5, task S4b: the notes of a cut slide begin with the whole text of its content, under a heading the app writes,
// and the mark tells where it is: it has a name and opens the notes. A slide that is no longer cut loses the block.
test('slide overflow: recap-cut: the full text of the cut slide is in its notes and the mark opens them', async ({page}) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.setViewportSize({width: 1280, height: 720});
  await page.goto(page_('recap-cut'));
  await page.evaluate(() => document.fonts.ready);
  const number = await page.evaluate(() => [...document.querySelectorAll('.slide')].findIndex(slide => slide.querySelector('.conclusion')) + 1);
  await page.evaluate(n => { location.hash = `#slide-${n}`; }, number);
  await expect(page.locator('#counter')).toHaveText(new RegExp(`^${number} / `));
  const frame = page.locator('.slide-frame').nth(number - 1);
  const facts = await page.evaluate(n => {
    const frames = [...document.querySelectorAll('.slide-frame')];
    const frame = frames[n - 1], notes = frame.querySelector('.notes');
    const block = notes.querySelector('.cut-text');
    return {
      first: notes.firstElementChild === block,
      heading: block?.querySelector('.notes-label')?.textContent,
      text: block?.textContent.replace(/\s+/g, ' ') || '',
      caveats: [...notes.querySelectorAll('ul.caveats>li')].map(item => item.textContent.replace(/\s+/g, ' ').trim()),
      face: frame.querySelectorAll('.slide .caveats').length,
      all: notes.textContent.replace(/\s+/g, ' '),
      conclusion: frame.querySelector('.slide .conclusion').textContent.replace(/\s+/g, ' ').trim(),
      others: frames.filter(item => item !== frame && item.querySelector('.cut-text')).length,
      fields: block ? block.querySelectorAll('[data-field], [id], [contenteditable]').length : -1,
    };
  }, number);
  expect(facts).toMatchObject({first: true, heading: 'Toàn văn của slide', others: 0, fields: 0});
  expect(facts.text).toContain('cũng không nêu ngân sách cho từng việc.');
  expect(facts.text).toContain(facts.conclusion);
  // The caveats are not on the slide: they are in its notes, below the copy of the slide's text.
  expect(facts.face).toBe(0);
  expect(facts.caveats.length).toBe(3);
  for (const caveat of facts.caveats) expect(facts.all).toContain(caveat);
  expect(facts.text).toContain('Kết luận này có điểm cần lưu ý');
  // The mark has a name, and Enter on it opens the notes without moving the deck.
  const mark = frame.getByRole('button', {name: 'Slide bị cắt bớt: toàn văn ở phần ghi chú'});
  await expect(mark).toHaveCount(1);
  await expect(page.locator('body')).not.toHaveClass(/show-notes/);
  await mark.focus();
  await page.keyboard.press('Enter');
  await expect(page.locator('body')).toHaveClass(/show-notes/);
  await expect(frame.locator('.notes .cut-text')).toBeVisible();
  await expect(page.locator('#counter')).toHaveText(new RegExp(`^${number} / `));
  // A click opens them too, and does not advance either.
  await page.locator('#notes-toggle').click();
  await expect(page.locator('body')).not.toHaveClass(/show-notes/);
  await mark.click();
  await expect(page.locator('body')).toHaveClass(/show-notes/);
  await expect(page.locator('#counter')).toHaveText(new RegExp(`^${number} / `));
  // The text becomes short enough to fit; the deck fits again when the screen changes width: no cut, no block, no mark.
  await page.evaluate(n => { document.querySelectorAll('.slide')[n - 1].querySelector('.conclusion').textContent = 'Ngắn.'; }, number);
  // The stacked reading on a narrow screen shows the slide whole: no mark, no copy in the notes.
  await page.setViewportSize({width: 700, height: 720});
  await expect(frame.locator('.slide .conclusion')).toBeVisible();
  await expect(frame.locator('.cut-mark')).toBeHidden();
  await expect(frame.locator('.notes .cut-text')).toBeHidden();
  await page.setViewportSize({width: 1280, height: 720});
  await expect(frame.locator('.slide')).not.toHaveClass(/\bcut\b/);
  await expect(frame.locator('.cut-text')).toHaveCount(0);
  await expect(frame.locator('.cut-mark')).toHaveCount(0);
  expect(errors).toEqual([]);
});

// Change slide-face-notes: the summary and limits slides point at the presenter notes, where the long review notes are.
// Print and pictures have no notes, so there the words that point at them are left out; nothing else changes.
test('slide face notes: the pointer to the notes is shown on the screen and left out of print', async ({page}) => {
  await page.setViewportSize({width: 1280, height: 720});
  await page.goto(page_('recap-run6'));
  const pointers = page.locator('.slide .to-notes');
  await expect(pointers).toHaveCount(2);
  const shown = () => pointers.evaluateAll(items => items.map(item => getComputedStyle(item).display !== 'none'));
  expect(await shown()).toEqual([true, true]);
  await page.emulateMedia({media: 'print'});
  expect(await shown()).toEqual([false, false]);
  expect((await page.locator('.slide .recap-flag').innerText()).trim()).toBe('Kết luận này có điểm cần lưu ý.');
});

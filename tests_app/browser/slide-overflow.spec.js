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
// A wide screen presents the 1280x720 canvas. A phone reads the deck as stacked cards; its phone copy presents the
// canvas at every width.
const VIEWS = [
  {name: 'deck 1280x720', suffix: '', width: 1280, height: 720},
  {name: 'deck 375', suffix: '', width: 375, height: 667},
  {name: 'deck 320', suffix: '', width: 320, height: 568},
  {name: 'phone copy 375', suffix: '-phone', width: 375, height: 667},
  {name: 'phone copy 320', suffix: '-phone', width: 320, height: 568},
];
const CANVAS = ['deck 1280x720', 'phone copy 375', 'phone copy 320'];

// Known cases: slides whose content is still higher than their area. They no longer start above it or cover the
// title, but they run down over the foot line until a later task of the change makes them fit. Only the kinds of
// problem named here are accepted on them; any other problem fails, and a known case that has no problem fails too,
// so the list stays true.
// The recap slides left the list with S3: a recap over the size budget is now two slides that fit.
const KNOWN = [];

// Measures every text line of each slide as the line box it is set in (not the glyph box, which tall display faces
// make overlap by design), clipped by every box that hides its overflow.
function measure() {
  const problems = [];
  const frames = [...document.querySelectorAll('.slide-frame')];
  frames.forEach((frame, index) => {
    const slide = frame.querySelector('.slide');
    const box = slide.getBoundingClientRect();
    const scale = box.width / slide.offsetWidth || 1;
    const local = r => ({left: (r.left - box.left) / scale, right: (r.right - box.left) / scale, top: (r.top - box.top) / scale, bottom: (r.bottom - box.top) / scale});
    const content = slide.querySelector('.slide-content');
    const area = content && getComputedStyle(content).display !== 'contents' ? local(content.getBoundingClientRect()) : null;
    const lines = [];
    const walker = document.createTreeWalker(slide, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      if (!node.data.trim()) continue;
      const element = node.parentElement;
      // The cut mark sits over the cut content by design (spec point 4).
      if (element.closest('.sr-only, .cut-mark')) continue;
      const style = getComputedStyle(element);
      if (style.visibility === 'hidden') continue;
      let block = element;
      while (block !== slide && /^inline|^contents$/.test(getComputedStyle(block).display)) block = block.parentElement;
      const size = parseFloat(style.fontSize);
      const leading = style.lineHeight === 'normal' ? size * 1.2 : /px$/.test(style.lineHeight) ? parseFloat(style.lineHeight) : parseFloat(style.lineHeight) * size;
      // Boxes between the text and the slide that hide what overflows them, the slide included.
      const clips = [];
      let positioned = false;
      for (let up = element; up && up !== slide.parentElement; up = up.parentElement) {
        const s = getComputedStyle(up);
        if (s.overflowX !== 'visible' || s.overflowY !== 'visible') clips.push(local(up.getBoundingClientRect()));
        if (content && up !== content && content.contains(up) && /absolute|fixed/.test(s.position)) positioned = true;
      }
      const range = document.createRange();
      range.selectNodeContents(node);
      for (const rect of range.getClientRects()) {
        if (rect.width < 1) continue;
        const r = local(rect);
        const middle = (r.top + r.bottom) / 2;
        let line = {left: r.left, right: r.right, top: middle - leading / 2, bottom: middle + leading / 2};
        let cut = false;
        for (const clip of clips) {
          const next = {left: Math.max(line.left, clip.left), right: Math.min(line.right, clip.right), top: Math.max(line.top, clip.top), bottom: Math.min(line.bottom, clip.bottom)};
          if (next.bottom < line.bottom - 2 || next.top > line.top + 2) cut = true;
          line = next;
        }
        const region = element.closest('.slide-head') ? 'header' : element.closest('.slide-foot') ? 'footer'
          : element.closest('h1, h2') && !element.closest('.slide-content') ? 'title' : 'content';
        lines.push({...line, cut, block, region, positioned, text: node.data.trim().slice(0, 40)});
      }
    }
    const found = new Set();
    const report = (kind, line) => {
      const key = `${kind}|${line.text}`;
      if (!found.has(key)) found.add(key), problems.push({slide: index + 1, slideKind: (slide.className.match(/kind-(\S+)/) || [])[1], layout: slide.className.replace(/^slide /, ''), problem: kind, text: line.text});
    };
    for (const line of lines) {
      if (line.cut) report('cut at the slide edge', line);
      if (area && line.region === 'content' && !line.positioned && line.right > line.left && line.top < area.top - 2) report('starts above its content area', line);
    }
    for (let i = 0; i < lines.length; i++) for (let j = i + 1; j < lines.length; j++) {
      const a = lines[i], b = lines[j];
      if (a.block === b.block) continue;
      const width = Math.min(a.right, b.right) - Math.max(a.left, b.left), height = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
      if (width <= 2 || height <= 2) continue;
      const other = a.region === 'content' ? b : a, line = other === a ? b : a;
      report(other.region === 'content' ? 'overlaps text' : `overlaps ${other.region}`, line);
    }
  });
  return problems;
}

const RUNS = [
  ...VIEWS.flatMap(view => DECKS.map(deck => ({view, deck}))),
  ...ROTATIONS.map(deck => ({view: VIEWS[0], deck})),
];
for (const {view, deck} of RUNS) {
  test(`slide overflow: ${deck}, ${view.name}: no text covers other text or starts above its content area`, async ({page}) => {
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.setViewportSize({width: view.width, height: view.height});
    await page.goto(page_(deck + view.suffix));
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
// The counter, the slide heads, the outline list and the address agree with the frames, in the deck and in the phone
// copy; going to slide B from the outline tells the workspace its number.
for (const deck of DECKS) for (const suffix of ['', '-phone']) {
  test(`slide overflow: ${deck}${suffix}: the long recap is two slides and every count agrees`, async ({page}) => {
    await page.setViewportSize({width: 1280, height: 720});
    await page.addInitScript(() => {
      window.__sent = [];
      // The deck tells its parent frame the slide it shows; here the page stands in for the workspace.
      Object.defineProperty(window, 'parent', {value: {postMessage: data => window.__sent.push(data)}});
    });
    await page.goto(page_(deck + suffix));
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
          caveats: Boolean(frame.querySelector('.caveats')),
          takeaways: frame.querySelectorAll('.bullets>li, .big-list>li').length,
          notes: text(frame, '.notes'),
        })),
        next: frames[frames.length - 1].querySelector('.kind-limits') !== null,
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
    expect(a).toMatchObject({title: 'Điều cần nhớ', conclusion: true, caveats: true, takeaways: 0, number: facts.total - 2});
    expect(b).toMatchObject({title: 'Điều cần nhớ (tiếp)', conclusion: false, caveats: false, number: facts.total - 1,
      notes: 'Slide này không có ghi chú.'});
    expect(b.takeaways).toBeGreaterThanOrEqual(5);
    expect(facts.outline.slice(-3)).toEqual(['Điều cần nhớ', 'Điều cần nhớ (tiếp)', 'Giới hạn và nguồn']);
    expect(facts.next).toBe(true);
    // The outline takes the presenter to slide B; the address and the workspace get its number.
    if (suffix) await page.locator('#controls-toggle').click();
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
const CUT_VIEWS = [VIEWS[0], VIEWS[3], VIEWS[4]];
for (const view of CUT_VIEWS) for (const media of ['screen', 'print']) {
  if (media === 'print' && view !== VIEWS[0]) continue;
  test(`slide overflow: recap-cut, ${view.name}, ${media}: the slide that cannot fit is cut at its area with a mark`, async ({page}) => {
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.setViewportSize({width: view.width, height: view.height});
    await page.goto(page_('recap-cut' + view.suffix));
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
      shown: content.scrollHeight <= content.clientHeight + 1};
  });
  expect(facts).toMatchObject({cut: false, overflow: 'visible', mark: 0, caveats: 3, shown: true});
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
      caveats: [...frame.querySelectorAll('.slide .caveats>li')].map(item => item.textContent.replace(/\s+/g, ' ').trim()),
      conclusion: frame.querySelector('.slide .conclusion').textContent.replace(/\s+/g, ' ').trim(),
      others: frames.filter(item => item !== frame && item.querySelector('.cut-text')).length,
      fields: block ? block.querySelectorAll('[data-field], [id], [contenteditable]').length : -1,
    };
  }, number);
  expect(facts).toMatchObject({first: true, heading: 'Toàn văn của slide', others: 0, fields: 0});
  expect(facts.text).toContain('cũng không nêu ngân sách cho từng việc.');
  expect(facts.text).toContain(facts.conclusion);
  expect(facts.caveats.length).toBe(3);
  for (const caveat of facts.caveats) expect(facts.text).toContain(caveat);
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

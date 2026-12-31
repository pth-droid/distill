const {test, expect} = require('@playwright/test');
const path = require('node:path');
const {pathToFileURL} = require('node:url');
const {measure} = require('./slide-measure');

// AC-M4 and AC-M5 of docs/changes/editor-finishing.md, on the pages the engine writes: what a layout joins moves as one,
// and a drag never leaves a block on other text or outside the slide's safe area.
const url = name => pathToFileURL(path.resolve(`.feasibility/arrange-display/${name}.html`)).href;
const picture = pathToFileURL(path.resolve('.feasibility/picture-display/deck-edit-vi.html')).href;
const JOINED = ['arrows-1', 'arrows-2', 'arrows-3', 'arrows-4', 'timeline-1', 'timeline-2', 'timeline-3', 'timeline-v-1', 'timeline-v-2', 'timeline-v-3',
  'funnel-1', 'funnel-2', 'funnel-3', 'pyramid-1', 'pyramid-2', 'pyramid-3', 'pyramid-4', 'pyramid-outline-1', 'pyramid-outline-2', 'pyramid-outline-3',
  'pyramid-outline-4', 'pyramid-left-1', 'pyramid-left-2', 'pyramid-left-3', 'pyramid-left-4', 'icons-4', 'small-icons-4', 'four-col-4', 'bullets-3', 'two-col-head-3'];

// Every box a slide draws, in the order of the page, in canvas pixels: each element, and each ::before and ::after, which
// draw the arrows and the lines. A pseudo-element is placed from its containing block, so that block is named with it.
function drawing() {
  const slides = {};
  for (const slide of document.querySelectorAll('.slide-frame[data-slide] .slide')) {
    const name = `${slide.className.match(/ layout-(\S+)/)?.[1]}-${slide.className.match(/ variant-(\d)/)?.[1]}`;
    const frame = slide.getBoundingClientRect(), scale = frame.width / slide.offsetWidth || 1;
    const all = [slide, ...slide.querySelectorAll('*')];
    slides[name] = all.map((node, index) => {
      const css = getComputedStyle(node), r = node.getBoundingClientRect();
      const box = [(r.left - frame.left) / scale, (r.top - frame.top) / scale, r.width / scale, r.height / scale];
      const marks = ['::before', '::after'].map(side => {
        const s = getComputedStyle(node, side);
        if (s.content === 'none' || s.content === 'normal' || s.display === 'none') return null;
        let holder = node;
        if (s.position === 'absolute') while (holder !== slide && getComputedStyle(holder).position === 'static' && getComputedStyle(holder).transform === 'none') holder = holder.parentElement;
        return {content: s.content, holder: all.indexOf(holder), at: [s.left, s.top, s.width, s.height].map(parseFloat), paint: [s.backgroundColor, s.borderTopWidth, s.borderRightWidth, s.clipPath, s.translate, s.rotate].join(' ')};
      });
      const painted = !/, 0\)$/.test(css.backgroundColor) || css.borderTopWidth !== '0px' || css.borderLeftWidth !== '0px' || css.clipPath !== 'none' || node.matches('svg, svg *');
      return {index, tag: node.tagName + '.' + (node.getAttribute('class') || ''), text: node.children.length ? '' : node.textContent, box, marks, painted,
        part: node.closest('.slide > h2') ? 'title' : node.closest('.slide-content') ? 'list' : ''};
    });
  }
  return slides;
}
const near = (a, b, by = 1) => a.every((value, index) => Math.abs(value - b[index]) <= by || (Number.isNaN(value) && Number.isNaN(b[index])));

test.describe('joined layouts', () => {
  test.use({viewport: {width: 1280, height: 720}, reducedMotion: 'reduce'});
  const open = async (page, name) => { await page.goto(url(name)); await page.evaluate(() => document.fonts.ready); return page.evaluate(drawing); };

  test('after an offset every arrow, line and shape of the chain has moved with it by the same distance', async ({page}) => {
    const before = await open(page, 'joined'), after = await open(page, 'joined-moved');
    for (const name of JOINED) {
      expect(before[name], `${name} is drawn`).toBeTruthy();
      expect(after[name].length, name).toBe(before[name].length);
      const by = {title: [24, -8], list: [-16, 32], '': [0, 0]};
      after[name].forEach((node, index) => {
        const was = before[name][index], [x, y] = by[was.part];
        expect(near(node.box, [was.box[0] + x, was.box[1] + y, was.box[2], was.box[3]]), `${name} ${was.tag} "${was.text}": ${was.box} -> ${node.box}`).toBe(true);
        node.marks.forEach((mark, side) => {
          const old = was.marks[side];
          expect(Boolean(mark), `${name} ${was.tag}`).toBe(Boolean(old));
          if (!mark) return;
          // Placed from the same block, at the same place in it, and that block is in the part that moved.
          expect(mark.holder, `${name} ${was.tag} is placed from another block`).toBe(old.holder);
          expect(before[name][mark.holder].part, `${name} ${was.tag}`).toBe(was.part);
          expect(near(mark.at, old.at) && mark.paint === old.paint && mark.content === old.content, `${name} ${was.tag} ${JSON.stringify([old, mark])}`).toBe(true);
        });
      });
    }
  });

  test('after a reorder the arrows and lines stand between the places as before: none is left behind, doubled or gone', async ({page}) => {
    const before = await open(page, 'joined'), after = await open(page, 'joined-reordered');
    for (const name of JOINED) {
      expect(after[name].map(node => node.tag.replace(/ build-\S+/g, '')), name).toEqual(before[name].map(node => node.tag.replace(/ build-\S+/g, '')));
      const words = list => list.filter(node => node.text && /^(Khâu|Mức|Bên|\d\d:|Phần)/.test(node.text)).map(node => node.text);
      const was = words(before[name]);
      if (name !== 'two-col-head-3') expect(words(after[name]), name).toEqual([...was.slice(was.length / 4), ...was.slice(0, was.length / 4)]);
      else expect(words(after[name])).toEqual(['Bên B', 'Bên A']);
      after[name].forEach((node, index) => {
        const old = before[name][index];
        if (node.painted) expect(near(node.box, old.box, 4), `${name} ${old.tag}: ${old.box} -> ${node.box}`).toBe(true);
        node.marks.forEach((mark, side) => {
          const past = old.marks[side];
          expect(Boolean(mark), `${name} ${old.tag}`).toBe(Boolean(past));
          if (mark) expect(near(mark.at, past.at, 4) && mark.paint === past.paint, `${name} ${old.tag} ${JSON.stringify([past, mark])}`).toBe(true);
        });
      });
    }
  });

  test('print shows the moved parts where the room sees them', async ({page}) => {
    const titles = async name => { await page.goto(url(name)); await page.emulateMedia({media: 'print'}); return page.locator('.slide-frame[data-slide] .slide').evaluateAll(all => all.map(slide => { const a = slide.getBoundingClientRect(), b = slide.querySelector('h2').getBoundingClientRect(); return [b.x - a.x, b.y - a.y]; })); };
    const before = await titles('joined'), after = await titles('joined-moved');
    expect(after.length).toBe(JOINED.length);
    after.forEach((at, index) => expect(near(at, [before[index][0] + 24, before[index][1] - 8]), JOINED[index]).toBe(true));
  });
});

// Drags one part of the slide in view from its middle and returns what the editor did: the edit it asked for, or its
// message. The page stands alone here, so it answers itself as the workspace would refuse an edit.
async function dragUnit(page, unit, dx, dy) {
  await page.evaluate(() => { window.asked = []; });
  const spot = await page.evaluate(name => {
    const slide = document.querySelector('.slide-frame.is-current .slide');
    const pick = {title: ':scope > h1, :scope > h2', lead: '.lead', meta: '.meta', parts: '.parts', quote: '.quote', picture: '.slide-content figure', figure: '.kind-figure > .slide-content', list: '[data-field*=".points."], [data-field*=".entries."], [data-field*=".columns."], [data-field^="objectives."], [data-field^="takeaways."]'}[name];
    const root = pick === '.kind-figure > .slide-content' ? slide.matches('.kind-figure') && slide.querySelector('.slide-content') : slide.querySelector(pick);
    if (!root) return null;
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, node => node.data.trim() && !node.parentElement.closest('.sr-only, a, button') ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT);
    // The first text that is drawn; a figure also holds descriptions that are not.
    for (let text = walker.nextNode(); text; text = walker.nextNode()) {
      const range = document.createRange(); range.selectNodeContents(text);
      const r = range.getClientRects()[0];
      if (r?.width > 1 && root.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2))) return [r.left + r.width / 2, r.top + r.height / 2];
    }
    const r = root.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2];
  }, unit);
  if (!spot) return null;
  await page.mouse.click(...spot);
  // A whole list or a figure is dragged by the grip of its toolbar.
  if (unit === 'list' || unit === 'figure') {
    const wider = page.locator('.block-wider');
    for (let n = 0; n < 3 && await wider.isVisible(); n++) await wider.click();
    const grip = page.locator('.block-grip');
    if (!await grip.isVisible()) return null;
    const box = await grip.boundingBox();
    spot[0] = box.x + box.width / 2; spot[1] = box.y + box.height / 2;
  }
  await page.mouse.move(...spot);
  await page.mouse.down();
  await page.mouse.move(spot[0] + dx / 2, spot[1] + dy / 2, {steps: 2});
  await page.mouse.move(spot[0] + dx, spot[1] + dy, {steps: 3});
  await page.mouse.up();
  // The editor posts its edit while it handles the release, but the message arrives in a later task. Messages arrive in
  // the order they were posted, so once this marker is here, everything the drag asked for is here too.
  return page.evaluate(() => new Promise(resolve => {
    addEventListener('message', function arrived(event) {
      if (event.data !== 'drag-settled') return;
      removeEventListener('message', arrived);
      resolve({asked: window.asked.filter(op => op.type === 'offset'), say: document.querySelector('.block-say').textContent});
    });
    postMessage('drag-settled', '*');
  }));
}

test.describe('a safe result at 1280x720', () => {
  test.use({viewport: {width: 1500, height: 900}, reducedMotion: 'reduce'});
  for (const [name, target] of [['gallery title-1', 0], ['gallery title-2', 1], ['gallery title-3', 2], ['gallery title-4', 3], ['figures', url('edit-figures')], ['pictures', picture], ['joined layouts', url('joined-edit')]]) {
    test(`${name}: no accepted move covers text or leaves the safe area, on any slide`, async ({page}) => {
      test.setTimeout(240000);
      const fs = require('node:fs');
      const file = typeof target === 'number' ? pathToFileURL(path.resolve('.feasibility/arrange-display', fs.readdirSync('.feasibility/arrange-display').filter(f => /^edit-(?!figures)/.test(f)).sort()[target])).href : target;
      await page.addInitScript(() => { addEventListener('message', event => { if (event.data?.type === 'distill-structure') (window.asked ||= []).push(event.data.op); }); });
      await page.goto(file);
      await page.evaluate(() => document.fonts.ready);
      const total = await page.locator('.slide-frame').count(), outcomes = {accepted: 0, refused: 0}, layouts = new Set();
      const start = await page.evaluate(measure);
      const key = found => `${found.slide}|${found.problem}|${found.text}`, known = new Set(start.map(key));
      for (let number = 1; number <= total; number++) {
        await page.evaluate(n => { location.hash = `#slide-${n}`; }, number);
        await expect(page.locator(`#slide-${number}`)).toHaveClass(/is-current/);
        layouts.add(await page.locator(`#slide-${number} .slide`).evaluate(slide => slide.className.match(/ layout-(\S+)/)?.[1] || slide.className.match(/kind-(\S+)/)[1]));
        for (const unit of ['title', 'lead', 'meta', 'parts', 'quote', 'picture', 'list', 'figure']) for (const [dx, dy] of unit === 'list' ? [[0, -90], [18, 10]] : [[0, 150], [40, 12]]) {
          const done = await dragUnit(page, unit, dx, dy);
          if (!done) continue;
          expect(done.asked.length + (done.say ? 1 : 0), `${number} ${unit} ${dx},${dy}: ${JSON.stringify(done)}`).toBeLessThanOrEqual(1);
          if (done.asked.length) {
            outcomes.accepted++;
            // The part still stands where it was dropped: nothing new is covered, and it is inside the safe area.
            const found = (await page.evaluate(measure)).filter(problem => problem.slide === number && problem.problem !== 'starts above its content area' && !known.has(key(problem)));
            expect(found, `slide ${number} ${unit} ${dx},${dy}`).toEqual([]);
          } else if (done.say) outcomes.refused++;
          await page.evaluate(() => window.postMessage({type: 'distill-refused'}, '*'));
          await expect(page.locator('[data-shifted]')).toHaveCount(0);
          await page.keyboard.press('Escape');
        }
      }
      console.log(name, JSON.stringify(outcomes), [...layouts].join(' '));
      expect(outcomes.refused).toBeGreaterThan(3);
      expect(outcomes.accepted).toBeGreaterThan(3);
    });
  }
});

// The lines a part's words stand in, from the top of the first to the bottom of the last, in canvas pixels.
const standsAt = (page, selector) => page.locator(`.slide-frame.is-current ${selector}`).evaluate(node => {
  const slide = node.closest('.slide'), frame = slide.getBoundingClientRect(), k = frame.width / 1280, tops = [], bottoms = [];
  const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT, text => text.data.trim() && !text.parentElement.closest('.edit-remove, .sr-only') ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT);
  for (let text = walker.nextNode(); text; text = walker.nextNode()) {
    const range = document.createRange(), high = parseFloat(getComputedStyle(text.parentElement).lineHeight) / 2;
    range.selectNodeContents(text);
    for (const r of range.getClientRects()) { const middle = ((r.top + r.bottom) / 2 - frame.top) / k; tops.push(middle - high); bottoms.push(middle + high); }
  }
  // The cover's title has a line drawn under it: the gap begins there.
  if (parseFloat(getComputedStyle(node).borderBottomWidth)) bottoms.push((node.getBoundingClientRect().bottom - frame.top) / k);
  return {top: Math.min(...tops), bottom: Math.max(...bottoms), scale: k};
});

test.describe('equal gaps', () => {
  test.use({viewport: {width: 1500, height: 900}, reducedMotion: 'reduce'});
  // The cover has three parts one under the other. The lead goes to the middle of its room; the details go where the gap
  // above them is the gap between the title and the lead.
  for (const [name, part, wanted] of [
    ['between two parts', '.lead', ({title, lead, meta}) => ((title.bottom + meta.top) - (lead.top + lead.bottom)) / 2],
    ['like the gap before it', '.meta', ({title, lead, meta}) => lead.bottom + (lead.top - title.bottom) - meta.top],
  ]) {
    test(`a part dropped near an equal gap lands on it and the two gaps are shown, ${name}; Alt switches it off`, async ({page}) => {
      await page.addInitScript(() => { addEventListener('message', event => { if (event.data?.type === 'distill-structure') (window.asked ||= []).push(event.data.op); }); });
      await page.goto(url('edit-1'));
      await page.evaluate(() => document.fonts.ready);
      await expect(page.locator('#slide-1')).toHaveClass(/is-current/);
      const all = async () => ({title: await standsAt(page, 'h1'), lead: await standsAt(page, '.lead'), meta: await standsAt(page, '.meta')});
      const home = await all(), goal = wanted(home), {scale} = home.title;
      // Far enough from its own place that only the gap can hold it, and dropped 4 px short of the goal.
      expect(Math.abs(goal) * scale).toBeGreaterThan(8);
      const wish = goal - Math.sign(goal) * 4;
      const go = async alt => {
        const box = await page.locator(`.slide-frame.is-current ${part}`).boundingBox(), from = [box.x + 30, box.y + 12];
        await page.mouse.move(...from);
        await page.mouse.down();
        if (alt) await page.keyboard.down('Alt');
        await page.mouse.move(from[0], from[1] + wish * scale, {steps: 5});
        const shown = await page.locator('.block-gap[data-axis="y"]').evaluateAll(nodes => nodes.map(node => { const r = node.getBoundingClientRect(); return r.height - 2 * node.clientTop; }));  // without the mark's own end lines
        const lines = await page.locator('.block-guide').count();
        await page.mouse.up();
        if (alt) await page.keyboard.up('Alt');
        await expect.poll(() => page.evaluate(() => window.asked?.length)).toBe(1);
        const [asked] = await page.evaluate(() => window.asked.splice(0)), now = await all();
        await page.evaluate(() => window.postMessage({type: 'distill-refused'}, '*'));
        await expect(page.locator('[data-shifted]')).toHaveCount(0);
        return {shown, lines, asked, now};
      };
      const snapped = await go(false);
      expect(snapped.asked).toMatchObject({type: 'offset', unit: part.slice(1)});
      expect(Math.abs(snapped.asked.by[1] - goal)).toBeLessThanOrEqual(.51);  // offsets are whole pixels
      expect(snapped.shown).toHaveLength(2);
      const gap = ({title, lead, meta}) => [lead.top - title.bottom, meta.top - lead.bottom], [one, two] = gap(snapped.now);
      expect(Math.abs(one - two)).toBeLessThanOrEqual(1.1);
      // The two marks are as long as the gaps and as each other.
      for (const long of snapped.shown) expect(Math.abs(long / scale - one)).toBeLessThan(1.1);
      expect(Math.abs(snapped.shown[0] - snapped.shown[1])).toBeLessThan(1);
      const free = await go(true);
      expect(free.lines).toBe(0);
      expect(Math.abs(free.asked.by[1] - wish)).toBeLessThanOrEqual(1);
      expect(Math.abs(free.asked.by[1] - snapped.asked.by[1])).toBeGreaterThanOrEqual(3);
    });
  }
});

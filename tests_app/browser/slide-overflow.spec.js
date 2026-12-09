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
const KNOWN = [
  {deck: /^recap-run[356](-r\d+)?$/, kind: 'recap', views: CANVAS, accept: ['overlaps footer', 'cut at the slide edge'],
    reason: 'S3: a recap over the size budget becomes two slides (spec point 3); S4 then marks a cut as a last resort'},
];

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
      if (element.closest('.sr-only')) continue;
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

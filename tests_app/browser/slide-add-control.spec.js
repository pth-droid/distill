// Finding F-M3-2 of docs/changes/editor-finishing.md (AC-M8): the Add control of a list never lies over a Remove button, on
// every slide of the fixture decks, with the canvas and in the stacked view of a narrow window. And no Remove button lies
// over the middle of another one, where the canvas is small and the lines of a list stand closer than a button is high.
const {test, expect} = require('@playwright/test');
const fs = require('node:fs');
const path = require('node:path');
const {pathToFileURL} = require('node:url');

const folder = '.feasibility/arrange-display';
const decks = () => [...fs.readdirSync(folder).filter(name => /^edit-/.test(name)).sort(), 'joined-edit.html'].map(name => path.join(folder, name)).concat('.feasibility/picture-display/deck-edit-vi.html');

// The fixture pages do not carry what the server adds to a page it opens for an edit: the lists with room for one more block
// and the lists a block can leave. Here every list has both, so each place where the two controls can stand is seen.
function withControls(file, to) {
  const page = fs.readFileSync(file, 'utf8'), lists = {};
  for (const [, field] of page.matchAll(/data-field="([^"]+)"/g)) for (const [, list] of [field.match(/^(.*\b(?:points|entries|columns|objectives|takeaways))\.\d+/), field.match(/^(.*\.columns)\.\d+\./), field.replace(/\.columns\.\d+\.points\./, '.rows.').match(/^(.*\.rows)\.\d+/)].filter(Boolean)) lists[list] = {count: 9, keep: 1};
  const mark = (id, value) => `<script type="application/json" id="${id}">${JSON.stringify(value)}</script>`;
  fs.writeFileSync(to, page.replace('</head>', () => mark('distill-removable', lists) + mark('distill-addable', Object.keys(lists)) + '</head>'));
  return pathToFileURL(to).href;
}

// Each Add control in view and the Remove buttons its box meets. A button that is not shown yet (it shows on hover) takes
// clicks too, so it counts.
function overlaps() {
  const seen = node => { const css = getComputedStyle(node), r = node.getBoundingClientRect(); return css.visibility !== 'hidden' && r.width > 0 ? r : null; };
  const removes = [...document.querySelectorAll('.edit-remove')].map(node => [node.dataset.remove, seen(node)]).filter(([, r]) => r);
  // How far it stands from the nearest block of its list; a row or a column of a table counts as its table.
  const distance = (list, a) => Math.min(...[...document.querySelectorAll(`[data-remove^="${list}."]`)].filter(node => /^\d+$/.test(node.dataset.remove.slice(list.length + 1))).map(node => (node.closest('table') || node.parentElement).getBoundingClientRect())
    .map(b => Math.hypot(Math.max(0, b.left - a.right, a.left - b.right), Math.max(0, b.top - a.bottom, a.top - b.bottom))));
  return [...document.querySelectorAll('.block-add')].map(node => [node.dataset.add, seen(node)]).filter(([, r]) => r).map(([list, a]) => ({
    list, layout: (document.querySelector(`[data-remove^="${list}."]`).closest('.slide').className.match(/layout-\S+|variant-\d+/g) || ['no layout']).join(' '), far: distance(list, a), at: [a.left, a.top, a.right, a.bottom].map(Math.round),
    on: removes.filter(([, b]) => a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top).map(([place]) => place),
  }));
}

// The Remove buttons whose middle is under another Remove button.
function buried() {
  const all = [...document.querySelectorAll('.edit-remove')].filter(node => getComputedStyle(node).visibility !== 'hidden').map(node => [node, node.getBoundingClientRect()]).filter(([, r]) => r.width);
  return all.filter(([node, a]) => all.some(([other, b]) => other !== node && Math.abs(a.left - b.left) < a.width / 2 && Math.abs(a.top - b.top) < a.height / 2)).map(([node]) => node.dataset.remove);
}

for (const [view, width, height] of [['canvas', 1500, 900], ['small canvas', 1000, 640], ['smallest canvas', 800, 560], ['stacked', 700, 900], ['phone', 390, 844]]) {
  test(`no Add control meets a Remove button: ${view}`, async ({page}, testInfo) => {
    test.setTimeout(240000);
    await page.setViewportSize({width, height});
    await page.emulateMedia({reducedMotion: 'reduce'});
    const met = [], lists = new Set();
    let checked = 0;
    for (const deck of decks()) {
      await page.goto(withControls(deck, testInfo.outputPath(path.basename(deck))));
      await page.evaluate(() => document.fonts.ready);
      const total = await page.locator('.slide-frame').count();
      for (let number = 1; number <= total; number++) {
        const frame = page.locator('.slide-frame').nth(number - 1);
        if (width > 760) {
          await page.evaluate(n => { location.hash = `#slide-${n}`; }, number);
          await expect(frame).toHaveClass(/is-current/);
        } else await frame.evaluate(node => node.scrollIntoView({block: 'center'}));
        await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
        const under = await page.evaluate(buried);
        if (under.length) met.push(`under another Remove: ${path.basename(deck)} slide ${number}: ${under}`);
        for (const {list, at, on, far, layout} of await page.evaluate(overlaps)) {
          checked++;
          lists.add(list.replace(/^.*\d\./, ''));
          if (far > 90) met.push(`far: ${path.basename(deck)} slide ${number} ${layout}: ${list} at ${at}, ${Math.round(far)} px away`);
          if (on.length) met.push(`${path.basename(deck)} slide ${number} ${layout}: ${list} at ${at} on ${on}`);
        }
      }
    }
    console.log(view, checked, 'Add controls checked;', [...lists].join(' '));
    expect(checked).toBeGreaterThan(20);
    expect(met).toEqual([]);
  });
}
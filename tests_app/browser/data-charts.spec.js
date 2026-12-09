const {test, expect} = require('@playwright/test');
const fs = require('node:fs/promises');
const path = require('node:path');
const {pathToFileURL} = require('node:url');
const {looks} = require('../../engine/src/look_details.json');
const {data_charts: {plans}} = require('../fixtures/spec-pages.json');

const fixture = name => pathToFileURL(path.resolve('.feasibility/figure-fixtures', name + '.html')).href;
const chartFixture = name => pathToFileURL(path.resolve('.feasibility/chart-fixtures', name + '.html')).href;
const evidence = process.env.DISTILL_CHART_EVIDENCE;

async function picture(locator, name) {
  if (evidence) {
    await fs.mkdir(evidence, {recursive: true});
    await locator.screenshot({path: path.join(evidence, name + '.png'), animations: 'disabled'});
  }
}

// Reader page tokens: a highlighted mark keeps its series colour and gains an ink outline.
const accent = {light: '#205e5b', dark: '#94d8c9'};
const ink = {light: '#222b30', dark: '#e5eee9'};
// A filled mark with an ink outline. The CSS may write the ink short (#fff).
const outlinedBy = hex => [hex, hex.replace(/^#(.)\1(.)\2(.)\3$/i, '#$1$2$3')]
  .map(form => `path[stroke="${form}"]:not([fill="none"])`).join(', ');
const outlined = theme => outlinedBy(ink[theme]);
const display = (mark, unit) => mark.text ?? mark.value + (unit === '%' || !unit ? unit : ' ' + unit);

async function paintedPoint(svg, selector) {
  await svg.scrollIntoViewIfNeeded();
  return svg.evaluate((node, selector) => {
    for (const mark of node.querySelectorAll(selector)) {
      const box = mark.getBoundingClientRect();
      for (const y of [.5, .3, .7]) {
        for (const x of [.5, .3, .7, .15, .85]) {
          const point = {x: box.left + box.width * x, y: box.top + box.height * y};
          if (document.elementFromPoint(point.x, point.y) === mark) return point;
        }
      }
    }
    return null;
  }, selector);
}

function expectedValues(plan) {
  const {chart} = plan;
  return chart.categories.flatMap((category, i) => [
    category, ...chart.series.map(item => display(item.values[i], item.unit ?? chart.unit)),
  ]);
}

for (const [form, plan] of Object.entries(plans)) {
  test('chart form ' + form + ' draws and reads on the page and slide', async ({browser, page}) => {
    const highlighted = plan.chart.categories.indexOf(plan.chart.highlight);
    const possible = plan.chart.series.map(item => display(item.values[highlighted], item.unit ?? plan.chart.unit));
    const exactValue = new RegExp(possible.map(value => value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|'));
    const expected = possible[0];
    for (const width of [1280, 375]) {
      const mobile = width === 375;
      const reader = await browser.newPage({hasTouch: mobile, viewport: {width, height: 820}});
      try {
        const errors = [];
        reader.on('pageerror', error => errors.push(error.message));
        await reader.goto(chartFixture(form));
        const figure = reader.locator('[data-figure-type="chart"]');
        const chart = figure.locator('.data-chart');
        const svg = chart.locator('svg').first();
        await expect(chart).toHaveAttribute('data-chart-form', form);
        await expect(figure.locator('.chart-finding')).toHaveText(plan.chart.finding);
        await expect(figure.locator('tbody td')).toHaveText(expectedValues(plan));
        const layout = mobile ? 'narrow' : 'wide';
        await expect(chart).toHaveAttribute('data-layout', layout);
        for (const theme of ['light', 'dark']) {
          await reader.mouse.move(1, 1);
          await reader.evaluate(theme => { document.documentElement.dataset.theme = theme; }, theme);
          await expect(svg.locator(outlined(theme)).first()).toBeVisible();
          await expect(svg.locator(`path[fill="${accent[theme]}"]`)).toHaveCount(0);
          expect(await reader.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
          if (theme === 'light') await picture(figure, form + '-page-' + width);
          if (form === 'ranked_bar') {
            const row = chart.getByRole('button', {name: new RegExp(plan.chart.highlight)});
            await (mobile ? row.tap() : row.hover());
          } else {
            const point = await paintedPoint(svg, outlined(theme));
            expect(point, form + ' highlighted mark must be hit-testable').not.toBeNull();
            await (mobile ? reader.touchscreen.tap(point.x, point.y) : reader.mouse.move(point.x, point.y));
          }
          const readout = chart.locator('output').first();
          await expect(readout).toContainText(plan.chart.highlight);
          await expect(readout).toContainText(exactValue);
        }
        if (mobile) {
          await reader.setViewportSize({width: 320, height: 820});
          await expect.poll(() => reader.evaluate(() => document.documentElement.scrollWidth))
            .toBeLessThanOrEqual(320);
        }
        expect(errors).toEqual([]);
      } finally {
        await reader.close();
      }
    }
    await page.setViewportSize({width: 1366, height: 820});
    await page.goto(chartFixture(form + '-deck'));
    const frame = page.locator('.slide-frame').filter({has: page.locator('.data-chart')});
    await expect(frame).toHaveCount(1);
    await page.goto(chartFixture(form + '-deck') + '#' + await frame.getAttribute('id'));
    await page.evaluate(() => { document.documentElement.dataset.theme = 'light'; });
    const slide = frame.locator('.slide');
    const svg = slide.locator('.data-chart svg').first();
    await expect(svg).toBeVisible();
    await expect(slide.getByRole('heading', {level: 2})).toHaveText(plan.chart.finding);
    await expect(svg.locator('text').filter({hasText: expected}).first()).toBeVisible();
    for (const value of new Set(plan.chart.series.flatMap(item =>
      item.values.map(mark => display(mark, item.unit ?? plan.chart.unit))))) {
      await expect(svg.locator('text').filter({hasText: value}).first()).toBeVisible();
    }
    expect(await slide.evaluate(node => [node.offsetWidth, node.offsetHeight])).toEqual([1280, 720]);
    expect(await svg.locator('text').evaluateAll(nodes =>
      nodes.every(node => parseFloat(getComputedStyle(node).fontSize) >= 18))).toBe(true);
    const chartBox = await slide.locator('.data-chart').boundingBox();
    const footer = await slide.locator('.slide-foot').boundingBox();
    expect(chartBox.y + chartBox.height).toBeLessThanOrEqual(footer.y + 1);
    await picture(slide, form + '-slide');
    await page.locator('#notes-toggle').click();
    await expect(frame.locator('.notes tbody td')).toHaveText(expectedValues(plan));
  });
}

test('each chart form keeps its finding and full table with scripts off', async ({browser}) => {
  const page = await browser.newPage({javaScriptEnabled: false, viewport: {width: 375, height: 820}});
  try {
    for (const [form, plan] of Object.entries(plans)) {
      await page.goto(chartFixture(form));
      const figure = page.locator('[data-figure-type="chart"]');
      await expect(figure.locator('.chart-finding')).toHaveText(plan.chart.finding);
      await expect(figure.getByRole('table')).toBeVisible();
      await expect(figure.locator('tbody td')).toHaveText(expectedValues(plan));
      await expect(figure.locator('svg')).toHaveCount(0);
    }
  } finally {
    await page.close();
  }
});

test('grouped columns draw the checked plan on the learning page', async ({page}) => {
  await page.goto(chartFixture('grouped_column'));
  const figure = page.locator('[data-figure-type="chart"]');
  await expect(figure.getByRole('table')).toContainText('16.5 kg');
  await expect(figure.locator('svg')).toBeVisible({timeout: 3000});
});

test('the donut keeps a headline figure when the description omits a highlight', async ({page}) => {
  const html = await fs.readFile(new URL(chartFixture('donut')), 'utf8');
  const description = html.replace('"highlight": "North"', '"highlight": null');
  expect(description).not.toBe(html);
  await page.setContent(description);
  await expect(page.locator('.chart-center')).toHaveText('60%');
  await expect(page.locator('.chart-center')).toBeVisible();
});

test('scatter keeps the clean interior ticks on both axes and hides the padded ends', async ({page}) => {
  await page.setViewportSize({width: 1366, height: 820});
  for (const deck of [false, true]) {
    const url = chartFixture(deck ? 'scatter-deck' : 'scatter');
    await page.goto(url);
    if (deck) {
      const frame = page.locator('.slide-frame').filter({has: page.locator('.data-chart')});
      await page.goto(url + '#' + await frame.getAttribute('id'));
    }
    const svg = page.locator('.data-chart svg');
    await expect(svg.getByText('24', {exact: true})).toBeVisible();
    await expect(svg.getByText('1', {exact: true})).toBeVisible();
    for (const padded of ['0.6', '6.4', '6.72', '25.28']) {
      await expect(svg.getByText(padded, {exact: true})).toHaveCount(0);
    }
  }
});

test('the worker builds a Vietnamese chart and opens it in the app reader', async ({page}) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const transcript = [
    '1\n00:00:00,000 --> 00:00:09,000\nQuầy Bắc đạt 24 phần trăm.',
    '2\n00:00:10,000 --> 00:00:19,000\nQuầy Nam đạt 16,5 phần trăm.',
    '3\n00:00:20,000 --> 00:00:29,000\nQuầy Đông đạt 8 phần trăm.',
  ].join('\n\n');
  await page.goto('/#library');
  await page.locator('.nav-item[data-view="new"]').click();
  await page.getByRole('button', {name: 'Transcript file', exact: true}).click();
  await page.locator('#source-file').setInputFiles({
    name: 'counter-rates.srt', mimeType: 'text/plain', buffer: Buffer.from(transcript),
  });
  await page.locator('#import-title').fill('Vietnamese chart fixture');
  await page.getByText('Options for this page', {exact: true}).click();
  await page.locator('#new-language').selectOption('vi');
  await page.getByRole('button', {name: 'Create interactive page'}).click();
  await expect(page.locator('#job-detail')).toContainText('Your learning page is ready.', {timeout: 20000});
  await page.locator('.nav-item[data-view="library"]').click();
  const card = page.locator('.page-card').filter({hasText: 'Vietnamese chart fixture'});
  await card.getByRole('button', {name: 'Explore'}).click();
  const reader = page.frameLocator('#reader-frame');
  const figure = reader.locator('[data-figure-type="chart"]');
  await expect(figure.locator('.chart-finding')).toHaveText('Quầy Bắc cao nhất với 24 phần trăm.');
  await expect(figure.locator('svg')).toBeVisible();
  await expect(figure.locator('tbody td')).toHaveText([
    'Quầy Bắc', '24 phần trăm', 'Quầy Nam', '16,5 phần trăm',
    'Quầy Đông', '8 phần trăm', 'Minh họa', 'Minh họa',
  ]);
  await figure.getByRole('button', {name: /Quầy Nam/}).hover();
  await expect(figure.locator('output')).toContainText('16,5 phần trăm');
  expect(errors).toEqual([]);
});

test('ranked bars reveal exact labels and values and redraw in the available width and theme', async ({page, browser}) => {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.setViewportSize({width: 1280, height: 800});
  await page.goto(fixture('ranked-chart'));
  await page.evaluate(() => { document.documentElement.dataset.theme = 'light'; });
  const chart = page.locator('.data-chart');
  const svg = chart.locator('svg');
  await expect(svg).toBeVisible({timeout: 3000});
  await expect(chart).toHaveAttribute('data-layout', 'wide');
  await expect(svg.locator(outlined('light'))).toHaveCount(1);
  await expect(svg.locator('path[fill="#00897b"]')).toHaveCount(4);
  await expect(svg.locator(`path[fill="${accent.light}"]`)).toHaveCount(0);
  const initialWidth = await svg.getAttribute('width');

  await chart.getByRole('button', {name: /Nứt lần đầu/}).hover();
  await expect(chart.locator('output')).toHaveText(/Nứt lần đầu.*196°C/);
  await chart.getByRole('button', {name: /Mốc minh họa/}).hover();
  await expect(chart.locator('output')).toHaveText(/Mốc minh họa.*Minh họa/);
  await expect(chart.locator('output')).not.toContainText('73');

  await page.evaluate(() => { document.documentElement.dataset.theme = 'dark'; });
  await expect(svg.locator(outlined('dark'))).toHaveCount(1);
  await expect(svg.locator(`path[fill="${accent.dark}"]`)).toHaveCount(0);
  for (const width of [1024, 760, 500, 375, 320]) {
    await page.setViewportSize({width, height: 800});
    await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
  }
  await expect(chart).toHaveAttribute('data-layout', 'narrow');
  await expect(svg).not.toHaveAttribute('width', initialWidth);
  await expect.poll(() => svg.evaluate(node => node.getBoundingClientRect().width))
    .toBeLessThanOrEqual(320);
  expect(errors).toEqual([]);

  const touch = await browser.newPage({hasTouch: true, viewport: {width: 375, height: 800}});
  try {
    await touch.goto(fixture('ranked-chart'));
    await touch.getByRole('button', {name: /Ra lò.*210/}).tap();
    await expect(touch.locator('.data-chart output')).toHaveText(/Ra lò.*210 °C/);
  } finally {
    await touch.close();
  }
});

test('the finding and every table row are available with JavaScript disabled', async ({browser}) => {
  const page = await browser.newPage({javaScriptEnabled: false, viewport: {width: 320, height: 800}});
  try {
    await page.goto(fixture('ranked-chart'));
    const figure = page.locator('[data-figure-type="chart"]');
    await expect(figure.locator('.chart-finding')).toHaveText('Ra lò cao nhất ở 210 °C.');
    await expect(figure.getByRole('table')).toBeVisible();
    await expect(figure.locator('tbody tr')).toHaveText([
      'Điểm chuyển90 °C', 'Nứt lần đầu196°C', 'Ra lò210 °C', 'Mốc minh họaMinh họa',
    ]);
    await expect(figure.locator('svg')).toHaveCount(0);
  } finally {
    await page.close();
  }
});

test('the slide shows the finding and direct chart labels, with the full table in notes', async ({page}) => {
  await page.setViewportSize({width: 1366, height: 800});
  await page.goto(fixture('ranked-chart-deck'));
  const frame = page.locator('.slide-frame').filter({has: page.locator('.data-chart')});
  await expect(frame).toHaveCount(1, {timeout: 3000});
  await page.goto(fixture('ranked-chart-deck') + '#' + await frame.getAttribute('id'));
  const slide = frame.locator('.slide');
  await expect(slide.getByRole('heading', {level: 2})).toHaveText('Ra lò cao nhất ở 210 °C.');
  const svg = slide.locator('.data-chart svg');
  await expect(svg).toBeVisible();
  for (const value of ['210 °C', '196°C', '90 °C', 'Minh họa']) {
    await expect(svg.getByText(value, {exact: true})).toBeVisible();
  }
  await expect(svg).not.toContainText('73.25');
  await expect(slide.locator('.chart-mark')).toHaveCount(0);
  expect(await slide.evaluate(node => [node.offsetWidth, node.offsetHeight])).toEqual([1280, 720]);
  expect(await svg.locator('text').evaluateAll(labels => labels.every(label => parseFloat(getComputedStyle(label).fontSize) >= 18)))
    .toBe(true);
  const [plot, footer] = await Promise.all([svg.boundingBox(), slide.locator('.slide-foot').boundingBox()]);
  expect(plot.y + plot.height).toBeLessThanOrEqual(footer.y + 1);

  for (const look of looks) {
    for (const theme of ['light', 'dark']) {
      await page.evaluate(({id, theme}) => {
        document.documentElement.dataset.look = id;
        document.documentElement.dataset.theme = theme;
      }, {id: look.id, theme});
      const tokens = look.designed[theme];
      const fills = (tag) => svg.locator(tag).evaluateAll(nodes => nodes.map(node => getComputedStyle(node).fill));
      const rgb = hex => 'rgb(' + hex.slice(1).match(/../g).map(channel => parseInt(channel, 16)).join(', ') + ')';
      // Every bar keeps series colour 1; only the highlighted bar carries the ink outline.
      await expect.poll(() => svg.locator('path:not([fill="none"])').evaluateAll(nodes =>
        nodes.map(node => [getComputedStyle(node).fill, getComputedStyle(node).stroke])))
        .toEqual(expect.arrayContaining([[rgb(tokens['data-1']), rgb(tokens.ink)], [rgb(tokens['data-1']), 'none']]));
      if (tokens.accent !== tokens['data-1']) expect(await fills('path')).not.toContain(rgb(tokens.accent));
      await expect.poll(() => fills('text')).toEqual(expect.arrayContaining([rgb(tokens.ink)]));
    }
  }
  await page.locator('#notes-toggle').click();
  const notes = frame.locator('.notes');
  await expect(notes.getByRole('table')).toBeVisible();
  await expect(notes.locator('tbody tr')).toHaveCount(4);
  await expect(slide.getByRole('table')).toHaveCount(0);
});

// Every painted path of the chart, with the colours and stroke the SVG carries.
async function paintedPaths(svg) {
  return svg.evaluate(node => [...node.querySelectorAll('path')]
    .filter(path => !path.closest('pattern, defs, clipPath'))
    .map(path => {
      const box = path.getBoundingClientRect();
      return {
        fill: (path.getAttribute('fill') || '').toLowerCase(),
        stroke: (path.getAttribute('stroke') || '').toLowerCase(),
        width: parseFloat(path.getAttribute('stroke-width') || '0'),
        x: box.left, area: box.width * box.height,
      };
    }));
}

async function openSlide(page, url) {
  await page.setViewportSize({width: 1366, height: 820});
  await page.goto(url);
  const frame = page.locator('.slide-frame').filter({has: page.locator('.data-chart')});
  await expect(frame).toHaveCount(1);
  await page.goto(url + '#' + await frame.getAttribute('id'));
  await expect(frame.locator('.data-chart svg').first()).toBeVisible();
  return frame;
}

// Looks where the accent equals or is near a series colour (maroon light: the
// same hex as series 1; workshop light: almost the same; navy dark: near series 2).
const highlightLooks = [['maroon', 'light'], ['workshop', 'light'], ['navy', 'dark']];

test('a highlighted category keeps each series colour and gains an ink outline', async ({page}) => {
  const frame = await openSlide(page, chartFixture('grouped_column-deck'));
  const chart = frame.locator('.data-chart');
  const svg = chart.locator('svg').first();
  for (const [id, theme] of highlightLooks) {
    await page.evaluate(({id, theme}) => {
      document.documentElement.dataset.look = id;
      document.documentElement.dataset.theme = theme;
    }, {id, theme});
    const tokens = looks.find(look => look.id === id).designed[theme];
    const [first, second] = [tokens['data-1'], tokens['data-2']];
    const name = id + ' ' + theme;
    await expect.poll(async () => (await paintedPaths(svg)).filter(path => path.fill === second).length, name)
      .toBe(3);
    const paths = await paintedPaths(svg);
    const marks = paths.filter(path => path.area > 0 && path.fill && path.fill !== 'none' && path.fill !== 'transparent');
    // (a) Each of the six bars keeps its own series colour; no bar is repainted.
    expect(marks.map(mark => mark.fill).sort(), name).toEqual([first, first, first, second, second, second].sort());
    if (tokens.accent !== first) expect(marks.filter(mark => mark.fill === tokens.accent), name).toEqual([]);
    for (const fill of [first, second]) {
      const bars = marks.filter(mark => mark.fill === fill).sort((a, b) => a.x - b.x);
      // (b) The North bar (leftmost) of each series keeps that series colour and
      // (c) carries the ink outline; the other bars carry none.
      expect(bars[0].stroke, name + ' North ' + fill).toBe(tokens.ink);
      expect(bars[0].width, name + ' North ' + fill).toBeGreaterThanOrEqual(2);
      for (const bar of bars.slice(1)) expect(bar.stroke === tokens.ink && bar.width > 0, name).toBe(false);
    }
    // The key shows the series colours, so it agrees with the bars.
    const keys = chart.locator('.chart-key-item');
    if (await keys.count()) {
      expect(await keys.evaluateAll(items => items.map(item => item.style.getPropertyValue('--chart-key-color'))), name)
        .toEqual([first, second]);
    }
  }
});

test('a highlighted series line is thicker and keeps its colour', async ({page}, testInfo) => {
  const limits = require('../fixtures/chart-limits.json');
  const html = await fs.readFile(new URL(chartFixture('limits-line-deck')), 'utf8');
  const highlighted = html.replace('"highlight": null}', '"highlight": ' + JSON.stringify(limits.series[1]) + '}');
  expect(highlighted).not.toBe(html);
  const file = testInfo.outputPath('limits-line-highlight-deck.html');
  await fs.writeFile(file, highlighted);
  const frame = await openSlide(page, pathToFileURL(file).href);
  const svg = frame.locator('.data-chart svg').first();
  for (const [id, theme] of highlightLooks) {
    await page.evaluate(({id, theme}) => {
      document.documentElement.dataset.look = id;
      document.documentElement.dataset.theme = theme;
    }, {id, theme});
    const tokens = looks.find(look => look.id === id).designed[theme];
    const name = id + ' ' + theme;
    const line = async fill => (await paintedPaths(svg))
      .filter(path => path.fill === 'none' && path.stroke === fill)
      .reduce((widest, path) => Math.max(widest, path.width), 0);
    await expect.poll(() => line(tokens['data-2']), name).toBeGreaterThan(0);
    const [plain, strong] = [await line(tokens['data-1']), await line(tokens['data-2'])];
    expect(plain, name).toBeGreaterThan(0);
    // (d) The highlighted series is about 1.6 times as thick as the others.
    expect(strong / plain, name).toBeGreaterThanOrEqual(1.5);
    expect(await line(tokens['data-3']), name).toBe(plain);
    const fills = (await paintedPaths(svg)).map(path => path.fill);
    if (tokens.accent !== tokens['data-1']) expect(fills, name).not.toContain(tokens.accent);
  }
});

test('look styles change the same chart without changing its form or values', async ({page}) => {
  await page.setViewportSize({width: 1366, height: 820});
  const deck = chartFixture('grouped_column-deck');
  await page.goto(deck);
  const frame = page.locator('.slide-frame').filter({has: page.locator('.data-chart')});
  await page.goto(deck + '#' + await frame.getAttribute('id'));
  const slide = frame.locator('.slide');
  const chart = slide.locator('.data-chart');
  const svg = chart.locator('svg');
  await expect(svg).toBeVisible();
  const original = JSON.parse(await chart.locator('.chart-data').textContent());
  const geometry = new Map();
  for (const look of looks) {
    for (const theme of ['light', 'dark']) {
      await page.evaluate(({look, theme}) => {
        document.documentElement.dataset.look = look;
        document.documentElement.dataset.theme = theme;
      }, {look: look.id, theme});
      const hex = look.designed[theme].ink;
      const accentMark = svg.locator(outlinedBy(hex)).first();
      await expect(accentMark).toBeVisible();
      expect(JSON.parse(await chart.locator('.chart-data').textContent())).toEqual(original);
      await expect(chart).toHaveAttribute('data-chart-form', 'grouped_column');
      for (const value of ['24 kg', '16.5 kg', '8 kg', '12 kg', '18 kg']) {
        await expect(svg.getByText(value, {exact: false}).first()).toBeVisible();
      }
      if (look.id === 'contrast') {
        await expect(svg.locator('pattern').first()).toBeAttached({timeout: 3000});
      }
      if (theme === 'light') {
        geometry.set(look.id, await accentMark.getAttribute('d'));
        await picture(slide, 'look-' + look.id);
      }
    }
  }
  expect(geometry.get('forest')).not.toEqual(geometry.get('navy'));
  // The highlight no longer shares one colour across series, so the key names
  // the series and the highlighted bars carry no extra series label.
  await expect(chart.locator('.chart-key-item')).toHaveText(['Set A', 'Set B']);
  await expect(svg.getByText('Set A', {exact: true})).toHaveCount(0);
  await page.evaluate(() => { document.documentElement.dataset.look = 'editorial'; });
  await expect(chart.locator('.chart-key-item')).toHaveCount(0);
  await expect(svg.getByText('Set A', {exact: false}).first()).toBeVisible();
});

// C5f: the fifth live run's charts in a Vietnamese piece (engine/src/test_pages.rs).
const liveVi = name => chartFixture('live-vi-' + name);
const svgTexts = svg => svg.locator('text').evaluateAll(nodes => nodes
  .filter(node => node.getBoundingClientRect().width > 0)
  .map(node => node.textContent));
const englishDecimal = /^-?\d+\.\d+$/;

async function readerPage(browser, url, width) {
  const reader = await browser.newPage({viewport: {width, height: 820}, hasTouch: width < 500});
  const errors = [];
  reader.on('pageerror', error => errors.push(error.message));
  await reader.goto(url);
  await expect(reader.locator('.data-chart svg').first()).toBeVisible();
  return {reader, errors};
}

async function labelOverlaps(chart) {
  return chart.evaluate(root => {
    const boxes = [...root.querySelectorAll('svg text')]
      .map(node => ({text: node.textContent, rect: node.getBoundingClientRect()}))
      .filter(({rect}) => rect.width && rect.height);
    const svg = root.querySelector('svg').getBoundingClientRect();
    const problems = [];
    for (const [i, a] of boxes.entries()) {
      if (a.rect.left < svg.left - 2 || a.rect.right > svg.right + 2) problems.push('outside: ' + a.text);
      for (const b of boxes.slice(i + 1)) {
        if (Math.min(a.rect.right, b.rect.right) - Math.max(a.rect.left, b.rect.left) > 2 &&
          Math.min(a.rect.bottom, b.rect.bottom) - Math.max(a.rect.top, b.rect.top) > 3) {
          problems.push('overlap: ' + a.text + ' / ' + b.text);
        }
      }
    }
    return problems;
  });
}

test('a Vietnamese piece writes axis numbers with a decimal comma on page and slide', async ({browser, page}) => {
  for (const form of ['line', 'before_and_after']) {
    for (const width of [1280, 375]) {
      const {reader, errors} = await readerPage(browser, liveVi(form), width);
      try {
        const svg = reader.locator('.data-chart svg').first();
        await expect.poll(() => svgTexts(svg), form + ' ' + width).toContain('4,5');
        expect((await svgTexts(svg)).filter(text => englishDecimal.test(text)), form + ' ' + width).toEqual([]);
        expect(errors).toEqual([]);
      } finally {
        await reader.close();
      }
    }
    const frame = await openSlide(page, liveVi(form + '-deck'));
    const svg = frame.locator('.data-chart svg').first();
    await expect.poll(() => svgTexts(svg), form + ' slide').toContain('4,5');
    expect((await svgTexts(svg)).filter(text => englishDecimal.test(text)), form + ' slide').toEqual([]);
    await picture(frame.locator('.slide'), 'live-vi-' + form + '-slide');
  }
  // The same deck read as English keeps today's ticks.
  const html = await fs.readFile(new URL(liveVi('line-deck')), 'utf8');
  const english = html.replace('<html lang="vi"', '<html lang="en"');
  expect(english).not.toBe(html);
  const file = test.info().outputPath('live-en-line-deck.html');
  await fs.writeFile(file, english);
  const frame = await openSlide(page, pathToFileURL(file).href);
  const svg = frame.locator('.data-chart svg').first();
  await expect.poll(() => svgTexts(svg)).toContain('4.5');
  expect(await svgTexts(svg)).not.toContain('4,5');
});

test('a Vietnamese ranked bar shows the grouped value text and draws by the number', async ({browser, page}) => {
  const {reader, errors} = await readerPage(browser, liveVi('ranked_bar'), 1280);
  try {
    const figure = reader.locator('[data-figure-type="chart"]');
    await expect(figure.locator('tbody td')).toHaveText([
      'Bạch Đằng', '41.200 lượt khách', 'Nguyễn Văn Linh', '33.500 lượt khách', 'Sơn Trà', '18.900 lượt khách']);
    await figure.getByRole('button', {name: /Bạch Đằng/}).hover();
    await expect(figure.locator('output').first()).toContainText('41.200 lượt khách');
    expect(errors).toEqual([]);
  } finally {
    await reader.close();
  }
  const frame = await openSlide(page, liveVi('ranked_bar-deck'));
  const svg = frame.locator('.data-chart svg').first();
  await expect(svg.getByText('41.200 lượt khách')).toBeVisible();
  // Bar lengths follow 41200 : 18900, not 41.2 : 18.9 read from the text.
  const widths = await svg.evaluate(node => [...node.querySelectorAll('path')]
    .filter(path => !['', 'none', 'transparent'].includes(path.getAttribute('fill') || '') && !path.closest('pattern, defs, clipPath'))
    .map(path => path.getBoundingClientRect().width).filter(width => width > 0));
  expect(widths.length).toBe(3);
  const ratio = Math.max(...widths) / Math.min(...widths);
  expect(ratio).toBeGreaterThan(41200 / 18900 - .1);
  expect(ratio).toBeLessThan(41200 / 18900 + .1);
  await picture(frame.locator('.slide'), 'live-vi-ranked_bar-slide');
});

// C5g: the highlighted longest bar has a bold value label; the room at the right
// of the bars must be measured with that weight, or the label is cut.
// The bold texts are the lines of the highlighted value label (one line, or
// number over unit on a narrow slide).
async function boldLabelProblems(chart, text, frame) {
  const box = await chart.locator('svg').first().evaluate(svg => {
    const bold = [...svg.querySelectorAll('text')].filter(node => node.getBoundingClientRect().width > 0 &&
      ['bold', '700'].includes(node.getAttribute('font-weight') || getComputedStyle(node).fontWeight));
    const rects = bold.map(node => node.getBoundingClientRect());
    const frame = svg.getBoundingClientRect();
    return {text: bold.map(node => node.textContent).join(' '), svgLeft: frame.left, svgRight: frame.right,
      left: Math.min(...rects.map(rect => rect.left)), right: Math.max(...rects.map(rect => rect.right))};
  });
  const slide = await frame.locator('.slide').boundingBox();
  const problems = [];
  if (box.text !== text) problems.push('bold text: ' + box.text);
  if (box.right > box.svgRight + .5) problems.push('past the chart right edge: ' + box.right + ' > ' + box.svgRight);
  if (box.left < box.svgLeft - .5) problems.push('past the chart left edge: ' + box.left);
  if (box.right > slide.x + slide.width + .5) problems.push('past the slide edge: ' + box.right);
  return problems;
}
// A resize redraws on the next frame, so the check waits for the settled picture.
const valueLabelInside = (chart, text, where, frame) =>
  expect.poll(() => boldLabelProblems(chart, text, frame), where).toEqual([]);

test('the bold value label of a highlighted longest bar is not cut on slide or page', async ({browser, page}) => {
  const frame = await openSlide(page, liveVi('ranked_bar-deck'));
  const chart = frame.locator('.data-chart');
  await valueLabelInside(chart, '41.200 lượt khách', 'slide', frame);
  await picture(frame.locator('.slide'), 'live-vi-ranked_bar-highlight-slide');
  for (const width of [1280, 768, 375, 320]) {
    await page.setViewportSize({width, height: 820});
    await valueLabelInside(chart, '41.200 lượt khách', 'deck ' + width, frame);
    await expect.poll(() => labelOverlaps(chart), 'deck ' + width).toEqual([]);
    expect(await page.evaluate(() => document.documentElement.scrollWidth), 'deck ' + width).toBeLessThanOrEqual(width);
    if (width <= 375) await picture(frame.locator('.slide'), 'live-vi-ranked_bar-highlight-deck-' + width);
  }
  // A reading page shows the values in the readout and table, not on the bars;
  // nothing it draws may pass the chart edge or scroll the page sideways.
  for (const width of [1280, 768, 375, 320]) {
    const {reader, errors} = await readerPage(browser, liveVi('ranked_bar'), width);
    try {
      const chart = reader.locator('.data-chart');
      expect(await labelOverlaps(chart), 'page ' + width).toEqual([]);
      expect(await reader.evaluate(() => document.documentElement.scrollWidth), 'page ' + width).toBeLessThanOrEqual(width);
      if (width === 1280 || width === 320) {
        await picture(reader.locator('[data-figure-type="chart"]'), 'live-vi-ranked_bar-highlight-page-' + width);
      }
      expect(errors).toEqual([]);
    } finally {
      await reader.close();
    }
  }
});

test('a long single before-and-after category stays readable on slide, page and phone', async ({browser, page}) => {
  const words = 'Thời gian chờ trung bình tại quầy'.split(' ');
  const expectReadable = async (chart, where) => {
    const texts = await svgTexts(chart.locator('svg').first());
    expect(texts.filter(text => text.includes('…')), where).toEqual([]);
    const joined = texts.join(' ');
    for (const word of words) expect(joined, where).toContain(word);
    expect(await labelOverlaps(chart), where).toEqual([]);
  };
  for (const width of [1280, 768, 375, 320]) {
    const {reader, errors} = await readerPage(browser, liveVi('before_and_after'), width);
    try {
      await expectReadable(reader.locator('.data-chart'), 'page ' + width);
      expect(await reader.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
      if (width === 1280 || width === 375) {
        await picture(reader.locator('[data-figure-type="chart"]'), 'live-vi-before_and_after-page-' + width);
      }
      expect(errors).toEqual([]);
    } finally {
      await reader.close();
    }
  }
  const frame = await openSlide(page, liveVi('before_and_after-deck'));
  await expectReadable(frame.locator('.data-chart'), 'slide');
});

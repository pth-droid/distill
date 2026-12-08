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

const accent = {light: '#205e5b', dark: '#94d8c9'};
const display = (mark, unit) => mark.text ?? mark.value + (unit === '%' || !unit ? unit : ' ' + unit);

async function paintedPoint(svg, fill) {
  await svg.scrollIntoViewIfNeeded();
  return svg.evaluate((node, fill) => {
    for (const mark of node.querySelectorAll('path[fill="' + fill + '"]')) {
      const box = mark.getBoundingClientRect();
      for (const y of [.5, .3, .7]) {
        for (const x of [.5, .3, .7, .15, .85]) {
          const point = {x: box.left + box.width * x, y: box.top + box.height * y};
          if (document.elementFromPoint(point.x, point.y) === mark) return point;
        }
      }
    }
    return null;
  }, fill);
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
          await expect(svg.locator(`path[fill="${accent[theme]}"]`).first()).toBeVisible();
          expect(await reader.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
          if (theme === 'light') await picture(figure, form + '-page-' + width);
          if (form === 'ranked_bar') {
            const row = chart.getByRole('button', {name: new RegExp(plan.chart.highlight)});
            await (mobile ? row.tap() : row.hover());
          } else {
            const point = await paintedPoint(svg, accent[theme]);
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
  await expect(svg.locator('path[fill="#205e5b"]')).toHaveCount(1);
  const initialWidth = await svg.getAttribute('width');

  await chart.getByRole('button', {name: /Nứt lần đầu/}).hover();
  await expect(chart.locator('output')).toHaveText(/Nứt lần đầu.*196°C/);
  await chart.getByRole('button', {name: /Mốc minh họa/}).hover();
  await expect(chart.locator('output')).toHaveText(/Mốc minh họa.*Minh họa/);
  await expect(chart.locator('output')).not.toContainText('73');

  await page.evaluate(() => { document.documentElement.dataset.theme = 'dark'; });
  await expect(svg.locator('path[fill="#94d8c9"]')).toHaveCount(1);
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
      await expect.poll(() => fills('path')).toEqual(expect.arrayContaining([rgb(tokens.accent), rgb(tokens['data-1'])]));
      await expect.poll(() => fills('text')).toEqual(expect.arrayContaining([rgb(tokens.ink)]));
    }
  }
  await page.locator('#notes-toggle').click();
  const notes = frame.locator('.notes');
  await expect(notes.getByRole('table')).toBeVisible();
  await expect(notes.locator('tbody tr')).toHaveCount(4);
  await expect(slide.getByRole('table')).toHaveCount(0);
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
      const hex = look.designed[theme].accent;
      const accentMark = svg.locator(`path[fill="${hex}"]`).first();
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
  await expect(chart.locator('.chart-key-item')).toHaveCount(2);
  await expect(svg.getByText('Set A', {exact: true})).toBeVisible({timeout: 3000});
  await expect(svg.getByText('Set B', {exact: true})).toBeVisible({timeout: 3000});
  await page.evaluate(() => { document.documentElement.dataset.look = 'editorial'; });
  await expect(chart.locator('.chart-key-item')).toHaveCount(0);
  await expect(svg.getByText('Set A', {exact: false}).first()).toBeVisible();
});

const {test, expect} = require('@playwright/test');
const fs = require('node:fs/promises');
const path = require('node:path');
const {pathToFileURL} = require('node:url');
const limits = require('../fixtures/chart-limits.json');
const {data_charts: {plans}} = require('../fixtures/spec-pages.json');
const {looks} = require('../../engine/src/look_details.json');

const url = name => pathToFileURL(path.resolve('.feasibility/chart-fixtures', name + '.html')).href;
const pictures = process.env.DISTILL_CHART_REVIEW_PICTURES;
// A filled mark with an ink outline. The CSS may write the ink short (#fff).
const outlinedBy = hex => [hex, hex.replace(/^#(.)\1(.)\2(.)\3$/i, '#$1$2$3')]
  .map(form => `path[stroke="${form}"]:not([fill="none"])`).join(', ');

async function picture(locator, name) {
  if (!pictures) return;
  await fs.mkdir(pictures, {recursive: true});
  await locator.screenshot({path: path.join(pictures, name + '.png'), animations: 'disabled'});
}

async function chartSlide(page, name) {
  await page.setViewportSize({width: 1366, height: 900});
  await page.goto(url(name));
  const frame = page.locator('.slide-frame').filter({has: page.locator('.data-chart')});
  await expect(frame).toHaveCount(1);
  await page.goto(url(name) + '#' + await frame.getAttribute('id'));
  await expect(frame).toHaveClass(/is-current/);
  await expect(frame.locator('.chart-svg svg').first()).toBeVisible();
  return frame;
}

function valuesFor(form) {
  const authored = limits.forms[form];
  return authored.values[0].flatMap((_, i) => [limits.categories[i], ...authored.values.map((values, j) => {
    const unit = authored.units[j] || authored.units[0];
    return values[i] + (unit === '%' ? '' : ' ') + unit;
  })]);
}

async function labelIssues(chart) {
  return chart.evaluate(root => {
    const violations = [];
    const elements = [...root.querySelectorAll('svg text')].map(node => {
      const rect = node.getBoundingClientRect();
      const svg = node.closest('svg').getBoundingClientRect();
      return {text: node.textContent, rect, svg, node};
    }).filter(({rect, node}) => rect.width && rect.height && getComputedStyle(node).visibility !== 'hidden');
    for (const {text, rect, svg} of elements) {
      if (rect.left < svg.left - 2 || rect.right > svg.right + 2 || rect.top < svg.top - 2 || rect.bottom > svg.bottom + 2) {
        violations.push('outside: ' + text);
      }
    }
    for (const [i, a] of elements.entries()) {
      const collision = elements.slice(i + 1).find(b =>
        Math.min(a.rect.right, b.rect.right) - Math.max(a.rect.left, b.rect.left) > 2 &&
        Math.min(a.rect.bottom, b.rect.bottom) - Math.max(a.rect.top, b.rect.top) > 3);
      if (collision) violations.push('overlap: ' + a.text + ' / ' + collision.text);
    }
    return violations;
  });
}

for (const form of Object.keys(limits.forms)) {
  test('limit ' + form + ' keeps text readable on page and slide', async ({page}) => {
    for (const width of [320, 375, 768, 1280]) {
      await page.setViewportSize({width, height: 900});
      await page.goto(url('limits-' + form));
      const figure = page.locator('[data-figure-type="chart"]');
      const chart = figure.locator('.data-chart');
      await expect(chart).toHaveAttribute('data-chart-form', form);
      await expect(chart.locator('svg').first()).toBeVisible();
      await expect(figure.locator('tbody td')).toHaveText(valuesFor(form));
      expect.soft(await page.evaluate(() => document.documentElement.scrollWidth), form + ' at ' + width)
        .toBeLessThanOrEqual(width);
      expect.soft(await labelIssues(chart), form + ' page labels at ' + width).toEqual([]);
      if (width === 320) await picture(figure, 'limits-' + form + '-page-320');
    }
    const frame = await chartSlide(page, 'limits-' + form + '-deck');
    const slide = frame.locator('.slide');
    const chart = slide.locator('.data-chart');
    expect(await slide.evaluate(node => [node.offsetWidth, node.offsetHeight])).toEqual([1280, 720]);
    expect(await chart.locator('svg text').evaluateAll(nodes =>
      nodes.every(node => parseFloat(getComputedStyle(node).fontSize) >= 18))).toBe(true);
    expect.soft(await labelIssues(chart), form + ' slide labels').toEqual([]);
    const compact = chart.locator('.chart-compact-table');
    if (await compact.count()) {
      const exact = valuesFor(form).filter((_, i) => i % (limits.forms[form].values.length + 1) !== 0);
      await expect(compact.locator('tbody td')).toHaveCount(exact.length);
      expect(await compact.locator('tbody td').evaluateAll(cells => cells.map(cell => cell.title))).toEqual(exact);
      expect(await compact.locator('tbody td').evaluateAll(cells =>
        cells.every(cell => parseFloat(getComputedStyle(cell).fontSize) >= 18))).toBe(true);
    } else {
      for (const display of valuesFor(form).filter((_, i) => i % 2 === 1)) {
        await expect(chart.locator('svg text').filter({hasText: display}).first()).toBeVisible();
      }
    }
    const plot = await chart.boundingBox();
    const footer = await slide.locator('.slide-foot').boundingBox();
    expect.soft(plot.y + plot.height, form + ' slide fits over the footer').toBeLessThanOrEqual(footer.y + 1);
    await picture(frame.locator('.slide-box'), 'limits-' + form + '-slide');
    await page.locator('#notes-toggle').click();
    await expect(frame.locator('.notes tbody td')).toHaveText(valuesFor(form));
  });
}

test('the chart thumbnail is ready before the generated read-only slide is opened', async ({page}) => {
  await page.setViewportSize({width: 1366, height: 900});
  await page.goto(url('chart-editor'));
  const chartSlide = page.locator('.slide-frame').filter({has: page.locator('.data-chart')});
  await expect(chartSlide).not.toHaveClass(/is-current/);
  const rail = page.getByRole('button', {name: /North leads Set A with 24 kg/});
  await expect(rail.locator('.rail-shot .data-chart svg path[stroke="#222b30"]:not([fill="none"]), .rail-shot .data-chart svg path[stroke="#e5eee9"]:not([fill="none"])').first())
    .toBeVisible({timeout: 4000});
  await rail.click();
  await expect(chartSlide).toHaveClass(/is-current/);
  await expect(chartSlide.locator('.data-chart svg')).toBeVisible();
  await expect(chartSlide.locator('[contenteditable]')).toHaveCount(0);
  await expect(page.getByRole('button', {name: 'Delete', exact: true})).toBeDisabled();
});

test('the app slide editor gives a fixture-generated chart an initial thumbnail', async ({page}) => {
  await page.setViewportSize({width: 1366, height: 950});
  await page.goto('/#new');
  await page.getByRole('button', {name: 'Lecture slides', exact: true}).click();
  await page.getByRole('button', {name: 'Transcript file', exact: true}).click();
  const text = [
    '1\n00:00:00,000 --> 00:00:09,000\nQuầy Bắc đạt 24 phần trăm.',
    '2\n00:00:10,000 --> 00:00:19,000\nQuầy Nam đạt 16,5 phần trăm.',
    '3\n00:00:20,000 --> 00:00:29,000\nQuầy Đông đạt 8 phần trăm.',
  ].join('\n\n');
  await page.locator('#source-file').setInputFiles({name: 'chart-rail.srt', mimeType: 'text/plain', buffer: Buffer.from(text)});
  await page.locator('#import-title').fill('Chart editor fixture');
  await page.getByText('Options for this page', {exact: true}).click();
  await page.locator('#new-language').selectOption('vi');
  await page.getByRole('button', {name: 'Create lecture slides'}).click();
  await expect(page.locator('#job-detail')).toContainText('Your lecture slides are ready.', {timeout: 20000});
  await page.getByRole('button', {name: 'Present lecture slides'}).click();
  await page.getByRole('button', {name: 'Edit slides'}).click();
  const editor = page.frameLocator('#reader-frame');
  const frame = editor.locator('.slide-frame').filter({has: editor.locator('.data-chart')});
  await expect(frame).not.toHaveClass(/is-current/);
  const rail = editor.getByRole('button', {name: /Quầy Bắc cao nhất/});
  // A filled mark, not a grid line (a straight line has no visible box).
  await expect(rail.locator('.rail-shot .data-chart svg path:not([fill="none"])').first()).toBeVisible();
  await rail.click();
  await expect(frame.locator('.data-chart svg')).toBeVisible();
  await expect(frame.locator('[contenteditable]')).toHaveCount(0);
  await expect(editor.getByRole('button', {name: 'Delete', exact: true})).toBeDisabled();
  await picture(editor.locator('body'), 'chart-editor-rail');
});

test('the phone copy draws its chart at a scaled fixed canvas', async ({page}) => {
  await page.setViewportSize({width: 844, height: 390});
  await page.goto(url('chart-phone'));
  const frame = page.locator('.slide-frame').filter({has: page.locator('.data-chart')});
  await page.goto(url('chart-phone') + '#' + await frame.getAttribute('id'));
  await expect(page.locator('html')).toHaveAttribute('data-mode', 'phone');
  await expect(frame.locator('.data-chart svg')).toBeVisible();
  await expect(frame.locator('svg text').filter({hasText: '16.5 kg'}).first()).toBeVisible();
  await expect(page.locator('.deck-nav')).toBeHidden();
  const bounds = await frame.locator('.slide-box').boundingBox();
  expect(bounds.width).toBeLessThanOrEqual(845);
  expect(bounds.height).toBeLessThanOrEqual(391);
});

// Read the chart's rendered geometry to put the browser pointer on each
// mark. The expected readout always comes from the authored fixture.
async function markPoints(chart, form) {
  return chart.locator('.chart-svg').evaluate((canvas, form) => {
    const chart = echarts.getInstanceByDom(canvas);
    const box = canvas.getBoundingClientRect();
    const points = [];
    chart.getModel().eachSeries(series => {
      const data = series.getData();
      for (let i = 0; i < data.count(); i++) {
        const datum = series.option.data[i];
        if (!datum?.readout) continue; // Waterfall also has an invisible base.
        const item = data.getItemGraphicEl(i);
        if (!item) throw new Error('No painted mark for ' + datum.readout);
        let x, y;
        if (form === 'pie') {
          const {cx, cy, r, startAngle, endAngle} = item.shape;
          const angle = (startAngle + endAngle) / 2;
          x = cx + Math.cos(angle) * r * .65;
          y = cy + Math.sin(angle) * r * .65;
        } else {
          const rect = item.getBoundingRect().clone();
          const transform = item.getComputedTransform();
          if (transform) rect.applyTransform(transform);
          x = rect.x + rect.width / 2;
          y = rect.y + rect.height / 2;
        }
        points.push({series: series.seriesIndex, index: i, x: box.left + x, y: box.top + y});
      }
    });
    return points;
  }, form);
}

const authoredText = (form, series, category) => {
  const input = limits.forms[form];
  const unit = input.units[series] ?? input.units[0];
  return input.values[series][category] + (unit === '%' ? '' : ' ') + unit;
};

for (const form of Object.keys(limits.forms)) {
  test('every ' + form + ' limit value is reachable with a mouse and on touch', async ({browser}) => {
    for (const touch of [false, true]) {
      const page = await browser.newPage({hasTouch: touch, viewport: {width: touch ? 320 : 1280, height: 900}});
      try {
        await page.goto(url('limits-' + form));
        const chart = page.locator('.data-chart');
        const readout = chart.locator('output');
        if (form === 'ranked_bar') {
          for (const [i, name] of limits.categories.entries()) {
            const control = chart.getByRole('button', {name: name + ' — ' + authoredText(form, 0, i), exact: true});
            await (touch ? control.tap() : control.hover());
            await expect(readout).toHaveText(name + ' — ' + authoredText(form, 0, i));
          }
          continue;
        }
        await chart.locator('.chart-svg svg').scrollIntoViewIfNeeded();
        const points = await markPoints(chart, form);
        const authored = limits.forms[form];
        expect(points).toHaveLength(authored.values[0].length * (form === 'scatter' ? 1 : authored.values.length));
        for (const point of points) {
          const category = form === 'share_bar' ? point.series : point.index;
          const series = form === 'waterfall' ? 0 : form === 'share_bar' ? point.index : point.series;
          await (touch ? page.touchscreen.tap(point.x, point.y) : page.mouse.move(point.x, point.y));
          await expect(readout).toContainText(limits.categories[category], {timeout: 1500});
          await expect(readout).toContainText(authoredText(form, series, category), {timeout: 1500});
          if (form === 'scatter') {
            for (const i of [1, 2]) await expect(readout).toContainText(authoredText(form, i, category));
          } else if (authored.values.length > 1) {
            await expect(readout).toContainText(limits.series[series]);
          }
        }
      } finally {
        await page.close();
      }
    }
  });
}

for (const form of Object.keys(plans)) {
  test('owner pictures capture ' + form + ' on the page and default slide', async ({page}) => {
    for (const [width, theme] of [[1280, 'light'], [375, 'light'], [375, 'dark']]) {
      await page.setViewportSize({width, height: 900});
      await page.goto(url(form));
      const figure = page.locator('[data-figure-type="chart"]');
      await page.evaluate(theme => { document.documentElement.dataset.theme = theme; }, theme);
      await expect(figure.locator('svg').first()).toBeVisible();
      // The highlighted mark keeps its colour and carries the ink outline.
      const ink = theme === 'dark' ? '#e5eee9' : '#222b30';
      await expect(figure.locator(`svg path[stroke="${ink}"]:not([fill="none"])`).first()).toBeVisible();
      await picture(figure, form + '-page-' + width + '-' + theme);
    }
    const frame = await chartSlide(page, form + '-deck');
    await page.evaluate(() => {
      document.documentElement.dataset.look = 'forest';
      document.documentElement.dataset.theme = 'light';
    });
    await expect(frame.locator('svg path[stroke="#222b30"]:not([fill="none"])').first()).toBeVisible();
    await picture(frame.locator('.slide-box'), form + '-slide-default');
  });
}

test('owner pictures capture grouped columns under all looks in both themes', async ({page}) => {
  const frame = await chartSlide(page, 'grouped_column-deck');
  for (const look of looks) {
    for (const theme of ['light', 'dark']) {
      await page.evaluate(({id, theme}) => {
        document.documentElement.dataset.look = id;
        document.documentElement.dataset.theme = theme;
      }, {id: look.id, theme});
      await expect(frame.locator('svg').locator(outlinedBy(look.designed[theme].ink)).first()).toBeVisible();
      await picture(frame.locator('.slide-box'), 'grouped-column-' + look.id + '-' + theme);
    }
  }
});

// The accent is the same as, or near, a series colour in these looks, so the
// highlight must show by outline and weight, never by a changed colour.
test('owner pictures capture the highlight of every form where the accent is near a series colour', async ({page}) => {
  for (const form of Object.keys(plans)) {
    const frame = await chartSlide(page, form + '-deck');
    for (const [id, theme] of [['maroon', 'light'], ['workshop', 'light'], ['navy', 'dark']]) {
      await page.evaluate(({id, theme}) => {
        document.documentElement.dataset.look = id;
        document.documentElement.dataset.theme = theme;
      }, {id, theme});
      const tokens = looks.find(look => look.id === id).designed[theme];
      await expect(frame.locator('svg').locator(outlinedBy(tokens.ink)).first(), form + ' ' + id + ' ' + theme)
        .toBeVisible();
      expect.soft(await labelIssues(frame.locator('.data-chart')), form + ' ' + id + ' ' + theme + ' labels').toEqual([]);
      await picture(frame.locator('.slide-box'), 'highlight-' + form + '-' + id + '-' + theme);
    }
  }
});

test('reader print keeps the chart light and prints a collapsed table', async ({page}) => {
  await page.goto(url('ranked_bar'));
  const figure = page.locator('[data-figure-type="chart"]');
  await page.evaluate(() => { document.documentElement.dataset.theme = 'dark'; });
  await expect(figure.locator('.data-chart svg path[fill="#14a08e"][stroke="#e5eee9"]')).toBeVisible();
  await figure.locator('.chart-numbers summary').click();
  await expect(figure.getByRole('table')).toBeHidden();
  await page.emulateMedia({media: 'print'});
  await expect(figure.locator('.data-chart svg path[fill="#00897b"][stroke="#222b30"]')).toBeVisible();
  await expect(figure.getByRole('table')).toBeVisible();
  await expect(figure.locator('tbody td')).toHaveText(['North', '24 kg', 'South', '16.5 kg', 'East', '8 kg']);
});

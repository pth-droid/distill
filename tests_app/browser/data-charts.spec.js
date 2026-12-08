const {test, expect} = require('@playwright/test');
const path = require('node:path');
const {pathToFileURL} = require('node:url');

const fixture = name => pathToFileURL(path.resolve('.feasibility/figure-fixtures', name + '.html')).href;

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

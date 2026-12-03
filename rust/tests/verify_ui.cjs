const { chromium } = require('@playwright/test');
(async () => {
  const browser = await chromium.launch({headless:true});
  try {
    const page = await browser.newPage({viewport:{width:390,height:844}});
    await page.goto(process.argv[2]);
    await page.getByRole('button', {name:/Bài học/}).click();
    await page.frameLocator('iframe').getByRole('heading', {name:'Trang kiểm thử'}).waitFor();
    const download = page.waitForEvent('download');
    await page.getByRole('link', {name:'Tải HTML'}).click();
    if (!(await download).suggestedFilename().endsWith('.html')) throw Error('Export is not HTML');
    await page.getByRole('button', {name:'Quay lại thư viện'}).click();
    await page.getByLabel('Tìm trong thư viện').fill('English');
    await page.getByRole('button', {name:/English/}).waitFor();
    if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth)) throw Error('Horizontal overflow');
  } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });

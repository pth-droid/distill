const {defineConfig} = require('@playwright/test');
// The browser suite runs against the Rust engine; tests_app/browser-server.js builds and starts it.
// DISTILL_TEST_PORT moves the isolated test server when 8766 is already in use.
const port = process.env.DISTILL_TEST_PORT || '8766';
module.exports = defineConfig({
  testDir: './tests_app/browser',
  timeout: 45000,
  fullyParallel: false,
  workers: 1,
  reporter: [['list'], ['html', {open: 'never'}]],
  use: {baseURL: `http://127.0.0.1:${port}`, headless: true, trace: 'retain-on-failure'},
  webServer: {
    command: 'node tests_app/browser-server.js',
    url: `http://127.0.0.1:${port}/api/health`,
    reuseExistingServer: false,
    // The first run compiles the engine with the test-fixtures feature.
    timeout: 900000,
  },
});

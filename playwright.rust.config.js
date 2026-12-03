const {defineConfig} = require('@playwright/test');
const base = require('./playwright.config.js');
// The same browser suite against the Rust engine (tests_app/rust_browser_server.py).
// DISTILL_TEST_PORT moves the isolated test server when 8766 is already in use.
const port = process.env.DISTILL_TEST_PORT || '8766';
module.exports = defineConfig({
  ...base,
  webServer: {
    command: '.venv\\Scripts\\python.exe -m tests_app.rust_browser_server',
    url: `http://127.0.0.1:${port}/api/health`,
    reuseExistingServer: false,
    // The first run compiles the engine with the test-fixtures feature.
    timeout: 900000,
  },
});

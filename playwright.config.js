const { defineConfig, devices } = require('@playwright/test');

module.exports = defineConfig({
  testDir: './tests/browser',
  timeout: 30_000,
  expect: { timeout: 10_000 },
  fullyParallel: false,
  workers: 1,
  reporter: [['list']],
  use: {
    baseURL: 'http://127.0.0.1:18766',
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  projects: [
    { name: 'desktop', use: { ...devices['Desktop Chrome'], viewport: { width: 1280, height: 800 } } },
    { name: 'mobile', use: { ...devices['iPhone 13'] } },
  ],
  webServer: {
    command: 'rm -f /tmp/crate-browser-test.db /tmp/crate-browser-test.db-wal /tmp/crate-browser-test.db-shm && CRATE_DB=/tmp/crate-browser-test.db CRATE_PORT=18766 CRATE_NO_BROWSER=1 cargo run --quiet',
    url: 'http://127.0.0.1:18766/api/me',
    reuseExistingServer: false,
    timeout: 120_000,
  },
});

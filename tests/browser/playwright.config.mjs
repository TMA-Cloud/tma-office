import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testMatch: '*.spec.mjs',
  // The first page of each browser compiles the whole editor.
  timeout: 120_000,
  expect: { timeout: 30_000 },
  // Each page draws on the processor here, so more at once only slow each other down.
  workers: process.env.CI ? 2 : 3,
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  reporter: [['list']],
  use: { screenshot: 'only-on-failure', trace: 'retain-on-failure' },
  projects: [
    { name: 'chromium', use: devices['Desktop Chrome'] },
    // Without a window Firefox has no WebGL on Linux, so it needs a screen: `xvfb-run -a npm test`.
    { name: 'firefox', use: { ...devices['Desktop Firefox'], headless: false } },
    { name: 'webkit', use: devices['Desktop Safari'] },
    { name: 'android', use: devices['Pixel 7'], grep: /@phone/ },
    { name: 'iphone', use: devices['iPhone 15'], grep: /@phone/ },
  ],
});

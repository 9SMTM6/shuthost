/// <reference types="node" />

import {
    defineConfig,
    devices,
    type PlaywrightTestConfig,
} from '@playwright/test';

export const baseConfig = {
    // Playwright will resolve these paths relative to the config file.
    globalSetup: './tests/global-setup.ts',
    globalTeardown: './tests/global-teardown.ts',
    testDir: './tests',
    outputDir: '../target/playwright-test-results/',
    timeout: 30000,
    expect: {
        timeout: 5000,
        toHaveScreenshot: {
            // Note: A value of 0.03 was too lenient and passed a significant change, but if I specify 0.01 then playwright fails on macos. If someone raises an issue we can investigate further.
            maxDiffPixelRatio: process.env['PIXELPEEP'] === '1' ? 0 : 0.01,
            // have nice hi-res screenshots that can double as images in Docs.
            scale: 'device',
            // Strip the platform from the file name,
            // so that we don't need to execute on every platform after changes.
            //
            // This might cause issues, if so we'll have to revert.
            pathTemplate:
                '{snapshotDir}/{testFileName}-snapshots/{arg}-{projectName}{ext}',
            // Default:
            // pathTemplate: "{snapshotDir}/{testFileName}-snapshots/{arg}-{projectName}-{platform}{ext}",
        },
    },
    fullyParallel: true,
    // 'github' for GitHub Actions CI to generate annotations
    // default 'list' when running locally
    // HTML report to have easy access to the traces
    reporter: [[process.env['CI'] ? 'github' : 'list'], ['html']],
    use: {
        // baseURL is intentionally left generic; tests construct full URLs
        // themselves via helper functions so they can target the correct
        // port assigned in globalSetup.
        baseURL: 'http://127.0.0.1',
        trace: 'on',
        ignoreHTTPSErrors: true,
        // --ignore-certificate-errors is needed in addition to ignoreHTTPSErrors because
        // Playwright's flag only covers page navigations. Chromium's internal service worker
        // script fetch bypasses that flag and rejects self-signed certs at the browser level.
        launchOptions: { args: ['--ignore-certificate-errors'] },
        // Explicitly use Playwright's Chromium browser so projects don't try to use a system Chrome
        browserName: 'chromium',
        channel: 'chromium',
    },
    projects: [
        {
            name: 'Desktop Dark',
            testMatch: [
                'accessibility-scan.spec.ts',
                'functional.spec.ts',
                'pwa-installability.spec.ts',
                'aria-snapshots.spec.ts',
                'visual-regression.spec.ts',
                'demo.spec.ts',
            ],
            use: { ...devices['Desktop Chrome HiDPI'], colorScheme: 'dark' },
        },
        {
            name: 'Desktop Light',
            testMatch: [
                'accessibility-scan.spec.ts',
                'visual-regression.spec.ts',
            ],
            use: { ...devices['Desktop Chrome HiDPI'], colorScheme: 'light' },
        },
        {
            name: 'Mobile Dark',
            testMatch: [
                'accessibility-scan.spec.ts',
                'mobile-navigation.spec.ts',
                'visual-regression.spec.ts',
            ],
            use: { ...devices['Pixel 7'], colorScheme: 'dark' },
        },
        {
            name: 'Mobile Light',
            testMatch: [
                'accessibility-scan.spec.ts',
                'mobile-navigation.spec.ts',
                'visual-regression.spec.ts',
            ],
            use: { ...devices['Pixel 7'], colorScheme: 'light' },
        },
        {
            name: 'Mobile Landscape',
            testMatch: [
                'accessibility-scan.spec.ts',
                'visual-regression.spec.ts',
            ],
            use: { ...devices['Pixel 7 landscape'], colorScheme: 'dark' },
        },
    ],
} as const satisfies PlaywrightTestConfig;

export default defineConfig(baseConfig);

import { expect, test } from '@playwright/test';
import { DEMO_SUBPATH } from './backend-utils';
import {
    expand_and_sanitize_host_install,
    getBaseUrl,
    sanitizeEnvironmentDependents,
    sanitizeVersion,
} from './test-utils';

test.describe('main page(s)', () => {
    const cfg = 'hosts-and-clients'; // key, not path
    const base = getBaseUrl(cfg);
    test('hosts', async ({ page }) => {
        await page.goto(`${base}/hosts`);
        await page.waitForLoadState('networkidle');
        await page.waitForSelector('#host-table-body', { state: 'attached' });
        await sanitizeVersion(page);
        await expect(page.locator('body')).toHaveScreenshot(`at_hosts.png`);
    });

    test('host detail page', async ({ page }) => {
        await page.goto(`${base}/hosts/archive`);
        await page.waitForLoadState('networkidle');
        await page.waitForSelector(
            'section[aria-labelledby="host-info-title"]',
            {
                state: 'visible',
            },
        );
        await sanitizeEnvironmentDependents(page);
        await sanitizeVersion(page);
        await expect(page.locator('#main-content')).toHaveScreenshot(
            `at_host_detail.png`,
        );
    });

    test('expanded host install', async ({ page }) => {
        await page.goto(`${base}/hosts`);
        await expand_and_sanitize_host_install(page, cfg);
        await page.waitForLoadState('networkidle');
        await expect(
            page.locator('section[aria-labelledby="host-install-title"]'),
        ).toHaveScreenshot(`at_hosts_expanded_install.png`);
    });

    test('clients', async ({ page }) => {
        await page.goto(`${base}/clients`);
        await page.waitForLoadState('networkidle');
        await page.waitForSelector('#client-table-body', { state: 'attached' });
        await sanitizeVersion(page);
        await expect(page.locator('body')).toHaveScreenshot(`at_clients.png`);
    });

    test('platform support', async ({ page }) => {
        await page.goto(`${base}/docs`);
        await page.waitForLoadState('networkidle');
        await page.waitForSelector('#platform-support-title', {
            state: 'visible',
        });
        await expect(
            page.locator('section[aria-labelledby="platform-support-title"]'),
        ).toHaveScreenshot(`platform_support.png`);
    });

    test('javascript error display', async ({ page }) => {
        await page.goto(`${base}/`);
        await page.waitForLoadState('networkidle');
        await page.evaluate(() => {
            setTimeout(() => {
                throw new Error('Test JavaScript error for visual regression');
            }, 0);
        });
        await page.waitForSelector('#js-error', { state: 'visible' });
        await expect(page.locator('#js-error')).toBeVisible();
        await expect(page.locator('#js-error')).toHaveScreenshot(
            'js_error_display.png',
        );
    });

    test('platform support table header', async ({ page }) => {
        await page.goto(`${base}/docs`);
        await page.waitForLoadState('networkidle');
        await page.waitForSelector('#platform-support-table-header', {
            state: 'visible',
        });
        await expect(
            page.locator('#platform-support-table-header'),
        ).toHaveScreenshot(`platform_support_table_header.png`);
    });

    test('GPL2 license display', async ({ page }) => {
        await page.goto(`${base}/about`);
        await page.waitForLoadState('networkidle');
        const licenseSection = page
            .locator('#license-GPL-2\\.0-only')
            .locator('..');
        await expect(licenseSection).toBeVisible();
        await expect(licenseSection).toHaveScreenshot(
            `gpl2_license_display.png`,
        );
    });
});

test.describe('token login', () => {
    const base = getBaseUrl('auth-token', true);

    test('login page', async ({ page }) => {
        await page.goto(`${base}/login`);
        await page.waitForLoadState('networkidle');
        await sanitizeVersion(page);
        await expect(page.locator('body')).toHaveScreenshot(
            `login_token_auth.png`,
        );
    });

    test('login page - session expired', async ({ page }) => {
        await page.goto(`${base}/login?error=session_expired`);
        await page.waitForSelector('.alert-warning', { state: 'visible' });
        await page.waitForLoadState('networkidle');
        await sanitizeVersion(page);
        await expect(page.locator('#main-content')).toHaveScreenshot(
            `login_token_session_expired.png`,
        );
    });

    test('noscript warning when JS disabled', async ({ browser }) => {
        const context = await browser.newContext({ javaScriptEnabled: false });
        const page = await context.newPage();
        await page.goto(`${base}/login`);
        await page.waitForLoadState('networkidle');
        await expect(page.locator('#noscript-warning')).toBeVisible();
        await expect(page.locator('#noscript-warning')).toHaveScreenshot(
            'noscript_warning.png',
        );
        await context.close();
    });
});

test.describe('OIDC login', () => {
    const base = getBaseUrl('auth-oidc', true);

    test('login page', async ({ page }) => {
        await page.goto(`${base}/login`);
        await page.waitForLoadState('networkidle');
        await sanitizeVersion(page);
        await expect(page.locator('body')).toHaveScreenshot(
            `login_oidc_auth.png`,
        );
    });

    test('login page - session expired', async ({ page }) => {
        await page.goto(`${base}/login?error=session_expired`);
        await page.waitForSelector('.alert-warning', { state: 'visible' });
        await page.waitForLoadState('networkidle');
        // we need to sanitize version here because otherwise the potential layout shifts leads to a snapshot size difference
        await sanitizeVersion(page);
        await expect(page.locator('#main-content')).toHaveScreenshot(
            `login_oidc_session_expired.png`,
        );
    });
});

test.describe('demo mode', () => {
    // The demo coordinator serves only under its mount.
    const base = `${getBaseUrl('demo')}${DEMO_SUBPATH}`;
    test('main page', async ({ page }) => {
        await page.goto(`${base}/`);
        await page.waitForLoadState('networkidle');
        // demo page rendering varies slightly; sanitize and allow fuzz
        await sanitizeEnvironmentDependents(page);
        await sanitizeVersion(page);
        await expect(page.locator('body')).toHaveScreenshot(
            'demo_main_page.png',
            {
                maxDiffPixelRatio: 0.1,
            },
        );
    });
});

test.describe('host hooks config', () => {
    test('host detail page with startup/shutdown hooks', async ({ page }) => {
        const base = getBaseUrl('hooks-hosts');
        await page.goto(`${base}/hosts/archive`);
        await page.waitForLoadState('networkidle');
        await page.waitForSelector(
            'section[aria-labelledby="host-info-title"]',
            {
                state: 'visible',
            },
        );
        await page.waitForSelector('text=Before startup', { state: 'visible' });
        await page.waitForSelector('text=After shutdown', { state: 'visible' });
        const hooksSection = page.locator('dt:has-text("Hooks") + dd');
        await expect(hooksSection).toHaveScreenshot('host_detail_hooks.png');
    });
});

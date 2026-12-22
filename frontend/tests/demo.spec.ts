import { expect, test } from '@playwright/test';
import { DEMO_SUBPATH } from './backend-utils';
import { getBaseUrl } from './test-utils';

/**
 * Demo mode, served by `coordinator demo-service` mounted under {@link DEMO_SUBPATH}.
 *
 * Two halves have to agree, and this file covers both:
 *
 *  - the client. Router 2.0 treats a leading-`/` string as a full document path
 *    and never prepends the router `base` to it — 1.x's `<A>` and path-setter
 *    `navigate()` did. So every in-app link and navigation must spell the mount
 *    itself (see `src/helpers/routes.ts`).
 *  - the server. The demo serves *only* under that mount (see
 *    `coordinator/src/demo.rs`), so assets, `/api/*` and the service worker
 *    resolve there instead of falling through to the SPA shell.
 *
 * The live GitHub Pages suite covers neither: it runs against a *released*
 * binary, not this branch's build, and never clicks a link.
 */

const origin = getBaseUrl('demo');
const base = `${origin}${DEMO_SUBPATH}`;

/** Same-origin hrefs that escape the mount, i.e. would hard-navigate out of the app. */
const findMountEscapes = (hrefs: (string | null)[], pageUrl: string) =>
    hrefs.filter((href) => {
        if (!href || href.startsWith('#')) return false;
        const absolute = new URL(href, pageUrl);
        return (
            absolute.origin === new URL(pageUrl).origin &&
            !absolute.pathname.startsWith(DEMO_SUBPATH)
        );
    });

test('the bare origin lands the browser on the mount', async ({ page }) => {
    // Someone typing the server's address does not know the prefix.
    await page.goto(`${origin}/`);
    await page.waitForSelector('#host-table-body');
    await expect(page).toHaveURL(`${base}/hosts`);
});

test('every in-app link carries the mount', async ({ page }) => {
    await page.goto(`${base}/hosts`);
    await page.waitForSelector('#host-table-body');
    // Demo mode must still be detected with a non-empty mount.
    await expect(page.locator('#demo-mode-disclaimer')).toBeVisible();

    const hrefs = await page
        .locator('a[href]')
        .evaluateAll((els) => els.map((el) => el.getAttribute('href')));
    expect(findMountEscapes(hrefs, page.url())).toEqual([]);

    // Spot-check the spelled forms rather than only the invariant.
    await expect(
        page.locator('footer a', { hasText: 'About & Licenses' }),
    ).toHaveAttribute('href', `${DEMO_SUBPATH}/about`);
    await expect(page.locator('#host-table-body a').first()).toHaveAttribute(
        'href',
        `${DEMO_SUBPATH}/hosts/archive`,
    );
});

test('tab navigation stays under the mount and is client-side', async ({
    page,
}) => {
    await page.goto(`${base}/hosts`);
    await page.waitForSelector('#host-table-body');
    // A marker on the window object survives client-side navigation but is
    // wiped by a document load, so it distinguishes the two.
    await page.evaluate(() => {
        (window as unknown as { __softNavMarker?: string }).__softNavMarker =
            'alive';
    });

    await page.getByRole('tab', { name: 'Clients' }).click();
    await expect(page).toHaveURL(`${base}/clients`);
    await expect(
        page.locator('#client-table-body, #client-card-list').first(),
    ).toBeAttached();
    expect(
        await page.evaluate(
            () =>
                (window as unknown as { __softNavMarker?: string })
                    .__softNavMarker,
        ),
    ).toBe('alive');
});

test('landing on the mount root redirects to the hosts tab', async ({
    page,
}) => {
    await page.goto(`${base}/`);
    await page.waitForSelector('#host-table-body');
    await expect(page).toHaveURL(`${base}/hosts`);
});

test('host detail deep link and back navigation work under the mount', async ({
    page,
}) => {
    // Deep link: the document arrives on a parameterised route.
    await page.goto(`${base}/hosts/archive`);
    await expect(page.locator('#host-leases-title')).toBeVisible();
    await expect(
        page.getByRole('heading', { name: 'archive', exact: true }),
    ).toBeVisible();

    // Click through the list, then traverse back: `useParams` must survive
    // both, and the return must land on the list rather than outside the mount.
    await page.goto(`${base}/hosts`);
    await page.waitForSelector('#host-table-body');
    await page.locator('#host-table-body a').first().click();
    await expect(page).toHaveURL(`${base}/hosts/archive`);
    await expect(page.locator('#host-leases-title')).toBeVisible();

    await page.goBack();
    await expect(page).toHaveURL(`${base}/hosts`);
    await page.waitForSelector('#host-table-body');
});

test('lease take/release on the host detail page works in demo mode', async ({
    page,
}) => {
    // The detail page's lease buttons must route through the demo backend like
    // the hosts list does; before that they POSTed to /api/lease/..., which the
    // demo service does not serve, so the click 404ed and nothing changed.
    const leaseRequests: string[] = [];
    page.on('request', (req) => {
        if (req.url().includes('/api/lease')) leaseRequests.push(req.url());
    });

    await page.goto(`${base}/hosts/archive`);
    await expect(page.locator('#host-leases-title')).toBeVisible();

    await page
        .getByRole('button', { name: 'Take web interface lease' })
        .click();
    await expect(
        page.locator('tr[data-has-lease="true"]', { hasText: 'Web Interface' }),
    ).toBeVisible();
    await expect(
        page.getByRole('button', { name: 'Release web interface lease' }),
    ).toBeEnabled();

    await page
        .getByRole('button', { name: 'Release web interface lease' })
        .click();
    await expect(
        page.locator('tr[data-has-lease="false"]', {
            hasText: 'Web Interface',
        }),
    ).toBeVisible();

    // Demo mode never talks to the real API for leases; the click must be
    // handled entirely by the in-memory demo backend.
    expect(leaseRequests).toEqual([]);
});

test('assets resolve under the mount', async ({ page }) => {
    await page.goto(`${base}/hosts`);
    await page.waitForSelector('#host-table-body');

    // The header logo is a hashed asset. Before the coordinator mounted the app,
    // `/demo-subpath/favicon.<hash>.svg` fell through to the SPA shell — a 200
    // `text/html` that an `<img>` cannot render, so the logo silently vanished.
    const logo = page.locator('header img').first();
    await expect(logo).toHaveAttribute(
        'src',
        new RegExp(`^${DEMO_SUBPATH}/favicon\\.`),
    );
    expect(
        await logo.evaluate((el) => (el as HTMLImageElement).naturalWidth),
        'the logo must decode as an image, not the HTML shell',
    ).toBeGreaterThan(0);

    // Same for the service worker, which registered with an unsupported MIME
    // type and failed.
    const sw = await page.request.get(`${base}/sw.js`);
    expect(sw.status()).toBe(200);
    expect(sw.headers()['content-type']).toContain('javascript');
});

test('the `/api/*` data island loads under the mount', async ({ page }) => {
    await page.goto(`${base}/about`);
    await page.waitForSelector('#dependencies-title');

    // About fetches `${demoSubpath}/api/dependency-data.json`. Against an
    // unmounted server that returned the shell, so the page reported
    // "Failed to load dependencies: Unexpected token '<'" instead of the table.
    await expect(page.getByText('Failed to load dependencies')).toHaveCount(0);
    await expect(page.locator('tbody tr').first()).toBeVisible();
});

test('in-page hash links keep native behavior under the mount', async ({
    page,
}) => {
    await page.goto(`${base}/hosts`);
    await page.waitForSelector('#host-table-body');
    // The skip link is a bare fragment: the router resolves it against the
    // current page and settles on the mount-prefixed pathname plus the fragment,
    // scrolling to the target rather than loading a document.
    // `dispatchEvent` because the `sr-only` link sits under the demo banner,
    // which intercepts a real pointer click.
    await page.locator('a[href="#main-content"]').dispatchEvent('click');
    await expect(page).toHaveURL(`${base}/hosts#main-content`);
    await page.waitForSelector('#host-table-body');
});

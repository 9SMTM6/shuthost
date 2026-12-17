import { createMemo, Loading, Show } from 'solid-js';
import { authStatus } from '../helpers/apis/authState';
import { buildData } from '../helpers/dataIslands';
import { demoSubpath, isDemoMode } from '../helpers/demo';
import { sub } from '../helpers/routes';
import { apiFetch, safeExternalUrl } from '../helpers/utils';
import type { AnyComponent } from '../helpers/utils/solid';

type LatestRelease = { tag_name: string; url: string };

export const Footer = (() => {
    const latest = createMemo(async () => {
        // re-run the fetch when the auth state changes
        authStatus();
        if (isDemoMode) return null; // Skip in demo mode

        try {
            const res = await apiFetch(`${demoSubpath}/api/update`, {
                checkAndRedirectUnauthorized: false,
            });
            // with !checkAndRedirectUnauthorized apiFetch ignores 401 errors
            if (res.status === 401) return null;
            return (await res.json()) as LatestRelease;
        } catch {
            return null;
        }
    });

    return (
        <footer
            class="bg-white dark:bg-[#1e1e1e] shadow-md py-2 px-4 text-center text-[#616161] dark:text-[#a0a0a0] text-xs mt-auto"
            role="contentinfo"
        >
            <a
                href={safeExternalUrl(buildData.repository)}
                rel="external"
                class="link"
            >
                <span class="whitespace-nowrap">ShutHost Coordinator</span>
                <wbr />
                <span class="whitespace-nowrap"> v{buildData.version}</span>
            </a>
            {/* Pending renders nothing, matching the 1.x resource's initial
                undefined value — the prerendered shell stays link-free. */}
            <Loading>
                <Show when={latest()}>
                    {(release) => (
                        <>
                            <span aria-hidden="true"> · </span>
                            <a
                                href={safeExternalUrl(release().url)}
                                rel="external"
                                class="link"
                            >
                                ↑ {release().tag_name}
                            </a>
                        </>
                    )}
                </Show>
            </Loading>
            <span aria-hidden="true"> | </span>
            <wbr />
            <a href={sub('/about')} class="link font-medium whitespace-nowrap">
                About &amp; Licenses
            </a>
        </footer>
    );
}) satisfies AnyComponent;

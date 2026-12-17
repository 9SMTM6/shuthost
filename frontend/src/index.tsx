/// <reference types="vite/client" />

import './styles.tailwind.css';
import { render } from '@solidjs/web';
import { createSignal, Show } from 'solid-js';
import {
    backForwardCacheHandling,
    registerGlobalErrorHandlers,
} from './helpers/lifetimeManagement/globalHooks';
import {
    onUpdateAvailable,
    registerServiceWorker,
} from './helpers/lifetimeManagement/serviceWorker';
import { Router } from './router';

const [updateAvailable, setUpdateAvailable] = createSignal(false);

const appMount = document.getElementById('app');

if (!appMount) {
    throw new Error('No #app element found');
}

appMount.replaceChildren();
render(
    () => (
        <>
            <Router />
            <Show when={updateAvailable()}>
                <div class="fixed bottom-4 right-4 z-50 flex items-center gap-3 rounded-lg border-l-4 border-[#64b5f6] bg-[#d8f3ff] px-4 py-3 text-[#005fb8] shadow-lg dark:border-[#0078d4] dark:bg-[rgba(0,120,212,0.10)] dark:text-[#4fc3f7]">
                    <span class="text-sm">A new version is available.</span>
                    <button
                        type="button"
                        class="rounded bg-[#005fb8] px-2 py-1 text-xs font-semibold text-white hover:bg-[#004e9a] dark:bg-[#0078d4] dark:hover:bg-[#006cbd]"
                        onClick={() => location.reload()}
                    >
                        Refresh
                    </button>
                </div>
            </Show>
        </>
    ),
    appMount,
);

registerServiceWorker();
onUpdateAvailable(() => setUpdateAvailable(true));

registerGlobalErrorHandlers();
backForwardCacheHandling();

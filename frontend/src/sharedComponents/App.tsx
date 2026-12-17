import { Title } from '@solidjs/meta';
import { useNavigate } from '@solidjs/router';
import type { ParentProps } from 'solid-js';
import { createEffect, onSettled, Show } from 'solid-js';
import { authStatus } from '../helpers/apis/authState';
import { serverData } from '../helpers/dataIslands';
import { initDemoMode, isDemoMode } from '../helpers/demo';
import { connectWebSocket } from '../helpers/lifetimeManagement/websocket';
import { sub } from '../helpers/routes';
import type { AnyComponent } from '../helpers/utils/solid';
import { AuthWarningPanel } from './AuthWarningPanel';
import { Footer } from './Footer';
import { Header } from './Header';
import { JsErrorBox } from './JsErrorBox';

export const AppLayout = ((props: ParentProps) => {
    const navigate = useNavigate();
    // Split effect: the compute phase tracks `authStatus`, the apply phase
    // performs the navigation. Solid 2 forbids writes inside a tracked scope.
    createEffect(
        () => authStatus(),
        (status) => {
            if (status === 'unauthenticated') {
                navigate(sub('/login'), { replace: true });
            }
        },
    );
    // `onSettled` replaces 1.x `onMount`: it runs once after the first render
    // settles and its return value is taken as cleanup, so the body must not
    // hand back a promise.
    onSettled(() => {
        if (isDemoMode) {
            initDemoMode();
            return;
        }
        connectWebSocket();
    });

    return (
        <>
            <Title>ShutHost Coordinator</Title>
            <Header />
            <main
                id="main-content"
                class="main px-4 sm:px-6 lg:px-8 max-w-7xl mx-auto w-full"
                tabindex="-1"
            >
                <section class="py-4 sm:py-6">
                    <JsErrorBox />
                    {/* Auth security warning */}
                    <Show when={serverData.authWarning}>
                        <AuthWarningPanel />
                    </Show>
                    {props.children}
                </section>
            </main>
            <Footer />
        </>
    );
}) satisfies AnyComponent;

import { createRouter, useNavigate } from '@solidjs/router';
import { demoSubpath } from './helpers/demo';
import { sub } from './helpers/routes';
import type { AnyComponent } from './helpers/utils/solid';
import { AboutPage } from './pages/About';
import { ArchitecturePage } from './pages/Architecture';
import { ClientsPage } from './pages/Clients';
import { HostDetailPage } from './pages/HostDetail';
import { HostsPage } from './pages/Hosts';
import { LoginPage } from './pages/Login';
import { NotFoundPage } from './pages/NotFound';
import { SavingsCalculatorPage } from './pages/SavingsCalculator';

/**
 * Landing on `/` sends you to the hosts list.
 *
 * Router 2.0 dropped `<Navigate>`; the documented replacement is calling
 * `useNavigate()` from the route component. `replace` keeps the redirect out
 * of the history stack, so back leaves the app as it did before.
 */
const RootRedirect = (() => {
    const navigate = useNavigate();
    navigate(sub('/hosts'), { replace: true });
    return null;
}) satisfies AnyComponent;

/**
 * The app's route tree.
 *
 * Routes are config objects rather than JSX, which makes the tree the single
 * source of truth for matching. No link-preload strategy is configured: route
 * code is not split (the coordinator serves a single `app.js`), so there is
 * nothing to warm ahead of a click.
 */
export const Router = createRouter({
    base: demoSubpath,
    routes: [
        { path: '/', component: RootRedirect },
        { path: '/hosts', component: HostsPage },
        { path: '/clients', component: ClientsPage },
        { path: '/docs', component: ArchitecturePage },
        { path: '/login', component: LoginPage },
        { path: '/about', component: AboutPage },
        { path: '/savings', component: SavingsCalculatorPage },
        { path: '/hosts/:hostname', component: HostDetailPage },
        { path: '*', component: NotFoundPage },
    ],
});

type RoutePaths = typeof Router.routes;

type TargetPaths = Exclude<RoutePaths[number]['path'], '*' | null | undefined>;

/**
 * Rewrite `:param` segments into the `${string}` holes a concrete href needs,
 * so `/hosts/:hostname` becomes `/hosts/${string}`.
 */
type MatchParams<S extends string> = S extends `${infer Segment}/${infer Rest}`
    ? `${Segment extends `:${string}` ? string : Segment}/${MatchParams<Rest>}`
    : S extends `:${string}`
      ? string
      : S;

/**
 * All the app routes we can navigate to (excluding misnavigation redirects etc).
 *
 * Note that the way this is derived does not currently allow for subroutes, but as of now our navigation is flat, so its fine.
 */
export type LegalAppRoutes = MatchParams<TargetPaths>;

import type { LegalAppRoutes } from '../router';
import { demoSubpath } from './demo';

/** Absolute href for a logical path, prefixed with the router `base`. */
export const sub = (path: LegalAppRoutes) => `${demoSubpath}${path}` as const;

/** Absolute href for a host's detail page. */
export const hostHref = (hostname: string) =>
    sub(`/hosts/${encodeURIComponent(hostname)}`);

/**
 * SSR prerender entry point — executed via `vite-node --config vite.config.ssr.ts` at build time.
 *
 * Renders PrerenderedShell using the buildData singleton, which in SSR context
 * returns placeholder strings (e.g. {{FAVICON_SVG_HASH}}) for hash fields.
 * Rust then substitutes {{PRERENDERED_HTML}} first in the template chain so
 * all subsequent hash replacements resolve those placeholders too.
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRouter } from '@solidjs/router';
import { renderToString } from '@solidjs/web';
import { PrerenderedShell } from './src/pages/PrerenderedShell';

const __dirname = path.dirname(fileURLToPath(import.meta.url));

// A dedicated instance for the shell: reusing `src/router.ts` would drag every
// page module into the prerender script.
const ShellRouter = createRouter({
    routes: [{ path: '*', component: PrerenderedShell }],
});

const html = renderToString(() => <ShellRouter url="/" />, {
    // The prerendered shell is embedded into a template the Rust build owns and
    // is *rendered*, never hydrated: `src/index.tsx` clears the container and
    // calls `render()`. So the hydration payload would error out.
    // `noScripts` drops it.
    noScripts: true,
});

const outDir = path.join(__dirname, 'src/generated');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'prerendered-app.html'), html, 'utf-8');
console.info('Prerendering complete');

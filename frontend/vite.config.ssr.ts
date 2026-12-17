import solid from '@solidjs/vite-plugin';
import { defineConfig } from 'vite';

// Minimal config used only for the prerender step (npm run prerender via vite-node).
// `ssr: true` enables the SSR transforms so `renderToString` produces server output.
// ssr.noExternal prevents Node's native ESM loader from choking on .jsx files
// shipped by @solidjs/router (exposed directly via pnpm's strict symlink layout).
export default defineConfig({
    plugins: [solid({ ssr: true })],
    ssr: {
        noExternal: [/@solidjs\//],
    },
});

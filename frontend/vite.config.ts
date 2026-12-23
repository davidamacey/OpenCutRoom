import { sveltekit } from '@sveltejs/kit/vite';
import tailwindcss from '@tailwindcss/vite';
import adapter from '@sveltejs/adapter-static';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vitest/config';
import { bundledPackages } from './src/lib/build/bundledPackages.js';

// In development the page talks to a running cutroom (the only port, 5673), which proxies the engine.
const cutroom = { target: process.env.CUTROOM_URL ?? 'http://127.0.0.1:5673', changeOrigin: false };

export default defineConfig({
  // SvelteKit 3 takes its options here; svelte.config.js is gone.
  // https://svelte.dev/docs/kit/migrating-to-sveltekit-3
  plugins: [
    tailwindcss(),
    // What the third-party notices list (scripts/licenses/third_party.sh npm).
    bundledPackages('.svelte-kit/bundled-packages.txt'),
    sveltekit({
      preprocess: vitePreprocess(),
      // Writes build/, which cutroom serves (web) or the Tauri app loads through cutroom (desktop).
      adapter: adapter({ fallback: 'index.html' }),
    }),
  ],
  // Component tests mount in jsdom and need Svelte's browser build.
  // https://svelte.dev/docs/svelte/testing
  resolve: process.env.VITEST ? { conditions: ['browser'] } : {},
  test: { environment: 'node', include: ['src/**/*.test.ts'] },
  server: {
    host: '127.0.0.1',
    port: 5174,
    proxy: {
      '/engine': { ...cutroom, ws: true },
      '/api': cutroom,
      '/auth': cutroom,
      '/healthz': cutroom,
      '/openapi.json': cutroom,
      '/licenses': cutroom,
    },
  },
});

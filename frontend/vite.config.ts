import { defineConfig, type Plugin } from 'vite';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';

/**
 * `@fontsource` stylesheets reference a `woff2` file and a legacy `woff`
 * fallback. The crate embeds every emitted asset, and no browser that can run
 * this console lacks `woff2`, so the fallback is dead weight.
 */
function woff2Only(): Plugin {
  return {
    name: 'stepwise-woff2-only',
    enforce: 'pre',
    transform(code, id) {
      if (!id.includes('@fontsource/') || !id.endsWith('.css')) return null;
      const stripped = code.replace(/, url\([^)]*\.woff\) format\('woff'\)/g, '');
      return stripped === code ? null : { code: stripped, map: null };
    },
  };
}

// Build contract for the Rust HTML shell: the crate embeds exactly two files,
// `dist/app.js` and `dist/style.css`, and serves them under `/vendor/stepwise/`.
// Self-hosted fonts land in `dist/assets/` and are served from the same base.
export default defineConfig({
  base: '/vendor/stepwise/',
  plugins: [woff2Only(), react(), tailwindcss()],
  build: {
    outDir: '../dist',
    emptyOutDir: true,
    cssCodeSplit: false,
    sourcemap: false,
    target: 'es2022',
    assetsDir: 'assets',
    rollupOptions: {
      input: 'src/main.tsx',
      output: {
        manualChunks: undefined,
        entryFileNames: 'app.js',
        chunkFileNames: 'chunks/[name]-[hash].js',
        assetFileNames: (assetInfo) => {
          const names = assetInfo.names ?? [];
          const isCss =
            names.some((name) => name.endsWith('.css')) ||
            assetInfo.name?.endsWith('.css') === true;
          return isCss ? 'style.css' : 'assets/[name]-[hash][extname]';
        },
      },
    },
  },
  server: {
    port: 5173,
    proxy: {
      '/workflows/api': {
        target: 'http://127.0.0.1:8000',
        changeOrigin: false,
      },
    },
  },
});

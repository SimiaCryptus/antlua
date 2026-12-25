import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { defineConfig, type Plugin } from 'vite';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';
import { VitePWA } from 'vite-plugin-pwa';
import { getAllDocAssets, getDocAsset } from './scripts/docs-render.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));

function antluaDocsPlugin(): Plugin {
  return {
    name: 'antlua-docs',
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        const cleanUrl = (req.url ?? '').split('?')[0].replace(/^\/+/, '');
        const asset = getDocAsset(cleanUrl);
        if (asset) {
          res.statusCode = 200;
          res.setHeader('Content-Type', asset.contentType);
          res.end(asset.source);
          return;
        }
        next();
      });
    },
    generateBundle() {
      for (const asset of getAllDocAssets()) {
        this.emitFile({
          type: 'asset',
          fileName: asset.fileName,
          source: asset.source,
        });
      }
    },
  };
}

export default defineConfig(({ mode }) => {
  const isServer = mode === 'server';
  return {
    base: './',
    define: {
      'import.meta.env.VITE_ANTLUA_MODE': JSON.stringify(isServer ? 'server' : 'pwa'),
    },
    resolve: {
      alias: isServer
        ? {
            'virtual:pwa-register': path.resolve(__dirname, 'src/pwa-noop.ts'),
          }
        : {},
    },
    plugins: [
      react(),
      tailwindcss(),
      antluaDocsPlugin(),
      !isServer &&
        VitePWA({
          registerType: 'autoUpdate',
          includeAssets: ['antlua.wasm', 'logo.svg'],
          manifest: {
            name: 'AntLua Studio',
            short_name: 'AntLua',
            description: 'ANTLR4 (.g4) -> Parse Tree -> Sandboxed Lua 5.4 structural analysis & rewriting studio',
            theme_color: '#0f172a',
            background_color: '#0f172a',
            display: 'standalone',
            icons: [
              {
                src: './logo.svg',
                sizes: '512x512',
                type: 'image/svg+xml',
                purpose: 'any maskable',
              },
            ],
          },
          workbox: {
            globPatterns: ['**/*.{js,css,html,svg,png,wasm,md}'],
            globIgnores: ['demos/**'],
            navigateFallbackDenylist: [/^\/demos\//, /^\/api\//, /\.md$/, /\.sh$/, /\.txt$/],
            maximumFileSizeToCacheInBytes: 16 * 1024 * 1024,
          },
        }),
    ].filter(Boolean),
    build: {
      outDir: isServer ? 'dist-server' : 'dist',
      emptyOutDir: true,
    },
    server: {
      proxy: {
        '/api': 'http://127.0.0.1:7895',
      },
    },
  };
});

import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';
import { VitePWA } from 'vite-plugin-pwa';

const __dirname = path.dirname(fileURLToPath(import.meta.url));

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
            globPatterns: ['**/*.{js,css,html,svg,png,wasm}'],
            globIgnores: ['demos/**'],
            navigateFallbackDenylist: [/^\/demos\//, /^\/api\//],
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

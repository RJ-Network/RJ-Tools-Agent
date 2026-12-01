import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

// The output goes to ../ui, the folder Tauri embeds (tauri.conf.json). It also holds grid.js, so it is never
// emptied. Fixed file names: hashed ones would pile up there and all be embedded in the exe.
export default defineConfig({
  base: './',
  publicDir: false,
  plugins: [react()],
  build: {
    outDir: '../ui',
    emptyOutDir: false,
    modulePreload: false,
    assetsInlineLimit: 0,
    rollupOptions: { output: { entryFileNames: 'assets/app.js', chunkFileNames: 'assets/[name].js', assetFileNames: a => (a.names[0].endsWith('.css') ? 'assets/app.css' : 'assets/[name][extname]') } },
  },
});

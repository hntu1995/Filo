import fs from 'node:fs';
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

const realRoot = fs.realpathSync(import.meta.dirname);
if (process.cwd() !== realRoot) {
  process.chdir(realRoot);
}

export default defineConfig({
  root: realRoot,
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 5175,
    strictPort: true,
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },
});

import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

/** The web app as it is, with this app's own version of the few things a browser does its own way. */
const web = `${import.meta.dirname}/../web`;
export default defineConfig({
  root: web, plugins: [react()],
  resolve: { alias: [{ find: /^\.\.?\/platform\.tsx$/, replacement: `${import.meta.dirname}/src/platform.tsx` }], dedupe: ['react', 'react-dom', 'react-router', '@tanstack/react-query', '@mako/core'] },
  build: { target: 'es2023', chunkSizeWarningLimit: 700, outDir: `${import.meta.dirname}/dist`, emptyOutDir: true },
});

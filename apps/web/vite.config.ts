import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

const server = process.env.MAKO_SERVER ?? 'http://localhost:8470';
export default defineConfig({
  plugins: [react()],
  server: { port: 5173, proxy: { '/api': server } },
  build: { target: 'es2023', chunkSizeWarningLimit: 700 },
});

import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// 开发模式：npm run dev 启动在 5173，通过代理访问本地 mcphub 服务（默认 43110）。
// 需以 mcphub --dev-origins http://localhost:5173 启动后端。
const backend = process.env.MCPHUB_BACKEND || 'http://127.0.0.1:43110';

export default defineConfig({
  plugins: [react()],
  server: {
    port: 5173,
    proxy: {
      '/api': { target: backend, changeOrigin: false },
      '/auth': { target: backend, changeOrigin: false },
    },
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    sourcemap: false,
    chunkSizeWarningLimit: 1500,
  },
});

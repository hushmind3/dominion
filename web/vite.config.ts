import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'
const apiTarget=process.env.DOMINION_API_URL||'http://127.0.0.1:4317'
export default defineConfig({
  plugins: [react(), tailwindcss()],
  server: {
    host: '127.0.0.1', port: 5173, strictPort: true,
    proxy: { '/api': {
      target: apiTarget, changeOrigin: true,
      configure(proxy) {
        proxy.on('proxyReq', (request, incoming) => {
          // Only this loopback Vite origin may stand in for the Rust origin.
          if (['http://127.0.0.1:5173', 'http://localhost:5173'].includes(incoming.headers.origin || '')) {
            request.setHeader('origin', new URL(apiTarget).origin)
          }
        })
      },
    } },
  },
  build: {
    outDir: 'dist',
    rollupOptions: {
      output: {
        // React changes far less often than app code. A stable vendor chunk
        // keeps its hash (and the browser cache) across app rebuilds, so a
        // returning tab only re-downloads the small entry chunk.
        manualChunks(id) {
          if (/node_modules\/(react|react-dom|scheduler)\//.test(id)) return 'vendor-react'
        },
      },
    },
  }
})

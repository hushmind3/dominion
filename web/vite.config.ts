import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'
import {productMiddleware} from '../src/product/http.mjs'
// Keep the sub2 browser dev server on its own Rust runtime, not main:4317.
const apiTarget=process.env.DOMINION_API_URL||'http://127.0.0.1:4321'
const piTarget='http://127.0.0.1:'+Number(process.env.DOMINION_PI_WEB_PORT||30141)
const piProxy={target:piTarget,changeOrigin:true,rewrite:(path:string)=>path.replace(/^\/pi-api/,'/api'),configure(proxy:any){proxy.on('proxyReq',(request:any,incoming:any)=>{const origin=incoming.headers.origin;const allowed=['http://127.0.0.1:4322','http://localhost:4322'];if(allowed.includes(origin))request.setHeader('origin',piTarget)})}}
const stock=process.env.VITE_DOMINION_PI_WEB==='1'
export default defineConfig({
  plugins: [react(), tailwindcss(), ...(stock?[{name:'dominion-product',configureServer(server:import('vite').ViteDevServer){const handler=productMiddleware(process.env.PI_CODING_AGENT_DIR);server.middlewares.use(handler);server.httpServer?.once('listening',handler.start);server.httpServer?.once('close',()=>void handler.close().catch(console.error))}}]:[])],
  define: {'import.meta.env.VITE_DOMINION_PI_PORT':JSON.stringify(String(Number(process.env.DOMINION_PI_WEB_PORT||30141)))},
  server: {
    host: '127.0.0.1', port: 5173, strictPort: true,
    proxy: stock?{'/pi-api':piProxy}:{ '/api': {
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
  build: { outDir: 'dist' }
})

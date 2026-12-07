import {defineConfig} from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'
import {productMiddleware} from '../src/product/http.mjs'

// The DOMINION frontend runs against the stock Pi Web runtime.
// Rust's legacy /api server is not a frontend runtime option.
const piPort=Number(process.env.DOMINION_PI_WEB_PORT||30141)
if(!Number.isInteger(piPort)||piPort<1024||piPort>65535)throw Error('DOMINION_PI_WEB_PORT must be an integer from 1024 to 65535')
const piTarget='http://127.0.0.1:'+piPort
const piProxy={
  target:piTarget,
  changeOrigin:true,
  rewrite:(path:string)=>path.replace(/^\/pi-api(?=\/|$)/,'/api'),
  configure(proxy:any){
    proxy.on('proxyReq',(request:any,incoming:any)=>{
      const origin=incoming.headers.origin
      const allowed=['http://127.0.0.1:4322','http://localhost:4322','http://127.0.0.1:5173','http://localhost:5173']
      if(allowed.includes(origin))request.setHeader('origin',piTarget)
    })
  },
}

export default defineConfig({
  plugins:[
    react(),
    tailwindcss(),
    {
      name:'dominion-product',
      configureServer(server:import('vite').ViteDevServer){
        // Existing product features only; the Pi agent loop remains upstream.
        const handler=productMiddleware(process.env.PI_CODING_AGENT_DIR)
        server.middlewares.use(handler)
        server.httpServer?.once('listening',handler.start)
        server.httpServer?.once('close',()=>void handler.close().catch(console.error))
      },
    },
  ],
  define:{
    'import.meta.env.VITE_DOMINION_PI_WEB':JSON.stringify('1'),
    'import.meta.env.VITE_DOMINION_PI_PORT':JSON.stringify(String(piPort)),
  },
  server:{
    host:'127.0.0.1',
    port:4322,
    strictPort:true,
    proxy:{'/pi-api':piProxy},
  },
  build:{outDir:'dist'},
})

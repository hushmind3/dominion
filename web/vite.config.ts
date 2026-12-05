import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'
const apiTarget=process.env.DOMINION_API_URL||'http://127.0.0.1:4322'
export default defineConfig({
  plugins:[react(),tailwindcss()],
  server:{host:'127.0.0.1',port:5174,strictPort:true,proxy:{'/api':{
    target:apiTarget,changeOrigin:true,configure(proxy){proxy.on('proxyReq',(request,incoming)=>{
      if(['http://127.0.0.1:5174','http://localhost:5174'].includes(incoming.headers.origin||''))request.setHeader('origin',new URL(apiTarget).origin)
    })}
  }}},
  build:{outDir:'dist'}
})

import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { fileURLToPath,URL } from "node:url";
export default defineConfig({
  root:fileURLToPath(new URL(".",import.meta.url)),
  plugins:[react(),tailwindcss()],
  server:{host:"127.0.0.1",port:5173,proxy:{
    "/api":{target:"http://127.0.0.1:4322",changeOrigin:true,
      configure(proxy){
        // The backend rejects foreign origins. Rewrite only this trusted dev proxy.
        proxy.on("proxyReq",request=>request.setHeader("Origin","http://127.0.0.1:4322"));
      }}
  }},
  build:{outDir:"dist",emptyOutDir:true}
});

// Build and launch the exact PI-Desktop host with the existing Korean renderer.
// No replacement agent loop, no modified upstream code, no credential copying.
import {spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {fileURLToPath} from 'node:url';
import {resolve,join,extname,sep,dirname} from 'node:path';
import {readFile,stat,mkdir} from 'node:fs/promises';
import {createServer} from 'node:http';
const root=fileURLToPath(new URL('../',import.meta.url));
const upstream=join(root,'vendor','pi-desktop'),desktop=join(upstream,'apps','desktop'),web=join(root,'web'),dist=join(web,'dist');
const profile=resolve(process.env.DOMINION_PI_PROFILE||join(root,'.data','pi-desktop'));
const port=Number(process.env.DOMINION_PI_UI_PORT||4333);
if(!Number.isInteger(port)||port<1024||port>65535)throw Error('Invalid GUI port');
const require=createRequire(join(desktop,'package.json'));
const run=(cmd,args,cwd)=>new Promise((ok,bad)=>{
 const child=spawn(cmd,args,{cwd,stdio:'inherit',shell:process.platform==='win32'});
 child.on('error',bad);child.on('exit',c=>c===0?ok():bad(Error(cmd+' exited '+c)));
});
if(process.argv.includes('--build')){
 await run('npm',['ci'],web);
 await run('npm',['run','build'],web);
 await run('corepack',['pnpm','install','--frozen-lockfile'],upstream);
 // pnpm may have the Electron package without its binary. Materialize the
 // exact lockfile-resolved Electron distribution, never fetch a different version.
 let electronReady=false;
 try{await stat(require('electron'));electronReady=true}catch{}
 if(!electronReady){const pkgDir=dirname(require.resolve('electron/package.json'));await run(process.execPath,[join(pkgDir,'install.js')],pkgDir);}
 await stat(require('electron'));
 await run('corepack',['pnpm','--filter','@pi-desktop/desktop','run','build:deps'],upstream);
 await run('cargo',['build','--locked','-p','host-core'],upstream);
 await run('corepack',['pnpm','--filter','@pi-desktop/desktop','run','bundle:runtime'],upstream);
 await run('corepack',['pnpm','--filter','@pi-desktop/desktop','run','build'],upstream);
}
if(process.argv.includes('--build-only'))process.exit(0);
await mkdir(profile,{recursive:true});
const entry=join(dist,'index.html');await stat(entry);await stat(join(desktop,'out','main','index.js'));
const mime={'.html':'text/html; charset=utf-8','.js':'text/javascript; charset=utf-8','.css':'text/css; charset=utf-8','.svg':'image/svg+xml','.png':'image/png','.ico':'image/x-icon','.woff2':'font/woff2','.webp':'image/webp'};
const server=createServer(async(req,res)=>{
 try{
  if(req.method!=='GET'&&req.method!=='HEAD'){res.writeHead(405);res.end();return}
  if(req.headers.host!=='127.0.0.1:'+port){res.writeHead(403);res.end();return}
  const url=new URL(req.url||'/','http://127.0.0.1');
  const path=resolve(dist,'.'+decodeURIComponent(url.pathname));
  const target=path===dist?entry:path;
  if(!target.startsWith(dist+sep)){res.writeHead(403);res.end();return}
  const data=await readFile(target);
  res.writeHead(200,{'Content-Type':mime[extname(target)]||'application/octet-stream','X-Content-Type-Options':'nosniff','Cache-Control':'no-store','Content-Security-Policy':"default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self'; media-src 'self' data: blob:; connect-src 'self'; object-src 'none'; base-uri 'none'"});
  res.end(req.method==='HEAD'?undefined:data);
 }catch{res.writeHead(404);res.end()}
});
await new Promise((ok,bad)=>{server.once('error',bad);server.listen(port,'127.0.0.1',ok)});
const origin='http://127.0.0.1:'+server.address().port+'/';
const electron=require('electron');
const env={...process.env,PI_DESKTOP_DEV:'1',PI_DESKTOP_DATA_DIR:profile};
delete env.ELECTRON_RUN_AS_NODE;
if(!process.argv.includes('--native-ui'))env.ELECTRON_RENDERER_URL=origin;else delete env.ELECTRON_RENDERER_URL;
const child=spawn(electron,[desktop,'--user-data-dir='+join(profile,'electron')],{cwd:desktop,env,stdio:'inherit'});
child.on('error',e=>{console.error(e);server.close();process.exitCode=1});
child.on('exit',code=>{server.close();process.exitCode=code??1});
for(const signal of ['SIGINT','SIGTERM'])process.once(signal,()=>child.kill(signal));

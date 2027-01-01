import {resolve,dirname} from 'node:path'
import {fileURLToPath} from 'node:url'
import {mkdir,readFile} from 'node:fs/promises'
import {execFileSync} from 'node:child_process'
import {AppServer} from './rpc.mjs'
import {makeServer} from './http.mjs'
const root=resolve(dirname(fileURLToPath(import.meta.url)),'..')
const home=resolve(process.env.DOMINION_CODEX_HOME??resolve(root,'.runtime','codex-home'))
const cwd=resolve(process.env.DOMINION_WORKSPACE??process.cwd())
const port=Number(process.env.DOMINION_PORT??4321)
let commit=''
try{commit=execFileSync('git',['rev-parse','HEAD'],{cwd:root,encoding:'utf8'}).trim()}catch{}
if(!Number.isInteger(port)||port<1024||port>65535)throw Error('Invalid port')
await mkdir(home,{recursive:true})
const packageRoot=resolve(root,'.runtime','node_modules','@openai','codex')
const pkg=JSON.parse(await readFile(resolve(packageRoot,'package.json'),'utf8'))
if(pkg.version!=='0.174.0')throw Error('Install official Codex 0.174.0 first')
const entry=resolve(packageRoot,typeof pkg.bin==='string'?pkg.bin:pkg.bin.codex)
const rpc=new AppServer(process.execPath,[entry,'app-server'],{cwd,env:{...process.env,CODEX_HOME:home}})
try{await rpc.initialize()}catch(e){rpc.close();throw e}
if(process.argv.includes('--smoke')){console.log('Official Codex App Server initialize OK');rpc.close();process.exit(0)}
const server=makeServer(rpc,{webRoot:resolve(root,'web','dist'),cwd,port,commit})
server.listen(port,'127.0.0.1',()=>console.log('DOMINION Codex GUI: http://127.0.0.1:'+port))
server.on('error',()=>rpc.close())
for(const signal of ['SIGINT','SIGTERM'])process.on(signal,()=>{rpc.close();server.close();process.exit(0)})

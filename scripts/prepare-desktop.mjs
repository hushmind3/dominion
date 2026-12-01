// Prepare the Rust host, React UI and Pi/Node sidecar for an offline desktop install.
import {spawnSync} from 'node:child_process';
import {cpSync,existsSync,mkdirSync,copyFileSync,chmodSync,rmSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import path from 'node:path';
const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'..');
const args=process.argv.slice(2);
const value=key=>{const i=args.indexOf(key);return i<0?undefined:args[i+1]};
function run(command,argv,cwd=root){const result=spawnSync(command,argv,{cwd,stdio:'inherit',shell:false});if(result.error)throw result.error;if(result.status!==0)process.exit(result.status||1)}
const target=value('--target')||process.env.TAURI_ENV_TARGET_TRIPLE||spawnSync('rustc',['--print','host-tuple'],{encoding:'utf8'}).stdout.trim();
if(!/^[a-zA-Z0-9_-]+$/.test(target))throw Error('A valid Rust target triple is required');
const windows=target.includes('windows');const suffix=windows?'.exe':'';
if(!args.includes('--skip-web')){if(process.platform==='win32')run(process.env.ComSpec||'cmd.exe',['/d','/s','/c','npm run build'],path.join(root,'web'));else run('npm',['run','build'],path.join(root,'web'));}
if(!args.includes('--skip-engine'))run('cargo',['build','--locked','--release','--manifest-path',path.join(root,'Cargo.toml'),'--target',target,'--target-dir',path.join(root,'target','desktop-engine')]);
const built=path.join(root,'target','desktop-engine',target,'release','dominion'+suffix);
const sidecar=path.join(root,'src-tauri','binaries','dominion-engine-'+target+suffix);
mkdirSync(path.dirname(sidecar),{recursive:true});
if(!args.includes('--skip-engine'))copyFileSync(built,sidecar);
if(!existsSync(sidecar))throw Error('Bundled Rust engine is missing; prepare without --skip-engine');
if(!windows)chmodSync(sidecar,0o755);
for(const [source,destination] of [['web/dist','web'],['assets','assets']]){
 const from=path.join(root,source),to=path.join(root,'src-tauri','resources',destination);
 if(!existsSync(from))throw Error('Missing build resource: '+source);
 rmSync(to,{recursive:true,force:true});cpSync(from,to,{recursive:true});
}
// The native desktop MUST embed the same Pi runtime as the server. An
// installed application cannot rely on a globally installed Node interpreter,
// user npm credentials or a developer checkout after the installer is moved.
const nodeSource=process.execPath;
const nodeName=windows?'node.exe':'node';
if((windows && process.platform!=='win32')||(!windows && process.platform!=='darwin')){
 throw Error('Cross-OS Pi/Node runtime packaging is unsupported; build on the target OS');
}
const targetArch=target.startsWith('aarch64-')?'arm64':target.startsWith('x86_64-')?'x64':null;
if(targetArch && process.arch!==targetArch){
 throw Error('Pi Node binary architecture '+process.arch+' does not match desktop target '+targetArch);
}
const nodeMajor=Number(process.versions.node.split('.')[0]);
if(nodeMajor<23 && !(nodeMajor===22&&Number(process.versions.node.split('.')[1])>=19)){
 throw Error('Bundled Pi requires Node >=22.19; current runtime: '+process.version);
}
const piSource=path.join(root,'pi-bridge');
const piDeps=path.join(piSource,'node_modules','@earendil-works','pi-coding-agent');
if(!existsSync(piDeps)){
 throw Error('Pi SDK is missing. Run: npm install --prefix pi-bridge --ignore-scripts');
}
const nodeTarget=path.join(root,'src-tauri','resources','pi-node');
const piTarget=path.join(root,'src-tauri','resources','pi-bridge');
rmSync(nodeTarget,{recursive:true,force:true});
rmSync(piTarget,{recursive:true,force:true});
mkdirSync(nodeTarget,{recursive:true});
copyFileSync(nodeSource,path.join(nodeTarget,nodeName));
if(!windows)chmodSync(path.join(nodeTarget,nodeName),0o755);
mkdirSync(piTarget,{recursive:true});
for(const file of ['runner.mjs','policy.mjs','local-tools.mjs','package.json']){
 copyFileSync(path.join(piSource,file),path.join(piTarget,file));
}
cpSync(path.join(piSource,'node_modules'),path.join(piTarget,'node_modules'),{recursive:true});
if(!existsSync(path.join(piTarget,'runner.mjs'))
 ||!existsSync(path.join(piTarget,'node_modules','@earendil-works','pi-coding-agent'))){
 throw Error('Cannot stage Pi runtime into desktop resources');
}
console.log('Desktop resources ready (Rust, UI, Pi SDK and Node) for '+target);

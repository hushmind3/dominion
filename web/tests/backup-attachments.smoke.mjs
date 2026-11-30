import assert from 'node:assert/strict'
import {spawn} from 'node:child_process'
import {fileURLToPath} from 'node:url'
import {dirname,resolve} from 'node:path'
import {chromium} from 'playwright'

const root=resolve(dirname(fileURLToPath(import.meta.url)),'..')
const port=5198,origin='http://127.0.0.1:'+port
const server=spawn(process.execPath,[resolve(root,'node_modules/vite/bin/vite.js'),
 '--host','127.0.0.1','--port',String(port),'--strictPort'],{cwd:root,stdio:['ignore','pipe','pipe']})
let browser,logs=''
for(const stream of [server.stdout,server.stderr])
 stream.on('data',chunk=>logs=(logs+chunk.toString()).slice(-2500))
async function ready(){
 for(let n=0;n<75;n++){
  if(server.exitCode!==null)throw Error('Vite stopped: '+logs)
  try{if((await fetch(origin)).ok)return}catch{}
  await new Promise(resolve=>setTimeout(resolve,200))
 }
 throw Error('Vite not ready: '+logs)
}
const backups=[
 {name:'dominion-new.sqlite.enc',path:'/backups/dominion-new.sqlite.enc',
  bytes:10240,encrypted:true,attachmentsIncluded:true,modifiedAt:'2026-11-30T00:01:00Z'},
 {name:'dominion-legacy.sqlite.enc',path:'/backups/dominion-legacy.sqlite.enc',
  bytes:8192,encrypted:true,attachmentsIncluded:null,modifiedAt:'2026-11-01T00:01:00Z'}
]
let created=0
try{
 await ready()
 browser=await chromium.launch({headless:true})
 const page=await browser.newPage({viewport:{width:390,height:844},locale:'ko-KR'})
 const failures=[]
 page.on('pageerror',error=>failures.push(error.message))
 await page.route(url=>new URL(url).pathname.startsWith('/api/'),async route=>{
  const req=route.request(),url=new URL(req.url()),path=url.pathname
  let response=[]
  if(path==='/api/events'){
   await route.fulfill({status:200,contentType:'text/event-stream',body:': fixture\n\n'})
   return
  }
  if(path==='/api/system/backups')response=backups
  else if(path==='/api/system/maintenance')response={maintenance:false}
  else if(path==='/api/system/backup-keys')response={activeVersion:1,versions:[1]}
  else if(path==='/api/system/secret-key')response={previousKeys:0}
  else if(path==='/api/system/backup'&&req.method()==='POST'){
   created++
   backups.unshift({name:'dominion-latest.sqlite.enc',path:'/backups/dominion-latest.sqlite.enc',
    bytes:15360,encrypted:true,attachmentsIncluded:true,modifiedAt:'2026-11-30T00:02:00Z'})
   response={ok:true,path:'/backups/dominion-latest.sqlite.enc',bytes:15360,
    encrypted:true,attachmentsIncluded:true,currentAttachmentCount:2}
  }
  else if(path==='/api/agents'||path==='/api/providers'||path==='/api/tools')response=[]
  else if(path==='/api/policy')response={id:'default',autoApprove:[]}
  else if(path==='/api/settings/owner-profile')response={id:'owner',name:'나'}
  else if(path==='/api/status')response={jobs:0,providers:0,agents:0}
  else if(path==='/api/health')response={branch:'branch2',commit:'backup-smoke'}
  else response={}
  await route.fulfill({status:200,contentType:'application/json',body:JSON.stringify(response)})
 })
 await page.goto(origin+'/#/settings',{waitUntil:'domcontentloaded'})
 const dialog=page.getByRole('dialog',{name:'설정'})
 await dialog.getByText('dominion-new.sqlite.enc',{exact:true}).waitFor({timeout:12000})
 await dialog.getByText('dominion-legacy.sqlite.enc',{exact:true}).waitFor()
 await dialog.getByText('첨부 원본 포함',{exact:true}).first().waitFor()
 await dialog.getByText('첨부 포함 여부 미확인',{exact:true}).first().waitFor()
 await dialog.getByRole('button',{name:'백업 만들기'}).click()
 await dialog.getByText('dominion-latest.sqlite.enc',{exact:true}).waitFor()
 assert.equal(created,1,'a single click must create exactly one encrypted snapshot')
 assert.equal(await dialog.getByText(/이번 백업에 포함되지 않았습니다/).count(),0,
   'verified full backups must not display the obsolete attachment-exclusion error')
 assert.deepEqual(failures,[],'no browser runtime error in backup UI')
 console.log('Backup attachment inclusion and legacy unknown status: OK')
}finally{
 if(browser)await browser.close()
 server.kill('SIGTERM')
}

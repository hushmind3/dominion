// Real React Memory editor at a mobile viewport, with isolated HTTP receipts.
// Database transaction, ledger and conflict tests run separately in Rust.
import assert from 'node:assert/strict'
import {spawn} from 'node:child_process'
import {fileURLToPath} from 'node:url'
import {dirname,resolve} from 'node:path'
import {chromium} from 'playwright'

const root=resolve(dirname(fileURLToPath(import.meta.url)),'..')
const port=5197,origin='http://127.0.0.1:'+port
const server=spawn(process.execPath,[resolve(root,'node_modules/vite/bin/vite.js'),
 '--host','127.0.0.1','--port',String(port),'--strictPort'],{cwd:root,stdio:['ignore','pipe','pipe']})
let browser,logs=''
for(const stream of [server.stdout,server.stderr])
 stream.on('data',chunk=>logs=(logs+chunk.toString()).slice(-2500))
async function ready(){
 for(let n=0;n<75;n++){
  if(server.exitCode!==null)throw Error('Vite quit: '+logs)
  try{if((await fetch(origin)).ok)return}catch{}
  await new Promise(resolve=>setTimeout(resolve,200))
 }
 throw Error('Vite not ready: '+logs)
}
const old={id:'owner-memory-old',text:'Python을 우선한다',scope:'shared',
 status:'active',retrievalEligible:true,source:'learn',
 sourceMessageIds:['source-1'],evidenceQuote:'Python을 우선한다'}
let memories=[old],revisionCalls=0,editPayload
const events=[]
try{
 await ready()
 browser=await chromium.launch({headless:true})
 const page=await browser.newPage({viewport:{width:390,height:844},locale:'ko-KR'})
 const failures=[]
 page.on('pageerror',error=>failures.push(error.message))
 await page.route(url=>new URL(url).pathname.startsWith('/api/'),async route=>{
  const req=route.request(),url=new URL(req.url()),path=url.pathname
  let result=[],status=200
  if(path==='/api/events'){
   await route.fulfill({status:200,contentType:'text/event-stream',body:': fixture\n\n'})
   return
  }
  if(path==='/api/memories')result=memories
  else if(path==='/api/agents')result=[]
  else if(path==='/api/status')result={jobs:0,providers:0,agents:0}
  else if(path==='/api/health')result={branch:'branch2',commit:'memory-fixture'}
  else if(path==='/api/settings/owner-profile')result={name:'나'}
  else if(path==='/api/memory/transitions/owner-memory-new')
   result={events}
  else if(path.startsWith('/api/memory/revise/')){
   revisionCalls++
   editPayload=req.postDataJSON()
   const previous=memories.find(item=>item.id===path.split('/').at(-1)&&item.status==='active')
   if(!previous){status=409;result={error:'이미 변경된 기억입니다.'}}
   else{
    const updated={...previous,id:'owner-memory-new',text:editPayload.text,
     status:'active',retrievalEligible:true,source:'user',
     sourceMessageIds:[],evidenceQuote:undefined}
    previous.status='superseded';previous.retrievalEligible=false
    events.push({id:'revision-1',kind:'owner_edit',occurredAt:'2026-11-30T00:00:00Z',
     before:{...old,text:'Python을 우선한다'},after:updated,sourceMessageIds:[],evidenceQuote:''})
    memories=[previous,updated]
    result=updated
   }
  }
  await route.fulfill({status,contentType:'application/json',body:JSON.stringify(result)})
 })
 await page.goto(origin+'/#/memory',{waitUntil:'domcontentloaded'})
 await page.getByText('Python을 우선한다',{exact:true}).first().waitFor({timeout:10000})
 await page.getByRole('button',{name:'기억 수정'}).click()
 const content=page.getByRole('textbox',{name:'기억 내용 수정'})
 await content.fill('Rust를 우선한다')
 await page.getByRole('button',{name:'수정 저장'}).click()
 await page.getByText('Rust를 우선한다',{exact:true}).first().waitFor({timeout:10000})
 assert.equal(editPayload.text,'Rust를 우선한다')
 assert.equal(revisionCalls,1,'owner edit must submit exactly once')
 await page.getByRole('dialog',{name:'설정'}).getByRole('combobox',{name:'기억 상태'}).selectOption('all')
 await page.getByText('Python을 우선한다',{exact:true}).first().waitFor()
 const newCard=page.locator('section').filter({has:page.getByText('Rust를 우선한다',{exact:true})}).last()
 await newCard.getByRole('button',{name:'변경 이력'}).click()
 await newCard.getByText('이전: Python을 우선한다',{exact:true}).waitFor()
 await newCard.getByText('변경 후: Rust를 우선한다',{exact:true}).waitFor()
 assert.deepEqual(failures,[],'browser runtime errors')
 console.log('Memory owner correction, old history and no duplicate POST: OK')
}finally{
 if(browser)await browser.close()
 server.kill('SIGTERM')
}

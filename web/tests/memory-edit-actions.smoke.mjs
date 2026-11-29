import {chromium} from 'playwright'
import assert from 'node:assert/strict'
const browser=await chromium.launch({headless:true,...(process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE?{executablePath:process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE}:{})})
try{
 for(const source of ['user','learn']){
  const page=await browser.newPage();page.setDefaultTimeout(8000)
  let posted
  await page.route('**/api/**',async route=>{
   const path=new URL(route.request().url()).pathname
   if(!path.startsWith('/api/'))return route.continue()
   if(path==='/api/events')return route.fulfill({contentType:'text/event-stream',body:': ready\n\n'})
   if(path==='/api/memories')return route.fulfill({json:[{id:'m',text:'편집 전 원문',source,scope:'shared',status:'active',retrievalEligible:true}]})
   if(path.startsWith('/api/memories/m/')){posted={path,body:route.request().postDataJSON()};return route.fulfill({status:409,json:{error:'기억이 이미 변경되었습니다.'}})}
   return route.fulfill({json:path.includes('status')||path.includes('health')?{ok:true}:[]})
  })
  await page.goto((process.env.BASE_URL||'http://127.0.0.1:4353')+'/#/memory')
  await page.getByRole('button',{name:'기억 수정',exact:true}).click()
  await page.getByRole('textbox',{name:'기억 수정',exact:true}).fill('바꾼 원문')
  await page.getByRole('button',{name:'수정 저장',exact:true}).click()
  await page.getByText('기억이 이미 변경되었습니다.',{exact:true}).waitFor()
  assert.equal(posted.path,'/api/memories/m/'+(source==='user'?'edit':'correct'))
  assert.deepEqual(posted.body,{text:'바꾼 원문',expectedText:'편집 전 원문'})
  await page.close()
 }
 console.log('PASS: manual edit and learned correction use their CAS APIs and preserve the editor snapshot')
}finally{await browser.close()}

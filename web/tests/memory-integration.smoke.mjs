import {chromium} from 'playwright';
import assert from 'node:assert/strict';
const browser=await chromium.launch({headless:true,...(process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE?{executablePath:process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE}:{})});
const base=process.env.BASE_URL||'http://127.0.0.1:4336';
try{
 const page=await browser.newPage({viewport:{width:1600,height:1000}});
 page.setDefaultTimeout(7000);
 await page.addInitScript(()=>localStorage.setItem('dominion.locale','ko'));
 page.on("pageerror",e=>console.log("PAGE ERROR",e.message));
 let sent;
 await page.route('**/api/**',async route=>{
  const path=new URL(route.request().url()).pathname;
  if(!path.startsWith('/api/'))return route.continue();
  let data=[];
  if(path==='/api/events')return route.fulfill({status:200,contentType:'text/event-stream',body:': connected\n\n'});
  if(path==='/api/memories')data=[{id:'m1',text:'기존 사실',scope:'shared',status:'active',retrievalEligible:true,source:'user'}];
  if(path==='/api/memories/m1/correct'){sent=route.request().postDataJSON();return route.fulfill({status:409,json:{error:'기억이 이미 변경되었습니다. 새로고침 후 다시 확인하세요.'}})}
  if(path==='/api/health'||path==='/api/status')data={ok:true,status:'ready'};
  if(path==='/api/providers/free-catalog')data={providers:[],counts:{free:0,paid:0,unknown:0}};
  if(path==='/api/settings/assistant')data={};
  return route.fulfill({json:data});
 });
 await page.goto(base+'/#/memory');
 await page.getByRole('button',{name:'기억 수정',exact:true}).click();
 await page.getByRole('textbox',{name:'기억 수정',exact:true}).fill('새 사실');
 await page.getByRole('button',{name:'수정 저장',exact:true}).click();
 await page.getByText('기억이 이미 변경되었습니다. 새로고침 후 다시 확인하세요.').waitFor();
 assert.deepEqual(sent,{text:'새 사실',expectedText:'기존 사실'});
 const tabs=page.getByRole('tab');
 await tabs.last().click();
 assert.match(page.url(),/view=harness/);
 await page.goto(base+'/#/models');
 await page.getByRole('navigation',{name:'나와 함께할 AI'}).waitFor({timeout:5000});
 console.log('PASS: stale edit sends original snapshot, shows conflict; memory tab deep link; compact model navigation');
}finally{await browser.close()}

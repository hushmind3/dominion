/**
 * Real Chromium UI workflow with a REAL installed Pi SDK and local test model.
 * It is not a mocked React rendering: tests the actual built Vite bundle,
 * Node HTTP/SSE transport, Pi session and native Plan Mode UI.
 */
import assert from "node:assert/strict";
import {existsSync} from "node:fs";
import {mkdtemp,mkdir,writeFile,readFile,rm} from "node:fs/promises";
import {createServer} from "node:http";
import {once} from "node:events";
import {join} from "node:path";
import {tmpdir} from "node:os";
import {chromium} from "playwright-core";
import {ModelRuntime} from "@earendil-works/pi-coding-agent";
import {createPiBridge} from "../src/engine.mjs";
import {parseOfficialPiHtml} from "./fixtures/read-pi-export.mjs";
import {makeHttpServer} from "../src/http.mjs";

const root=await mkdtemp(join(tmpdir(),"dominion-browser-e2e-"));
const workspace=join(root,"workspace"),agentDir=join(root,"agent"),sessions=join(root,"sessions");
const originalAgent=process.env.PI_CODING_AGENT_DIR,originalEntry=process.argv[1];
let model,http,browser,pi;
const errors=[];
const chrome=[process.env.DOMINION_CHROME,"/usr/bin/google-chrome",
  "/usr/bin/google-chrome-stable","/usr/bin/chromium","/usr/bin/chromium-browser",
  "/opt/google/chrome/chrome",chromium.executablePath()].find(candidate=>candidate&&existsSync(candidate));
assert.ok(chrome,"Real Chromium required for browser test (set DOMINION_CHROME)");
function sse(response,delta,finish=null){
  response.write("data: "+JSON.stringify({id:"chatcmpl-browser",object:"chat.completion.chunk",
    created:1796200000,model:"fixture",choices:[{index:0,delta,finish_reason:finish}]})+"\n\n");
}
try{
  await Promise.all([mkdir(workspace,{recursive:true}),mkdir(agentDir,{recursive:true})]);
  await writeFile(join(workspace,"artifact.txt"),"BROWSER_FILE_PREVIEW_CONTENT\n");
  process.env.PI_CODING_AGENT_DIR=agentDir;
  model=createServer(async(req,res)=>{
    if(!req.url?.endsWith("/chat/completions")){res.writeHead(404);res.end();return;}
    let body="";for await(const buffer of req)body+=buffer;
    const modelMessages=JSON.parse(body).messages??[];
    // Official Pi appends plan-mode context after the user's prompt, so
    // "last role=user" is not necessarily the actual user instruction.
    // Choose the latest test task marker by priority across all messages.
    const history=JSON.stringify(modelMessages);
    res.writeHead(200,{"content-type":"text/event-stream; charset=utf-8"});
    if(history.includes("Make a plan for the browser")){
      sse(res,{role:"assistant",content:"Plan:\n1. Inspect browser application\n2. Confirm plan interaction"});
    }else if(history.includes("Browser queued follow-up instruction")){
      sse(res,{role:"assistant",content:"BROWSER_PI_QUEUE_DELIVERED"});
    }else if(history.includes("Browser slow initial task")){
      await new Promise(resolve=>setTimeout(resolve,850));
      sse(res,{role:"assistant",content:"BROWSER_SLOW_FIRST_TURN"});
    }else{sse(res,{role:"assistant",content:"BROWSER_REAL_PI_REPLY"});}
    sse(res,{},"stop");res.write("data: [DONE]\n\n");res.end();
  });
  model.listen(0,"127.0.0.1");await once(model,"listening");
  await writeFile(join(agentDir,"models.json"),JSON.stringify({providers:{fixture:{
    api:"openai-completions",baseUrl:"http://127.0.0.1:"+model.address().port+"/v1",
    models:[{id:"fixture",contextWindow:32000,maxTokens:2048,reasoning:false}]
  }}}));
  const runtime=await ModelRuntime.create({
    authPath:join(agentDir,"auth.json"),modelsPath:join(agentDir,"models.json")
  });
  const config={workspace,sessionDir:sessions,enableActions:true};
  pi=createPiBridge(config,{createModels:async()=>runtime});
  // Browser user connects its own key and selects the model via React/Pi runtime.
  http=makeHttpServer(pi,config);http.listen(0,"127.0.0.1");await once(http,"listening");
  const base="http://127.0.0.1:"+http.address().port;
  browser=await chromium.launch({executablePath:chrome,headless:true,args:["--no-sandbox"]});
  const page=await browser.newPage({viewport:{width:1440,height:900}});
  page.on("pageerror",error=>errors.push(error.message));
  const response=await page.goto(base+"/",{waitUntil:"networkidle"});
  assert.equal(response.status(),200);
  await page.getByRole("heading",{name:"무엇을 만들어 볼까요?"}).waitFor();
  console.log("PASS built React mounted in actual Chromium");
  await page.locator(".model-button").click();
  await page.getByRole("textbox",{name:"Pi 제공자 이름"}).fill("fixture");
  await page.getByRole("textbox",{name:"API 키"}).fill("browser-local-secret");
  await page.getByRole("button",{name:"Pi 런타임에 키 적용"}).click();
  await page.getByText(/공식 Pi 런타임에 API 키를 적용했습니다/).waitFor({timeout:10000});
  await page.getByRole("combobox",{name:"모델"}).selectOption("fixture/fixture");
  await page.getByRole("button",{name:"적용",exact:true}).click();
  await page.getByText("fixture/fixture").first().waitFor();
  console.log("PASS native Pi model key registration and model selection through Chromium");

  const input=page.getByRole("textbox",{name:"Pi 작업 입력"});
  await input.fill("Say hello from browser");
  await page.getByRole("button",{name:/전송/}).click();
  await page.getByText("BROWSER_REAL_PI_REPLY",{exact:true}).waitFor({timeout:10000});
  assert.equal((await page.getByText("BROWSER_REAL_PI_REPLY",{exact:true}).count()),1);
  console.log("PASS browser -> HTTP -> real Pi stream -> React response");
  await input.fill("Browser slow initial task");
  await page.getByRole("button",{name:/전송/}).click();
  await page.getByRole("combobox",{name:"Pi 실행 중 지시 방식"}).selectOption("followUp");
  await input.fill("Browser queued follow-up instruction");
  await page.getByRole("button",{name:/전달/}).click();
  await page.getByText("BROWSER_PI_QUEUE_DELIVERED",{exact:true}).waitFor({timeout:15000});
  await page.getByRole("button",{name:/전송/}).waitFor({state:"visible",timeout:15000});
  console.log("PASS Chromium submits real native Pi followUp during active model turn");

  await page.getByRole("button",{name:"파일",exact:true}).click();
  await page.getByRole("button",{name:/artifact.txt/}).waitFor();
  await page.getByRole("button",{name:/artifact.txt/}).click();
  await page.getByText("BROWSER_FILE_PREVIEW_CONTENT").waitFor();
  console.log("PASS real file explorer and artifact preview in Chromium");
  await page.getByRole("button",{name:"설정"}).click();
  await page.getByText("Pi 문맥 압축 실행").waitFor();
  console.log("PASS official Pi controls available in real React settings");
  const [savedSession]=await Promise.all([
    page.waitForEvent("download",{timeout:15000}),
    page.getByRole("button",{name:/원본 Pi 대화 HTML 내보내기/}).click()
  ]);
  assert.equal(savedSession.suggestedFilename(),"dominion-general.html");
  const officialExport=parseOfficialPiHtml(await readFile(await savedSession.path(),"utf8"));
  assert.match(JSON.stringify(officialExport.entries),/BROWSER_REAL_PI_REPLY/);
  console.log("PASS Chromium downloaded real official Pi HTML session export");
  const commandResponse=page.waitForResponse(response=>{
    if(!response.url().endsWith("/api/sessions/general/messages")||response.request().method()!=="POST")return false;
    return response.request().postDataJSON()?.text==="/plan";
  },{timeout:15000});
  await input.fill("/plan");
  await input.press("Enter");
  const command=await commandResponse;
  const commandResult=await command.json();
  assert.equal(commandResult.status,"command_handled",JSON.stringify(commandResult));
  await page.getByRole("button",{name:"전송",exact:true}).waitFor({state:"visible",timeout:15000});
  const planRequest=page.waitForRequest(request=>
    request.url().endsWith("/api/sessions/general/messages")&&
    request.method()==="POST"&&request.postDataJSON()?.text==="Make a plan for the browser",
    {timeout:15000});
  await input.fill("Make a plan for the browser");
  await input.press("Enter");
  await planRequest;
  try{await page.locator(".pi-dialog").waitFor({timeout:10000});}
  catch(error){
    const current=await pi.transcript("general");
    const ui=await pi.pendingUi("general");
    console.error("BROWSER_PI_PLAN_DIAGNOSTICS",JSON.stringify({
      messages:current.messages.slice(-8),running:current.running,ui,
      dom:await page.locator(".compose").innerText()
    }).slice(0,4500));
    throw error;
  }
  await page.getByRole("button",{name:"Stay in plan mode"}).click();
  await page.getByText(/Inspect browser application/).first().waitFor({timeout:10000});
  await page.locator(".pi-dialog").waitFor({state:"hidden",timeout:10000});
  console.log("PASS real Pi Plan Mode modal selected through Chromium browser");
  await mkdir("artifacts",{recursive:true});
  await page.screenshot({path:"artifacts/browser-desktop.png",fullPage:true});
  await page.setViewportSize({width:390,height:844});
  await page.waitForTimeout(300); // allow desktop-to-mobile sidebar transition to settle
  const sidebar=await page.locator(".sidebar").boundingBox();
  assert.ok(sidebar&&sidebar.x+sidebar.width<=2,
    "Mobile sidebar must not obscure content by default: "+JSON.stringify(sidebar));
  const width=await page.evaluate(()=>document.documentElement.scrollWidth);
  assert.ok(width<=390,"No horizontal overflow on mobile (width="+width+")");
  await page.screenshot({path:"artifacts/browser-mobile.png",fullPage:true});
  await page.getByRole("button",{name:"메뉴",exact:true}).click();
  await page.locator(".sidebar.mobile-open").waitFor();
  await page.waitForTimeout(300); // Wait for mobile drawer CSS transition
  const opened=await page.locator(".sidebar").boundingBox();
  assert.ok(opened&&opened.x>=-2,"Mobile menu must be visible when opened");
  // Overlay covers whole viewport, but the sidebar occupies its left 270px;
  // click uncovered right edge, not the overlay center behind the sidebar.
  await page.mouse.click(365,200);
  await page.waitForTimeout(300);
  const closed=await page.locator(".sidebar").boundingBox();
  assert.ok(closed&&closed.x+closed.width<=2,"Mobile menu must close on overlay click");
  await page.getByRole("button",{name:"상태 패널",exact:true}).click();
  await page.locator("aside.inspector").waitFor({state:"visible"});
  await page.getByRole("button",{name:"Pi 도구",exact:true}).click();
  await page.getByText("Pi 공식 ResourceLoader").waitFor();
  await page.getByRole("button",{name:"파일",exact:true}).click();
  await page.getByRole("button",{name:/artifact.txt/}).waitFor();
  await page.getByRole("button",{name:"정보 패널 닫기"}).click();
  await page.locator("aside.inspector").waitFor({state:"detached"});
  console.log("PASS mobile Pi inspector drawer exposes resource and workspace tabs");
  assert.deepEqual(errors,[],"React must not emit uncaught errors");
  console.log("PASS desktop/mobile screenshots and zero uncaught browser errors");
  console.log("REAL_PI_CHROMIUM_BROWSER_SUCCESS");
}finally{
  if(browser)await browser.close();
  if(http){http.close();await once(http,"close").catch(()=>{});}
  if(pi)await pi.close();
  if(model){model.close();await once(model,"close").catch(()=>{});}
  process.argv[1]=originalEntry;
  if(originalAgent===undefined)delete process.env.PI_CODING_AGENT_DIR;
  else process.env.PI_CODING_AGENT_DIR=originalAgent;
  await rm(root,{recursive:true,force:true});
}

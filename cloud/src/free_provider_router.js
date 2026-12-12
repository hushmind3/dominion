// Free-provider adapters for the Worker runtime. No Node or SQLite native modules.
// Credentials never leave their configured upstream. No implicit paid fallback.
// Kilo's anonymous routes may retain prompts; external routes require explicit opt-in.
const ID=/^[a-z0-9][a-z0-9-]{0,39}$/;
const MODEL=/^[a-zA-Z0-9._:/-]{1,180}$/;
const SECRET=/^[A-Z][A-Z0-9_]{1,79}$/;
const integer=(v,min,max)=>Number.isSafeInteger(v)&&v>=min&&v<=max;
const configured=(env,k)=>typeof env[k]==='string'&&env[k].trim().length>0;
const enabled=v=>v==='1'||v===true;
const ns='__dominion_provider__:';
export function providerModels(env,now=Date.now()){
  if(!enabled(env.EXTERNAL_FREE_ENABLED))return [];
  const routes=[];
  function add(provider,baseUrl,key,model,name,windowSeconds,maxRequests,priority=10,rpm=null,{parametersB,byokAlias='default',quotaPool=null,unlimited=false}={}){
    // Model size is explicit and reviewed; never infer it from a vendor model ID.
    if(!Number.isFinite(parametersB)||parametersB<20)return;
    if(!ID.test(provider)||!MODEL.test(model)||!integer(windowSeconds,60,86400)||!integer(maxRequests,1,100000))return;
    // Reject providers that cannot sustain consecutive agent turns.
    if(rpm!==null&&!integer(rpm,10,100000))return;
    // A daily allowance is a capacity cap, not a mandatory interval between turns.
    if(rpm===null&&maxRequests*60/windowSeconds<2)return;
    let url;try{url=new URL(baseUrl)}catch{return}
    if(url.protocol!=='https:'||url.username||url.password||url.search||url.hash||url.port||!url.hostname.includes('.'))return;
    routes.push({id:'ext/'+provider+'/'+model,name,free:true,backend:'free-provider',provider,
      baseUrl:url.href.replace(/\/$/,''),key,upstream_model:model,windowSeconds,maxRequests,priority,rpm,
      parametersB,byokAlias,...(quotaPool?{quotaPool}:{}),...(unlimited?{unlimited:true}:{})});
  }
  // Account console verified: Free plan, per-model 30 RPM / 1,000 RPD.
  // Keys live in Gateway BYOK; never supply them to the handset or Worker.
  if(enabled(env.GROQ_FREE_ENABLED)&&enabled(env.A4_GATEWAY_ONLY)&&configured(env,'A4_GATEWAY_TOKEN')){
    for(const model of ['openai/gpt-oss-120b','openai/gpt-oss-20b']){
      add('groq','https://api.groq.com/openai/v1',null,model,'Groq '+model,86400,1000,
        model.endsWith('120b')?100:20,30,{parametersB:model.endsWith('120b')?120:20});
      Object.assign(routes[routes.length-1],{quotaPool:'groq:'+model,nativeTools:true});
    }
  }
  // Reviewed, exact free model selectors. No free-auto router, because it
  // could silently choose an unapproved model.
  if(enabled(env.KEYLESS_FREE_ENABLED)||enabled(env.KILO_FREE_ENABLED))
    add('kilo','https://api.kilo.ai/api/gateway',null,'nvidia/nemotron-3-ultra-550b-a55b:free','Kilo Nemotron 3 Ultra 550B',3600,180,80,null,{parametersB:550,byokAlias:'ai4'});
  if(enabled(env.KEYLESS_FREE_ENABLED)||enabled(env.BLOCKRUN_FREE_ENABLED)){
    add('blockrun','https://blockrun.ai/api/v1',null,'nvidia/nemotron-3.5-lightning','BlockRun Nemotron 3.5 Lightning 30B',3600,270,30,27,{parametersB:30});
    add('blockrun','https://blockrun.ai/api/v1',null,'nvidia/nemotron-3-super-120b','BlockRun Nemotron 3.5 Super VL 120B',3600,270,75,27,{parametersB:120});
  }
  // OpenRouter's :free models share an account-wide 50 RPD / 20 RPM allowance
  // without purchased credits. Never use openrouter/free (arbitrary model).
  if(enabled(env.OPENROUTER_FREE_ENABLED)&&enabled(env.A4_GATEWAY_ONLY)&&configured(env,'A4_GATEWAY_TOKEN')){
    const quota={parametersB:235,byokAlias:'ai4',quotaPool:'openrouter-free'};
    add('openrouter-aggregate','https://openrouter.ai/api/v1',null,
      'qwen/qwen3-235b-a22b-2507:free','OpenRouter Qwen3 235B free',86400,50,70,20,quota);
    add('openrouter-aggregate','https://openrouter.ai/api/v1',null,
      'meta-llama/llama-3.3-70b-instruct:free','OpenRouter Llama 3.3 70B free',86400,50,60,20,
      {...quota,parametersB:70});
  }
  if(enabled(env.STRATA_FREE_ENABLED)&&configured(env,'STRATA_API_KEY')){
    add('strata','https://strata.internal/v1','STRATA_API_KEY',
      'qwen4-35b-a3b-ud-iq2_xxs','DOMINION Strata GPU �� Qwen4 35B',86400,20,90,10,
      {parametersB:35,byokAlias:'default',quotaPool:'strata:qwen4',unlimited:true});
  }
  // Arbitrary JSON routes and paid models are never accepted.
  return routes;
}
const canonicalModel=id=>typeof id==='string'?id.toLowerCase().replace(/:free$/,''):'';
export function approvedResponseModel(route,id){
  const expected=canonicalModel(route.upstream_model),actual=canonicalModel(id);
  return Boolean(actual)&&(actual===expected||
    (expected==='nvidia/nemotron-3-super-120b'&&actual==='nvidia/nemotron-3.5-super-vl'));
}
export function providerWindow(route,now=Date.now()){
  const seconds=Math.floor(now/1000);
  return ns+(route.quotaPool||route.provider)+':'+route.windowSeconds+':'+Math.floor(seconds/route.windowSeconds);
}
const coolKey=route=>ns+(route.quotaPool||route.provider)+':cooldown';
function limits(route,now){
  if(route.unlimited)return [];
  const rows=[[providerWindow(route,now),route.maxRequests]];
  if(route.rpm&&route.windowSeconds!==60)rows.push([providerWindow({...route,windowSeconds:60},now),route.rpm]);
  else if(route.rpm)rows[0][1]=Math.min(route.rpm,route.maxRequests);
  return rows;
}
// One SQL statement checks cooldown and all quota windows, then reserves all
// or none. D1 serializes the write; parallel requests cannot oversubscribe.
export async function reserveProvider(env,route,now=Date.now()){
  if(route.unlimited)return true;
  const rows=limits(route,now);
  const sql='WITH caps(k,cap) AS (VALUES '+rows.map(()=>'(?,?)').join(',')+
    ') INSERT INTO free_quota(account_day,used) SELECT k,1 FROM caps WHERE NOT EXISTS (SELECT 1 FROM caps c JOIN free_quota q ON q.account_day=c.k WHERE q.used>=c.cap) AND NOT EXISTS (SELECT 1 FROM free_quota WHERE account_day=? AND used>?) ON CONFLICT(account_day) DO UPDATE SET used=used+1 RETURNING used';
  return !!await env.DB.prepare(sql).bind(...rows.flat(),coolKey(route),Math.floor(now/1000)).first();
}
export async function providerHeadroom(env,route,now=Date.now()){
  if(route.unlimited)return 1;
  const rows=limits(route,now);
  const keys=rows.map(x=>x[0]);
  const q=await env.DB.prepare('SELECT account_day,used FROM free_quota WHERE account_day IN ('+[...keys,coolKey(route)].map(()=>'?').join(',')+')').bind(...keys,coolKey(route)).all();
  const values=new Map((q.results||[]).map(x=>[x.account_day,Number(x.used)]));
  if((values.get(coolKey(route))||0)>Math.floor(now/1000))return 0;
  return Math.min(...rows.map(([k,cap])=>Math.max(0,1-(values.get(k)||0)/cap)));
}
const metrics=new Map(), lastUsed=new Map();
let rotationCounter=0;
export function noteProviderAttempt(route){lastUsed.set(route.quotaPool||route.provider,++rotationCounter);if(lastUsed.size>512)lastUsed.delete(lastUsed.keys().next().value);}
function remember(route,firstMs,completionTokens=null,durationMs=null){
  const old=metrics.get(route.id);
  const ewma=(a,b)=>a==null?b:a*0.7+b*0.3;
  const tps=Number.isFinite(completionTokens)&&completionTokens>0&&durationMs>0?1000*completionTokens/durationMs:null;
  metrics.set(route.id,{firstMs:ewma(old?.firstMs,firstMs),tps:tps==null?(old?.tps??null):ewma(old?.tps,tps),at:Date.now()});
  if(metrics.size>512)metrics.delete(metrics.keys().next().value);
}
export function providerMetric(id){const m=metrics.get(id);return m&&Date.now()-m.at<3600000?m:null;}
export async function orderProviders(env,routes,stickyId){
  const ready=[],now=Date.now(),values=new Map();
  const external=routes.filter(r=>r.backend==='free-provider');
  const keys=[...new Set(external.flatMap(r=>[...limits(r,now).map(x=>x[0]),coolKey(r)]))];
  // D1 has a bound-variable limit; bulk reads avoid one subrequest per model.
  try{
    for(let i=0;i<keys.length;i+=80){
      const group=keys.slice(i,i+80);
      const q=await env.DB.prepare('SELECT account_day,used FROM free_quota WHERE account_day IN ('+group.map(()=>'?').join(',')+')').bind(...group).all();
      for(const x of q.results||[])values.set(x.account_day,Number(x.used));
    }
  }catch{return routes.filter(r=>r.backend!=='free-provider')}
  for(const r of routes){
    if(r.backend!=='free-provider'){ready.push({r,headroom:1,score:0});continue;}
    if((values.get(coolKey(r))||0)>Math.floor(now/1000))continue;
    const headroom=Math.min(...limits(r,now).map(([k,cap])=>Math.max(0,1-(values.get(k)||0)/cap)));
    if(headroom<=0)continue;
    const m=providerMetric(r.id);
    const score=10000-(m?.firstMs??2500)-1500*(1-headroom)+(m?.tps??0)*5+
      (r.id===stickyId&&headroom>0.1?1500:0);
    ready.push({r,headroom,score});
  }
  // Always exhaust the largest approved free model first, then descend to
  // smaller models. Latency, sticky conversations and round-robin are only
  // tie breakers: they must never promote a smaller model above a larger one.
  const modelSize=x=>Number.isFinite(x.r.parametersB)?x.r.parametersB:0;
  return ready.sort((a,b)=>Number(b.r.backend==='free-provider')-Number(a.r.backend==='free-provider')||
    modelSize(b)-modelSize(a)||
    Number(b.r.nativeTools===true)-Number(a.r.nativeTools===true)||
    Number(b.r.priority||0)-Number(a.r.priority||0)||
    b.score-a.score||b.headroom-a.headroom||
    (lastUsed.get(a.r.quotaPool||a.r.provider)||0)-(lastUsed.get(b.r.quotaPool||b.r.provider)||0))
    .map(x=>x.r);
}
export function cooldownSeconds(status,retryAfter,now=Date.now()){
  if(status===429){
    const n=retryAfter==null?NaN:Number(retryAfter);
    const date=retryAfter==null?NaN:Date.parse(retryAfter);
    const wait=Number.isFinite(n)?n:Number.isFinite(date)?Math.ceil((date-now)/1000):60;
    return Math.max(10,Math.min(86400,wait));
  }
  if([401,402,403,404,410].includes(status))return 3600;
  return status>=500?30:0;
}
async function recordCooldown(env,route,status,retryAfter,now=Date.now()){
  const seconds=cooldownSeconds(status,retryAfter,now);
  if(seconds)await env.DB.prepare('INSERT INTO free_quota(account_day,used) VALUES(?,?) ON CONFLICT(account_day) DO UPDATE SET used=MAX(used,excluded.used)')
    .bind(coolKey(route),Math.floor(now/1000)+seconds).run();
}
// SSE parser preserves original frames, accepts CRLF, and bounds pending
// input. No retry or model splice after the first visible token.
async function* frames(reader){
  const decoder=new TextDecoder();
  let pending='';
  try{
    while(true){
      const {value,done}=await reader.read();
      pending+=done?decoder.decode():decoder.decode(value,{stream:true});
      if(pending.length>262144)throw Error('SSE frame too large');
      let match;
      while((match=/\r?\n\r?\n/.exec(pending))){
        const frame=pending.slice(0,match.index);
        pending=pending.slice(match.index+match[0].length);
        yield frame;
      }
      if(done){if(pending.trim())throw Error('Truncated SSE frame');return;}
    }
  }finally{try{await reader.cancel()}catch{}}
}
function parseFrame(frame,toolStreaming=false){
  const raw=frame.split(/\r?\n/).filter(x=>x.startsWith('data:')).map(x=>x.slice(5).trimStart()).join('\n');
  if(!raw)return null;
  if(raw==='[DONE]')return {done:true};
  const data=JSON.parse(raw);
  if(data?.error||data?.choices?.some(c=>c.finish_reason==='error'))throw Error('Upstream stream error');
  return {data,content:data?.choices?.some(c=>typeof c.delta?.content==='string'&&c.delta.content.length>0||
    toolStreaming&&Array.isArray(c.delta?.tool_calls)&&c.delta.tool_calls.length>0)};
}
const encode=new TextEncoder();
function deadlineNext(iterator,ms,abort){
  let timer;
  return Promise.race([iterator.next(),new Promise((_,reject)=>{timer=setTimeout(()=>{abort.abort();reject(Error('First token timeout'))},ms)})]).finally(()=>clearTimeout(timer));
}
async function openStream(response,route,clock,started,firstTimeout,abort,toolStreaming=false){
  if(!response.body)throw Error('Missing stream');
  const iterator=frames(response.body.getReader());
  let prefix=[],first=null,firstParsed=null;
  try{
    while(true){
      const left=firstTimeout-(clock()-started);
      if(left<=0)throw Error('First token timeout');
      const item=await deadlineNext(iterator,left,abort);
      if(item.done)throw Error('Empty stream');
      const parsed=parseFrame(item.value,toolStreaming);
      if(parsed?.done)throw Error('Empty stream');
      // Discard pre-token keepalive/role/reasoning frames; only publish valid content.
      if(parsed?.data?.model&&!approvedResponseModel(route,parsed.data.model))throw Error('Unapproved upstream model');
      if(!parsed?.content)continue;
      if(!approvedResponseModel(route,parsed.data?.model))throw Error('Missing or unapproved model identity');
      first=clock();firstParsed=parsed;prefix.push(item.value);break;
    }
  }catch(e){abort.abort();void iterator.return().catch(()=>{});throw e;}
  remember(route,first-started);
  let closed=false,finished=!!firstParsed?.data?.choices?.some(c=>c.finish_reason&&c.finish_reason!=='error'),tokens=firstParsed?.data?.usage?.completion_tokens??null;
  const stream=new ReadableStream({
    async pull(controller){
      try{
        if(prefix.length){controller.enqueue(encode.encode(prefix.shift()+'\n\n'));return;}
        const item=await iterator.next();
        if(item.done){if(!finished)throw Error('Stream ended without completion');closed=true;controller.close();return;}
        const parsed=parseFrame(item.value,toolStreaming);
        if(parsed?.data?.model&&!approvedResponseModel(route,parsed.data.model))throw Error('Upstream model changed');
        if(Number.isFinite(parsed?.data?.usage?.completion_tokens))tokens=parsed.data.usage.completion_tokens;
        if(parsed?.data?.choices?.some(c=>c.finish_reason&&c.finish_reason!=='error'))finished=true;
        if(parsed?.done){finished=true;remember(route,first-started,tokens,Math.max(1,clock()-first));controller.enqueue(encode.encode('data: [DONE]\n\n'));closed=true;controller.close();void iterator.return().catch(()=>{});return;}
        controller.enqueue(encode.encode(item.value+'\n\n'));
      }catch(e){closed=true;abort.abort();void iterator.return().catch(()=>{});controller.error(e);}
    },
    cancel(){if(!closed){closed=true;abort.abort();void iterator.return().catch(()=>{});}}
  });
  return stream;
}
export async function callFreeProvider(env,route,body,{fetcher=fetch,clock=Date.now,firstTimeout=12000}={}){
  const gatewayOnly=enabled(env.A4_GATEWAY_ONLY),strata=route.provider==='strata';
  let endpoint=route.baseUrl+'/chat/completions';
  const gatewayHeaders={};
  if(strata){
    if(!env.STRATA||!configured(env,'STRATA_API_KEY'))return {ok:false,status:503,reason:'strata_vpc_not_configured'};
    endpoint='http://127.0.0.1:8080/v1/chat/completions';
    fetcher=(url,init)=>env.STRATA.fetch(new Request(url,init));
  }else if(gatewayOnly){
    const account=String(env.A4_GATEWAY_ACCOUNT_ID||''),gateway=String(env.A4_GATEWAY_ID||'');
    if(!/^[a-f0-9]{32}$/.test(account)||!ID.test(gateway)||!configured(env,'A4_GATEWAY_TOKEN'))
      return {ok:false,status:503,reason:'gateway_not_configured'};
    // Only the reviewed free-provider registry can select a passthrough target.
    // Provider-native custom routes cannot choose Unified Billing models.
    if(!['kilo','blockrun','groq','openrouter-aggregate'].includes(route.provider))return {ok:false,status:503,reason:'gateway_provider_not_approved'};
    if(route.provider==='openrouter-aggregate'&&!route.upstream_model.endsWith(':free'))
      return {ok:false,status:503,reason:'paid_model_not_approved'};
    endpoint='https://gateway.ai.cloudflare.com/v1/'+account+'/'+gateway+'/'+(route.provider==='groq'?'groq':'custom-'+route.provider)+'/chat/completions';
    Object.assign(gatewayHeaders,{
      'cf-aig-authorization':'Bearer '+env.A4_GATEWAY_TOKEN,
      'cf-aig-no-wholesale':'true',
      'cf-aig-byok-alias':route.byokAlias||'default',
      'cf-aig-skip-cache':'true',
      'cf-aig-collect-log':'false'
    });
  }
  if(!await reserveProvider(env,route,clock()))return {ok:false,status:503,reason:'quota_or_cooldown'};
  noteProviderAttempt(route);
  const headers={'content-type':'application/json','accept':body.stream?'text/event-stream':'application/json',...gatewayHeaders};
  if(route.key)headers.authorization='Bearer '+env[route.key];
  const abort=new AbortController(),started=clock();
  const firstTimer=setTimeout(()=>abort.abort(),firstTimeout);
  try{
    const response=await fetcher(endpoint,{
      // Workers before fetch_redirect_error reject redirect:'error' before any
      // network request. Manual mode preserves the same no-follow boundary;
      // every 3xx is rejected below, without forwarding Gateway credentials.
      method:'POST',headers,redirect:'manual',signal:AbortSignal.any([abort.signal,AbortSignal.timeout(body.stream?120000:firstTimeout)]),
      body:JSON.stringify({model:route.upstream_model,messages:body.messages,
        max_tokens:Math.min(2048,body.max_tokens||1024),stream:body.stream===true,
        ...(route.provider==='groq'?{reasoning_effort:'low',include_reasoning:false}:{}),
        ...(route.nativeTools&&body.tools?.length?{tools:body.tools,tool_choice:body.tool_choice==='none'?'none':'auto',parallel_tool_calls:false}:{})})
    });
    if(!response.ok){
      await recordCooldown(env,route,response.status,response.headers.get('retry-after'),clock());
      await response.body?.cancel();
      console.warn('free_provider_http',route.provider,route.upstream_model,response.status);
      return {ok:false,status:502,reason:'upstream_http',upstreamStatus:response.status};
    }
    const type=response.headers.get('content-type')||'';
    if(body.stream===true&&type.includes('text/event-stream')){
      const stream=await openStream(response,route,clock,started,firstTimeout,abort,route.nativeTools&&body.tools?.length>0);
      clearTimeout(firstTimer);
      return {ok:true,stream};
    }
    if(!type.includes('json')){await response.body?.cancel();throw Error('Unexpected upstream content type');}
    const raw=await response.text();
    if(raw.length>256000)throw Error('Oversized response');
    const data=JSON.parse(raw);
    if(!approvedResponseModel(route,data?.model))throw Error('Missing or unapproved upstream model identity');
    const choice=data?.choices?.[0];
    const proposed=route.nativeTools&&body.tools?.length&&Array.isArray(choice?.message?.tool_calls)&&choice.message.tool_calls.length>0;
    if(data?.error||(!proposed&&(typeof choice?.message?.content!=='string'||!choice.message.content.trim()))||
      choice.finish_reason==='error')throw Error('Invalid upstream completion');
    // Nonstream responses measure full completion latency, not TTFT.
    remember(route,clock()-started);
    return {ok:true,data};
  }catch(error){
    // Do not log provider response bodies, credentials or user messages.
    const known=['Unexpected upstream content type','Oversized response','Missing or unapproved upstream model identity','Invalid upstream completion','First token timeout','Empty stream','Upstream stream error'];
    const reason=abort.signal.aborted||error?.name==='TimeoutError'||error?.name==='AbortError'?'timeout':known.includes(error?.message)?error.message:'transport_or_protocol';
    abort.abort();
    await recordCooldown(env,route,503,null,clock());
    console.warn('free_provider_failure',route.provider,route.upstream_model,reason,
      ['TypeError','Error','TimeoutError','AbortError','SyntaxError'].includes(error?.name)?error.name:'upstream_error');
    return {ok:false,status:502,reason};
  }finally{clearTimeout(firstTimer);}
}

// Direct port of branch2 2a3ce003 translation.rs.
const fail=(status,message)=>{throw Object.assign(Error(message),{status})}
export const translationConfig=()=>({target:'ko',provider:'google'})
export async function translateText(body,{fetcher=fetch}={}){
 const text=typeof body.text==='string'?body.text.trim():'',target=typeof body.target==='string'?body.target:'ko'
 if(Array.from(text).length>5000)fail(400,'번역할 텍스트를 5,000자 이하로 선택하세요.')
 if(!/^[A-Za-z-]{1,20}$/.test(target))fail(400,'번역 대상 언어가 올바르지 않습니다.')
 if(!text||!/\p{L}/u.test(text))return {text}
 const url=new URL('https://translate.googleapis.com/translate_a/single')
 url.search=new URLSearchParams({client:'gtx',sl:'auto',tl:target,dt:'t',q:text}).toString()
 let r
 try{r=await fetcher(url,{signal:AbortSignal.timeout(20000),redirect:'error'})}catch{fail(502,'번역 서버에 연결할 수 없습니다.')}
 if(!r.ok||!r.body)fail(502,'번역 서버에 연결할 수 없습니다.')
 let result
 try{
  const chunks=[];let size=0
  for await(const chunk of r.body){size+=chunk.length;if(size>1024*1024)throw Error('response limit');chunks.push(chunk)}
  result=JSON.parse(Buffer.concat(chunks).toString('utf8'))
 }catch{fail(502,'번역 응답을 읽지 못했습니다.')}
 const translated=Array.isArray(result?.[0])?result[0].map(row=>typeof row?.[0]==='string'?row[0]:'').join(''):''
 if(!translated)fail(502,'번역 결과가 비어 있습니다.')
 return {text:translated}
}

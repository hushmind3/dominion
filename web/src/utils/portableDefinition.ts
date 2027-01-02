export type Kind='assistant'|'skill'
export const maxBytes=256*1024

// Rebuild from an allowlist on BOTH boundaries. Never spread imported data into an API request.
export function definition(input:unknown,kind:Kind){
 const fail=()=>{throw new Error('Invalid DOMINION '+kind+' file / 공유 파일 형식이나 내용을 확인하세요.')}
 if(!input||typeof input!=='object'||Array.isArray(input))return fail()
 const data=input as Record<string,unknown>
 if(data.format!=='dominion/v1'||data.kind!==kind)return fail()
 const {name,instructions}=data
 if(typeof name!=='string'||!name.trim()||name.length>120||/[\r\n]/.test(name))return fail()
 if(typeof instructions!=='string'||!instructions.trim()||instructions.length>48000||instructions.includes('\0'))return fail()
 if(/(?:\bBearer\s+\S{8,}|\bsk-[\w-]{16,}|-----BEGIN [^\n]*PRIVATE KEY-----|(?:api[_-]?key|password|access_token)\s*[:=]\s*\S{6,})/i.test(name+' '+instructions)){
  throw new Error('Remove credentials first / 인증 정보를 제거하세요.')
 }
 return {format:'dominion/v1',kind,name:name.trim(),instructions}
}

export function downloadDefinition(kind:Kind,name='',instructions=''){
 const data=definition({format:'dominion/v1',kind,name,instructions},kind)
 const file=new Blob([JSON.stringify(data,null,2)],{type:'application/json'})
 if(file.size>maxBytes)throw new Error('File exceeds 256 KiB')
 const url=URL.createObjectURL(file)
 const link=document.createElement('a')
 link.href=url
 link.download='dominion-'+kind+'.json'
 try{link.click()}finally{setTimeout(()=>URL.revokeObjectURL(url),1000)}
}

export async function readDefinition(file:File,kind:Kind){
 if(file.size>maxBytes)throw new Error('File exceeds 256 KiB')
 return definition(JSON.parse(await file.text()),kind)
}

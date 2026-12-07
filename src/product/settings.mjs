// Product owner identity; native Pi settings remain in Pi.
import {DatabaseSync} from 'node:sqlite'
const fail=(status,message)=>{throw Object.assign(Error(message),{status})}
export function openSettings(filename){
 const db=new DatabaseSync(filename);db.exec('PRAGMA busy_timeout=5000; CREATE TABLE IF NOT EXISTS product_settings(id TEXT PRIMARY KEY,body TEXT NOT NULL)')
 const read=(id,fallback)=>{const row=db.prepare('SELECT body FROM product_settings WHERE id=?').get(id);return row?JSON.parse(row.body):fallback}
 const write=(id,value)=>{db.prepare('INSERT INTO product_settings VALUES(?,?) ON CONFLICT(id) DO UPDATE SET body=excluded.body').run(id,JSON.stringify(value));return value}
 function saveOwner(body){
  const name=typeof body.name==='string'?body.name.trim():'',avatar=body.avatar
  if(!name||Array.from(name).length>60||typeof avatar!=='string')fail(400,'사용자 이름은 1~60자, 아바타는 문자열이어야 합니다.')
  if(avatar){const m=/^data:image\/(png|jpeg|webp);base64,([A-Za-z0-9+/=]+)$/.exec(avatar);if(!m||m[2].length>1500000)fail(400,'이미지 형식 오류')
   const b=Buffer.from(m[2],'base64');const valid=m[1]==='png'?b.subarray(0,8).equals(Buffer.from([137,80,78,71,13,10,26,10])):m[1]==='jpeg'?b.subarray(0,3).equals(Buffer.from([255,216,255])):b.subarray(0,4).toString()==='RIFF'&&b.subarray(8,12).toString()==='WEBP'
   if(!valid||b.length>1048576||b.toString('base64')!==m[2])fail(400,'이미지 원본 형식 또는 크기 오류')
  }
  return write('owner',{id:'global',name,avatar,updatedAt:new Date().toISOString()})
 }
 return {owner:()=>read('owner',{id:'global',name:'나',avatar:'',updatedAt:null}),saveOwner,close:()=>db.close()}
}

import {parseArgs} from 'node:util'
import {readFileSync,realpathSync} from 'node:fs'
import {join,resolve} from 'node:path'
import {migrateRust} from '../src/product/migrate-rust.mjs'
import {createPiProductClient} from '../src/product/pi-run.mjs'

const {values}=parseArgs({options:{source:{type:'string'},profile:{type:'string'},mapping:{type:'string'},apply:{type:'boolean',default:false},help:{type:'boolean',default:false}}})
if(values.help||!values.source||!values.profile||!values.mapping){
 console.log('node scripts/migrate-rust-product.mjs --source <Rust dominion.sqlite> --profile <Pi agent dir> --mapping <JSON> [--apply]')
 console.log('기본은 읽기 전용 미리보기입니다. DOMINION을 종료하고 원본 DB 백업과 매핑을 준비한 뒤 --apply를 실행하세요.')
 console.log('매핑 예: {"sourceId":"legacy-backup-1","importRooms":true,"cwd":"/absolute/workspace","agents":{"old-agent":"global:agent-name"},"activateGlobalMemories":false}')
 process.exitCode=values.help?0:2
}else{
 const mapping=JSON.parse(readFileSync(values.mapping,'utf8')),profile=resolve(values.profile)
 // The selected Pi profile's own directory must match the running backend
 // when importing room identities. Never infer or overwrite another profile.
 let catalog
 if(values.apply&&mapping.importRooms===true){
  if(!process.env.PI_CODING_AGENT_DIR||realpathSync(process.env.PI_CODING_AGENT_DIR)!==realpathSync(profile))throw Error('PI_CODING_AGENT_DIR를 대상 프로필로 명시하세요. 해당 Pi Web의 프로필 목록을 확인합니다.')
  const pi=createPiProductClient(),cwd=await pi.cwd(mapping.cwd)
  if(cwd!==mapping.cwd)throw Error('검증된 절대 작업 폴더 경로로 매핑 파일을 변경하세요: '+cwd)
  catalog=await pi.catalog(cwd)
 }
 console.log(JSON.stringify(migrateRust({source:resolve(values.source),destination:join(profile,'dominion-product.sqlite'),mapping,apply:values.apply,catalog}),null,2))
}

// A market install lands as one bundle: skill records plus any bundled
// MCP servers, each stamped with the sourceRepo/sourcePath it came from.
// Removal covers exactly that bundle through the same owner-guarded
// collection deletes the skill/MCP screens use, so install and delete
// stay symmetric and a reloaded screen still knows what is installed.
import {del} from '../../../api'

export type BundleRecord={id:string;name?:string;sourceRepo?:string;sourcePath?:string}

export const bundleRecords=(records:BundleRecord[],repo:string,path='')=>
 records.filter(record=>record.sourceRepo?.toLowerCase()===repo.toLowerCase()
  &&(record.sourcePath||'')===path)

export async function removeBundle(skills:BundleRecord[],servers:BundleRecord[],repo:string,path=''){
 const skillRows=bundleRecords(skills,repo,path)
 const serverRows=bundleRecords(servers,repo,path)
 for(const record of skillRows)await del('/api/skills/'+encodeURIComponent(record.id))
 for(const record of serverRows)await del('/api/mcp/'+encodeURIComponent(record.id))
 return skillRows.length+serverRows.length
}

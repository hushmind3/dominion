import {test} from 'node:test'
import assert from 'node:assert/strict'
import {catalogSourceAdapters,localCatalogItems} from '../src/pages/extensions/catalog/sourceAdapters.ts'

const context=()=>({
 hosts:[{id:'host1',name:'Service host',packageName:'host:server',installed:true,enabled:true}],
 remoteItems:[{name:'remote:one',displayName:'Remote',host:{id:'host2',name:'Other',installed:true,enabled:true}}],
 installedConnections:[{id:'saved',name:'alpha',url:'https://saved.test/mcp',enabled:false}],
 mcpConnections:[{name:'alpha',url:'https://registry.test/mcp'},{name:'beta',url:'https://new.test/mcp'}],
 other:'integrations',
 nativeTools:[{id:'n1',name:'workspace_read',description:'Read',namespace:'builtin'},{id:'x1',name:'external',description:'Not built-in',namespace:'mcp'}],
 apps:[{id:'app1',manifest:{name:'My SDK',version:'1.0.0',description:'SDK app'},enabled:true}],
 channels:[{id:'telegram',name:'Telegram',description:'Messenger',available:true},{id:'disabled',name:'Unavailable',description:'Inactive',available:false}],
 channelBindings:[{kind:'telegram',enabled:true}],
 packages:[{id:'newpack',revision:'0123456789ab',enabled:true,manifest:{name:'New package',version:'1.0.0',description:'Installable tool',tools:[{name:'echo',description:'Echo value'}]}}],
})
test('each extension family contributes catalog entries without the page knowing its backend',()=>{
 const entries=localCatalogItems(context())
 assert.deepEqual(entries.map(row=>row.name),['host:server','mcp:alpha','mcp:beta','sdk:app1','channel:telegram','package:newpack','native:dominion'])
 assert.equal(new Set(entries.map(row=>row.name)).size,entries.length)
 assert.equal(entries.find(row=>row.name==='mcp:alpha')?.connection?.url,'https://saved.test/mcp')
 assert.equal(entries.find(row=>row.name==='mcp:alpha')?.installed,true)
 assert.equal(entries.find(row=>row.name==='mcp:alpha')?.enabled,false)
 assert.equal(entries.find(row=>row.name==='mcp:beta')?.installed,false)
 assert.equal(entries.find(row=>row.name==='sdk:app1')?.appId,'app1')
 assert.equal(entries.find(row=>row.name==='channel:telegram')?.enabled,true)
 assert.deepEqual(entries.find(row=>row.name==='native:dominion')?.nativeTools?.map(item=>item.name),['workspace_read'])
})
test('catalog source contracts have independent stable IDs',()=>{
 assert.deepEqual(catalogSourceAdapters.map(source=>source.id),['openclaw','mcp','sdk-app','channels','packages','native'])
 assert.equal(localCatalogItems(context()).find(row=>row.packageId==='newpack')?.packageRevision,'0123456789ab')
})

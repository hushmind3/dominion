/** Deep links and browser history for the Connections workspace. */
export type ConnectionSection='channels'|'quick-connect'|'accounts'|'market'|'installed'|'skills'|'skill-market'|'plugins'|'capabilities'
const valid=new Set<ConnectionSection>(['channels','quick-connect','accounts','market','installed','skills','skill-market','plugins','capabilities'])
export function connectionSectionFromHash(hash:string):ConnectionSection{
 const [path,query='']=hash.replace(/^#\/?/,'').split('?')
 if(path!=='connections')return 'channels'
 const requested=new URLSearchParams(query).get('section') as ConnectionSection|null
 return requested&&valid.has(requested)?requested:'channels'
}
export function connectionSectionHref(section:ConnectionSection):string{
 return section==='channels'?'#/connections':'#/connections?section='+encodeURIComponent(section)
}

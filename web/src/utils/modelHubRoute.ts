import type {Tab} from '../features/models/catalog'

/** Shared entry to the existing local runtime installer; no duplicate installer. */
export const localRuntimeSetupHref = '#/models?tab=local&view=import'

const tabs=new Set<Tab>(['providers','cloud','connect','free','catalog','local','huggingface','oauth'])
export const modelHubTabHref=(tab:Tab)=>tab==='providers'?'#/models':'#/models?tab='+encodeURIComponent(tab)

/** Validate the hash parameters before using them as a Model Hub landing view. */
export function modelHubLanding(hash: string): {
  tab: Tab
  localView: 'installed' | 'search' | 'import'
} {
  const [pathname,query=''] = hash.replace(/^#\/?/, '').split('?')
  if(pathname !== 'models')return {tab:'providers',localView:'installed'}
  const params=new URLSearchParams(query)
  const requested=params.get('tab') as Tab|null
  const tab=requested&&tabs.has(requested)?requested:'providers'
  const view=params.get('view')
  return {
    tab,
    localView:tab==='local'&&(view==='import'||view==='search')?view:'installed',
  }
}

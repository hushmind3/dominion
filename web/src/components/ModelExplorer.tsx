import {useModelExplorer} from './model-explorer/useModelExplorer'
import {ModelExplorerView} from './model-explorer/ModelExplorerView'

/** Thin public surface: logic and storefront are replaceable independently. */
export function ModelExplorer({initialView='installed',hideNavigation=false}:{initialView?:'installed'|'search'|'import';hideNavigation?:boolean}={}){
 const controller=useModelExplorer({initialView,hideNavigation})
 return <ModelExplorerView controller={controller}/>
}

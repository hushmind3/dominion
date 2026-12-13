import {
 Activity,BookOpen,Bot,Box,Brain,CalendarDays,ChartNoAxesCombined,CodeXml,Database,
 Files,GitBranch,Globe,Inbox,ListChecks,ListTodo,Megaphone,MessageCircle,MessageSquare,
 Mic,Monitor,Package,Palette,Plug,Search,Server,Settings2,Shapes,Shield,WalletCards,
 Workflow,Wrench,Zap,
} from 'lucide-react'

/** Registry category icon names (from the catalog API) mapped to lucide icons. */
const CATEGORY_ICONS={
 activity:Activity,
 zap:Zap,
 'list-checks':ListChecks,
 shapes:Shapes,
 'settings-2':Settings2,
 'book-open':BookOpen,
 brain:Brain,
 bot:Bot,
 database:Database,
 'git-branch':GitBranch,
 globe:Globe,
 'message-circle':MessageCircle,
 'message-square':MessageSquare,
 mic:Mic,
 monitor:Monitor,
 package:Package,
 palette:Palette,
 shield:Shield,
 wrench:Wrench,
 plug:Plug,
 'code-xml':CodeXml,
 server:Server,
 files:Files,
 inbox:Inbox,
 'list-todo':ListTodo,
 'calendar-days':CalendarDays,
 'wallet-cards':WalletCards,
 megaphone:Megaphone,
 'chart-no-axes-combined':ChartNoAxesCombined,
 workflow:Workflow,
 search:Search,
} as const

export function CategoryIcon({icon}:{icon?:string}){
 const Icon=(icon&&Object.hasOwn(CATEGORY_ICONS,icon)
  ?CATEGORY_ICONS[icon as keyof typeof CATEGORY_ICONS]
  :Box)
 return <Icon size={20} aria-hidden="true"/>
}

import React,{forwardRef} from 'react'
const focus='focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand focus-visible:ring-offset-1'
const field='w-full min-w-0 rounded-xl border border-divider-strong bg-surface px-3.5 py-2.5 text-ui-sm text-ink-deep placeholder:text-muted-placeholder transition-colors hover:border-divider-warm focus:border-brand focus:outline-none focus:ring-4 focus:ring-brand/10 disabled:cursor-not-allowed disabled:bg-surface-warm disabled:opacity-70'
export type ButtonProps=React.ButtonHTMLAttributes<HTMLButtonElement>&{variant?:'primary'|'secondary'|'ghost'|'danger'|'bare';size?:'default'|'sm'|'icon'}
export const Button=forwardRef<HTMLButtonElement,ButtonProps>(function Button({className='',variant='secondary',size='default',type='button',...props},ref){
 const tones={primary:'border-brand bg-brand text-white shadow-action hover:bg-brand-hover',secondary:'border-divider-strong bg-surface text-ink-soft hover:bg-surface-hover',ghost:'border-transparent bg-transparent text-muted-strong hover:bg-surface-warm',danger:'border-status-danger/30 bg-status-danger-surface text-status-danger hover:bg-status-danger-surface',bare:''}
 const isIcon=size==='icon'||/\b(icon-button|mobile-close)\b/.test(className)
 const base=variant==='bare'?'':isIcon?'inline-flex size-9 shrink-0 items-center justify-center rounded-xl border border-transparent':size==='sm'?'inline-flex min-h-8 items-center justify-center gap-1.5 rounded-lg border px-3 py-1.5 text-ui-xs font-semibold':'inline-flex min-h-9 items-center justify-center gap-1.5 rounded-xl border px-3.5 py-2 text-ui-sm font-semibold'
 return <button ref={ref} type={type} className={[base,!isIcon&&tones[variant],focus,'transition-colors disabled:pointer-events-none disabled:opacity-45',className].filter(Boolean).join(' ')} {...props}/>
})
export const TextInput=forwardRef<HTMLInputElement,React.InputHTMLAttributes<HTMLInputElement>>(function TextInput({className='',type='text',...props},ref){const special=['checkbox','radio','range','color','file','hidden'].includes(type);return <input ref={ref} type={type} className={[!special&&field,className].filter(Boolean).join(' ')} {...props}/>})
export const TextArea=forwardRef<HTMLTextAreaElement,React.TextareaHTMLAttributes<HTMLTextAreaElement>>(function TextArea({className='',...props},ref){return <textarea ref={ref} className={[field,'min-h-20 resize-y',className].join(' ')} {...props}/>})
export const SelectInput=forwardRef<HTMLSelectElement,React.SelectHTMLAttributes<HTMLSelectElement>>(function SelectInput({className='',...props},ref){return <select ref={ref} className={[field,'cursor-pointer',className].join(' ')} {...props}/>})
// Consumer settings never ask for typed numbers (loop14): the operator
// picks a named preset and the system maps it to a value.
export function PresetChoice({options,value,onChange,ariaLabel,disabled}:{
 options:Array<{value:string;label:string}>;value:string;
 onChange:(value:string)=>void;ariaLabel?:string;disabled?:boolean}){
 return <div role="group" aria-label={ariaLabel} className="flex flex-wrap gap-1.5">
  {options.map(option=><Button key={option.value} size="sm" type="button"
   variant={value===option.value?'primary':'secondary'} disabled={disabled}
   aria-pressed={value===option.value}
   onClick={()=>onChange(option.value)}>{option.label}</Button>)}
 </div>
}
export const DataTable=forwardRef<HTMLTableElement,React.TableHTMLAttributes<HTMLTableElement>>(function DataTable({className='',...props},ref){return <table ref={ref} className={['w-full border-collapse text-left text-ui-xs text-ink-soft',className].join(' ')} {...props}/>})
export function PageContainer({children,className=''}:{children:React.ReactNode;className?:string}){return <div className={['w-full min-w-0 px-4 py-5 lg:py-6',className].join(' ')}>{children}</div>}

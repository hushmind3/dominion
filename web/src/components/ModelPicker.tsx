import {useEffect, useId, useLayoutEffect, useMemo, useRef, useState} from 'react'
import {createPortal} from 'react-dom'
import {Check, ChevronDown, LoaderCircle, RefreshCw, Search, X} from 'lucide-react'
import {useProviderModels} from '../hooks/useProviderModels'
import {isFreeModel} from '../utils/modelFree'
import {useAnchoredPanel} from '../hooks/useAnchoredPanel'
import {t,useLocale} from '../i18n'
import {tx} from '../i18n/uiExtra'

type Catalogue = ReturnType<typeof useProviderModels>

type Props = {
  providerId: string
  value: string
  onChange: (value: string) => void
  placeholder?: string
  className?: string
  disabled?: boolean
  catalogue?: Catalogue
  ariaLabel?: string
}

export function ModelPicker({
  providerId,
  value,
  onChange,
  placeholder = t('picker.placeholder'),
  className = '',
  disabled = false,
  ariaLabel = t('picker.placeholder'),
  catalogue,
}: Props) {
  useLocale()
  const [open, setOpen] = useState(false)
  const [query, setQuery] = useState('')
  const [active, setActive] = useState(-1)
  const listId = useId()
  const list = useRef<HTMLDivElement>(null)
  const highlighted = useRef<HTMLButtonElement>(null)
  const [freeOnly, setFreeOnly] = useState(false)
  const ownCatalogue = useProviderModels(catalogue ? '' : providerId)
  const {value: models, loading, error} = catalogue ?? ownCatalogue
  const visible = open && !!providerId && !disabled
  const {trigger, panel, position} = useAnchoredPanel(visible, () => setOpen(false), 340, 'bottom', true)
  const search = useRef<HTMLInputElement>(null)

  useEffect(() => {
    if (visible && position) search.current?.focus({preventScroll: true})
  }, [visible, Boolean(position)])
  useEffect(() => {
    setOpen(false)
    setQuery('')
    setFreeOnly(false)
    trigger.current?.focus({preventScroll: true})
  }, [providerId, disabled])

  const filtered = useMemo(() => {
    const source = freeOnly ? models.filter(isFreeModel) : models
    const needle = query.trim().toLowerCase()
    if (!needle) return source
    return source.filter(
      (model) =>
        model.id.toLowerCase().includes(needle) ||
        (model.name || '').toLowerCase().includes(needle),
    )
  }, [models, query, freeOnly])

  useEffect(() => setActive(-1), [query, freeOnly, providerId, visible])
  useLayoutEffect(() => {
    const scroll = list.current, option = highlighted.current
    if (!scroll || !option) return
    const bounds = scroll.getBoundingClientRect(), row = option.getBoundingClientRect()
    if (row.top < bounds.top) scroll.scrollTop -= bounds.top - row.top
    else if (row.bottom > bounds.bottom) scroll.scrollTop += row.bottom - bounds.bottom
  }, [active])

  const choose = (id: string) => {
    onChange(id)
    setOpen(false)
    setQuery('')
    trigger.current?.focus({preventScroll: true})
  }

  return (
    <>
      <button
        ref={trigger}
        type="button"
        disabled={disabled || !providerId}
        aria-label={ariaLabel}
        aria-haspopup="dialog"
        aria-expanded={visible}
        onClick={() => setOpen((current) => !current)}
        className={
          'inline-flex min-w-0 items-center justify-between gap-2 rounded-lg border border-divider-strong bg-surface px-2.5 py-1.5 text-left text-ui-xs text-ink-soft hover:border-divider-warm disabled:cursor-not-allowed disabled:opacity-50 ' +
          className
        }
      >
        <span className={'truncate ' + (value ? '' : 'text-muted')} title={value || undefined}>
          {value ? (models.find((model) => model.id === value)?.name || value) : placeholder}
        </span>
        <ChevronDown size={13} className="shrink-0 text-muted" />
      </button>

      {visible &&
        position &&
        createPortal(
          <div
            ref={panel}
            role="dialog"
            aria-label={ariaLabel}
            style={position}
            className="z-[120] flex flex-col overflow-hidden rounded-xl border border-divider-warm bg-white shadow-2xl"
          >
            <div className="flex items-center gap-2 border-b border-divider-soft px-3 py-2">
              <Search size={14} className="shrink-0 text-muted" />
              <input
                ref={search}
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                role="combobox"
                aria-autocomplete="list"
                aria-expanded={visible}
                aria-controls={listId}
                aria-activedescendant={filtered[active] ? listId+'-'+active : undefined}
                aria-label={t('picker.searchAria')}
                onKeyDown={event=>{
                  if(event.nativeEvent.isComposing||loading||error||!filtered.length)return
                  if(event.key==='ArrowDown'||event.key==='ArrowUp'){
                    event.preventDefault()
                    const next=event.key==='ArrowDown'?active+1:active<0?filtered.length-1:active-1
                    setActive((next+filtered.length)%filtered.length)
                  }else if(event.key==='Enter'){
                    const selected=filtered[active]??filtered.find(item=>item.id===query.trim())
                    if(selected){event.preventDefault();choose(selected.id)}
                  }
                }}
                placeholder={t('picker.searchPlaceholder')}
                className="min-w-0 flex-1 border-0 bg-transparent text-ui-xs text-ink-soft outline-none placeholder:text-muted"
              />
              {query && (
                <button
                  type="button"
                  aria-label={t('picker.clear')}
                  onClick={() => setQuery('')}
                  className="rounded p-0.5 text-muted hover:bg-surface-warm"
                >
                  <X size={13} />
                </button>
              )}
            </div>

            {models.some(model=>model.catalogStale)&&<p role="status" className="px-3 py-2 text-ui-tiny text-status-warning-ink">{tx('model.staleList')}</p>}
            <div ref={list} id={listId} role="listbox" aria-label={ariaLabel} className="min-h-0 max-h-[min(58vh,320px)] overflow-y-auto overscroll-contain p-1">
              {loading && (
                <div className="flex items-center gap-2 px-3 py-4 text-ui-xs text-muted">
                  <LoaderCircle size={14} className="animate-spin" /> {t('picker.loading')}
                </div>
              )}
              {!loading && error && (
                <div className="px-3 py-4 text-ui-xs text-status-danger">{error}<button type="button" className="ml-2 underline" onClick={()=>void (catalogue??ownCatalogue).reload()}>{t('picker.retry')}</button></div>
              )}
              {!loading &&
                !error &&
                filtered.map((model, index) => (
                  <button
                    key={model.id}
                    type="button"
                    role="option"
                    id={listId+'-'+index}
                    ref={index===active?highlighted:undefined}
                    aria-selected={model.id === value}
                    onClick={() => choose(model.id)}
                    className={
                      'flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-ui-xs hover:bg-surface-hover ' +
                      (index===active||model.id === value ? 'bg-status-danger-surface text-brand-hover' : 'text-ink-soft')
                    }
                  >
                    <span className="min-w-0 flex-1 truncate" title={model.id}>
                      {model.name && model.name !== model.id ? model.name : model.id}
                    </span>
                    {isFreeModel(model) && (
                      <span className="shrink-0 rounded bg-status-success-surface px-1.5 py-0.5 text-ui-micro font-semibold text-status-success">
                        {t('picker.free')}
                      </span>
                    )}
                    {model.freeStatus === 'unknown' && !isFreeModel(model) && (
                      <span className="shrink-0 rounded bg-surface-warm px-1.5 py-0.5 text-ui-micro font-semibold text-muted" title={model.freeSource || ''}>
                        {t('picker.unknownFree')}
                      </span>
                    )}
                    {model.id === value && <Check size={13} className="shrink-0" />}
                  </button>
                ))}
              {!loading && !error && filtered.length === 0 && (
                <div className="px-3 py-4 text-ui-xs text-muted">
                  {!models.length
                    ? t('picker.noneProvider')
                    : freeOnly && !models.some(isFreeModel)
                      ? t('picker.noneFree')
                      : t('picker.noResults')}
                </div>
              )}
            </div>

            {!freeOnly && query.trim() && !models.some(model=>model.id===query.trim()) && (
              <button type="button" disabled={new TextEncoder().encode(query.trim()).length>256}
                className="shrink-0 truncate border-t border-divider-soft px-3 py-2 text-left text-ui-tiny font-semibold text-brand-hover hover:bg-surface-hover disabled:opacity-50"
                title={query.trim()} onClick={()=>choose(query.trim())}>
                {t('picker.useId', { id: query.trim() })}
              </button>
            )}

            <div className="flex shrink-0 items-center justify-between gap-2 border-t border-divider-soft px-3 py-1.5 text-ui-micro text-muted">
              <label className="flex cursor-pointer items-center gap-1.5">
                <input
                  type="checkbox"
                  checked={freeOnly}
                  onChange={(event) => setFreeOnly(event.target.checked)}
                  className="accent-brand"
                />
                {t('picker.freeOnly')}
              </label>
              <button type="button" aria-label={tx('model.refreshList')} title={tx('model.refreshList')} disabled={loading} onClick={()=>void (catalogue??ownCatalogue).reload()} className="rounded p-1 hover:bg-surface-warm disabled:opacity-50"><RefreshCw size={12} className={loading?'animate-spin':''}/></button>
              <span>
                {t('picker.count', { shown: filtered.length, total: models.length })}
              </span>
            </div>
          </div>,
          document.body,
        )}
    </>
  )
}

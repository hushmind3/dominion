import {request} from '../api'
import {Button} from './Primitives'
import {DialogBackdrop,DialogPanel} from './Dialog'
import { useEffect, useRef, useState } from "react";
import { t, useLocale } from '../i18n';

type Ctx = {
  x: number;
  y: number;
  text: string;
  editable: boolean;
  link: string;
  code: string;
  message: string;
};

type Item = { label: string; run?: () => void; disabled?: boolean } | "sep";

const isDesktopHost = () =>
  Boolean((window as any).__TAURI_INTERNALS__ || (window as any).dominionDesktop);

export function ContextMenu() {
  const language=useLocale();
  const [ctx, setCtx] = useState<Ctx | null>(null);
  const [translation, setTranslation] = useState<{pending:boolean;text?:string;error?:string} | null>(null);
  const translateRequest = useRef<AbortController | null>(null);
  const originRef = useRef<HTMLElement | null>(null);
  const editorRef = useRef<HTMLElement | null>(null);
  const textSelectionRef = useRef<{start:number;end:number} | null>(null);
  const richSelectionRef = useRef<Range | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);
  const restoreEditor = () => {
    const editor=editorRef.current;
    if(!editor?.isConnected)return false;
    editor.focus({preventScroll:true});
    if ((editor instanceof HTMLInputElement || editor instanceof HTMLTextAreaElement) && textSelectionRef.current) {
      editor.setSelectionRange(textSelectionRef.current.start,textSelectionRef.current.end);
    } else if (richSelectionRef.current) {
      const selection=window.getSelection();
      selection?.removeAllRanges();
      selection?.addRange(richSelectionRef.current);
    }
    return true;
  };
  useEffect(()=>{
    if(!ctx)return;
    const frame=requestAnimationFrame(()=>menuRef.current?.querySelector<HTMLButtonElement>('button')?.focus({preventScroll:true}));
    return()=>cancelAnimationFrame(frame);
  },[ctx]);
  const closeTranslation = () => {
    translateRequest.current?.abort();
    setTranslation(null);
  };
  const translate = async (text: string) => {
    setCtx(null);
    translateRequest.current?.abort();
    const controller = new AbortController();
    translateRequest.current = controller;
    setTranslation({pending:true});
    try {
      const result = await request<{text:string}>('/api/translate',{
        method:'POST',body:JSON.stringify({text,target:language==='en'?'en':'ko'}),signal:controller.signal,
      });
      if (!controller.signal.aborted) setTranslation({pending:false,text:result.text});
    } catch (error) {
      if (!controller.signal.aborted) setTranslation({pending:false,error:(error as Error).message});
    }
  };

  useEffect(() => {
    const onContext = (event: MouseEvent) => {
      const target = event.target as HTMLElement | null;
      if (!target) return;
      const field = target.closest('input, textarea') as HTMLInputElement | HTMLTextAreaElement | null;
      const fieldSelection = field && field.selectionStart !== null && field.selectionEnd !== null
        ? field.value.slice(field.selectionStart,field.selectionEnd) : '';
      const selection = (fieldSelection || String(window.getSelection?.() || '')).trim();
      // Never offer to send a selection from a password field.
      if (field instanceof HTMLInputElement && field.type === 'password') return;
      if (!selection && !isDesktopHost()) return;
      event.preventDefault();
      const editor=target.closest<HTMLElement>("input, textarea, [contenteditable='true']");
      originRef.current=target;
      editorRef.current=editor;
      textSelectionRef.current=(editor instanceof HTMLInputElement || editor instanceof HTMLTextAreaElement)
        && editor.selectionStart!==null && editor.selectionEnd!==null
        ? {start:editor.selectionStart,end:editor.selectionEnd} : null;
      richSelectionRef.current=editor&&!textSelectionRef.current&&window.getSelection()?.rangeCount
        ? window.getSelection()!.getRangeAt(0).cloneRange() : null;
      const editable = Boolean(editor);
      const anchor = target.closest("a") as HTMLAnchorElement | null;
      const pre = target.closest("pre") as HTMLElement | null;
      const msg = target.closest("[data-message]") as HTMLElement | null;
      setCtx({
        x: event.clientX||target.getBoundingClientRect().left,
        y: event.clientY||target.getBoundingClientRect().bottom,
        text: selection,
        editable,
        link: anchor?.href || "",
        code: pre?.innerText || "",
        message: msg?.innerText || "",
      });
    };
    const close = () => setCtx(null);
    const onKey=(event:KeyboardEvent)=>{
      if(event.key==='Escape'&&ctx) {
        event.preventDefault();event.stopPropagation();
        setCtx(null);originRef.current?.focus({preventScroll:true});
      }
    };
    window.addEventListener("contextmenu", onContext);
    window.addEventListener("click", close);
    window.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    document.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("contextmenu", onContext);
      window.removeEventListener("click", close);
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
      document.removeEventListener("keydown", onKey, true);
    };
  }, [ctx]);

  if (translation) return <DialogBackdrop onDismiss={closeTranslation}><DialogPanel aria-label={t('ctx.translateTitle')} className="p-4">
    <header className="mb-3 flex items-center justify-between gap-3"><strong>{t('ctx.translate')}</strong><Button onClick={closeTranslation}>{t('ctx.close')}</Button></header>
    <p className="mb-2 text-xs text-muted">{t('ctx.privacy')}</p>
    {translation.pending?<p role="status">{t('ctx.pending')}</p>:translation.error?<p role="alert">{translation.error}</p>:<p className="whitespace-pre-wrap">{translation.text}</p>}
  </DialogPanel></DialogBackdrop>;
  if (!ctx) return null;

  const write = async (value: string) => {
    if (!value) return;
    try {
      await navigator.clipboard.writeText(value);
    } catch {
      const area = document.createElement("textarea");
      area.value = value;
      document.body.appendChild(area);
      area.select();
      document.execCommand("copy");
      area.remove();
    }
    setCtx(null);
  };

  const paste = async () => {
    try {
      const text = await navigator.clipboard.readText();
      if (!restoreEditor()) return;
      if (document.execCommand('insertText',false,text)) {setCtx(null);return;}
      const editor=editorRef.current;
      if(editor instanceof HTMLInputElement || editor instanceof HTMLTextAreaElement){
        const start=editor.selectionStart??editor.value.length;
        const end=editor.selectionEnd??start;
        const proto=editor instanceof HTMLTextAreaElement?HTMLTextAreaElement.prototype:HTMLInputElement.prototype;
        Object.getOwnPropertyDescriptor(proto,'value')?.set?.call(editor,editor.value.slice(0,start)+text+editor.value.slice(end));
        editor.dispatchEvent(new Event('input',{bubbles:true}));
        editor.setSelectionRange(start+text.length,start+text.length);
      }
    } catch {
      /* Platform clipboard permission may deny reads. Leave the input unchanged. */
    }
    setCtx(null);
  };
  const editCommand=(command:'cut'|'copy'|'selectAll')=>{
    if(restoreEditor())document.execCommand(command);
    setCtx(null);
  };

  const open = (url: string) => {
    window.open(url, "_blank", "noopener");
    setCtx(null);
  };

  const rows: Item[] = [];

  if (window.history.length > 1) {
    rows.push({ label: t('ctx.back'), run: () => { history.back(); setCtx(null); } });
    rows.push({ label: t('ctx.forward'), run: () => { history.forward(); setCtx(null); } });
    rows.push("sep");
  }
  rows.push({ label: t('ctx.reload'), run: () => window.location.reload() });
  rows.push("sep");

  if (ctx.editable) {
    rows.push({ label: t('ctx.cut'), run: () => editCommand('cut') });
    rows.push({ label: t('ctx.copy'), run: () => editCommand('copy') });
    rows.push({ label: t('ctx.paste'), run: () => void paste() });
    rows.push({ label: t('ctx.selectAll'), run: () => editCommand('selectAll') });
    rows.push("sep");
  }

  if (ctx.text) {
    rows.push({ label: t('ctx.copy'), run: () => void write(ctx.text) });
    rows.push({
      label: t('ctx.translateTitle'),
      run: () => void translate(ctx.text),
    });
    rows.push({
      label: t('ctx.search'),
      run: () => open("https://www.google.com/search?q=" + encodeURIComponent(ctx.text.slice(0, 400))),
    });
    rows.push("sep");
  }

  if (ctx.code) rows.push({ label: t('ctx.copyCode'), run: () => void write(ctx.code) });
  if (ctx.message) rows.push({ label: t('ctx.copyMessage'), run: () => void write(ctx.message) });
  if (ctx.link) {
    rows.push({ label: t('ctx.openLink'), run: () => open(ctx.link) });
    rows.push({ label: t('ctx.copyLink'), run: () => void write(ctx.link) });
  }

  rows.push("sep");
  rows.push({ label: t('ctx.print'), run: () => { window.print(); setCtx(null); } });

  const item =
    "block w-full whitespace-nowrap rounded-md px-3 py-1.5 text-left text-[12px] text-[#3A342D] hover:bg-[#F7F2EA]";
  const height = rows.reduce((sum, row) => sum + (row === "sep" ? 9 : 28), 0) + 10;

  return (
    <div
      ref={menuRef}
      role="menu"
      aria-label={language==='en'?'Context actions':'컨텍스트 메뉴'}
      onKeyDown={event=>{
        const items=Array.from(menuRef.current?.querySelectorAll<HTMLButtonElement>('button')||[]);
        const current=items.indexOf(document.activeElement as HTMLButtonElement);
        const next=event.key==='ArrowDown'?items[(current+1)%items.length]
          :event.key==='ArrowUp'?items[(current+items.length-1)%items.length]
          :event.key==='Home'?items[0]:event.key==='End'?items.at(-1):undefined;
        if(next){event.preventDefault();next.focus();}
      }}
      className="fixed z-[9999] min-w-[190px] max-h-[min(80dvh,600px)] overflow-y-auto overscroll-contain rounded-xl border border-divider bg-white p-1 text-[#3A342D] shadow-xl"
      style={{
        left: Math.max(0, Math.min(ctx.x, window.innerWidth - 210)),
        top: Math.max(0, Math.min(ctx.y, window.innerHeight - height - 8)),
      }}
      onMouseDown={(e) => e.stopPropagation()}
      onClick={(e) => e.stopPropagation()}
      onContextMenu={(e) => e.preventDefault()}
    >
      {rows.map((row, index) =>
        row === "sep" ? (
          <div key={"sep" + index} className="my-1 h-px bg-[#EFE9DF]" />
        ) : (
          <button key={row.label + index} type="button" role="menuitem" className={item} onClick={row.run}>
            {row.label}
          </button>
        ),
      )}
    </div>
  );
}

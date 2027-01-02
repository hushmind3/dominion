import {downloadDefinition,readDefinition} from '../utils/portableDefinition'
import { DialogBackdrop, DialogPanel } from "../components/Dialog";
import { StatusPill } from "../components/StatusPill";
import {
  Button,
  TextInput,
  TextArea,
  SelectInput,
} from "../components/Primitives";
import { useEffect, useState } from "react";
import {
  Activity,
  ArrowRight,
  Bot,
  BrainCircuit,
  Check,
  CirclePlus,
  Clock3,
  Edit3,
  FolderInput,
  LoaderCircle,
  MessageSquare,
  Play,
  Plus,
  Save,
  Settings2,
  Sparkles,
  Trash2,
  UsersRound,
  X,
} from "lucide-react";
import { Agent, Provider, Room, del, get, post } from "../api";
import { ModelPicker } from "../components/ModelPicker";
import { ReasoningSelect } from "../components/ReasoningSelect";
import { useProviderModels } from "../hooks/useProviderModels";
import {
  Action,
  Empty,
  FormField,
  Headline,
  Notice,
  Panel,
  Subheading,
  refresh,
  useRemote,
} from "../components/UI";
import { t, useLocale } from "../i18n";
const accents = [
  "var(--color-feature-info)",
  "var(--color-feature-info)",
  "var(--color-feature-teal)",
  "var(--color-feature-amber)",
  "var(--color-feature-rose)",
  "var(--color-feature-sky)",
];
export function AgentsPage() {
  const en=useLocale()==='en';
  const agents = useRemote<Agent[]>("/api/agents", []),
    providers = useRemote<Provider[]>("/api/providers", []);
  const [edit, setEdit] = useState<Partial<Agent> | null>(null),
    [error, setError] = useState(""), [saving, setSaving] = useState(false);
  const [showPersonaImport,setShowPersonaImport]=useState(false);
  const [bulk, setBulk] = useState(false),
    [selected, setSelected] = useState<string[]>([]),
    [bulkProvider, setBulkProvider] = useState(""),
    [bulkModel, setBulkModel] = useState(""),
    [bulkEffort, setBulkEffort] = useState(""),
    [bulkBusy, setBulkBusy] = useState(false),
    [bulkNotice, setBulkNotice] = useState(""),
    [bulkWarning, setBulkWarning] = useState("");
  const enabledProviders = providers.value.filter(p => p.enabled !== false);
  const editProvider = enabledProviders.find(p => p.id === edit?.providerId);
  const editModels = useProviderModels(edit?.providerId || "");
  const bulkModels = useProviderModels(bulk ? bulkProvider : "");
  const closeEditor = () => { if (!saving) { setEdit(null); setError(""); } };
  const save = async () => {
    if (!edit?.name?.trim() || saving) return;
    const model = edit.model?.trim() || "";
    if (edit.providerId && (!editProvider || (!model && !editProvider.model))) {
      setError(t('agents.modelHint'));
      return;
    }
    setSaving(true);
    setError("");
    try {
      await post("/api/agents", {
        ...edit,
        name: edit.name.trim(),
        aliases: edit.aliases?.map(alias => alias.trim()).filter(Boolean),
        model: edit.providerId ? model : "",
      });
      setEdit(null);
      await agents.reload();
      refresh();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setSaving(false);
    }
  };
  const applyBulk = async () => {
    if (!selected.length || !bulkProvider || !bulkModel.trim() || bulkBusy)
      return;
    setBulkBusy(true);
    setError("");
    setBulkWarning("");
    const chosen = bulkModel.trim();
    const modelLabel =
      bulkModels.value.find(model => model.id === chosen)?.name || chosen;
    try {
      const r = await post<{ count: number; skipped?: number }>(
        "/api/agents/bulk-model",
        {
          agentIds: selected,
          providerId: bulkProvider,
          model: chosen,
          reasoningEffort: bulkEffort,
        },
      );
      const notice = [
        t('agents.bulkDone', { count: r.count, model: modelLabel }),
        r.skipped ? t('agents.bulkSkipped', { count: r.skipped }) : '',
      ]
        .filter(Boolean)
        .join(' ');
      setBulkNotice(notice);
      setBulk(false);
      await agents.reload();
      refresh();
      // A room that picked its own models ignores participant models, so the
      // owner must see which rooms their change did not reach.
      const rooms = await get<Room[]>("/api/rooms").catch(() => []);
      const overridden = rooms.filter(
        (room) =>
          Array.isArray((room as { models?: unknown[] }).models) &&
          ((room as { models?: unknown[] }).models?.length || 0) > 0 &&
          room.agentIds.some((id) => selected.includes(id)),
      );
      if (overridden.length) {
        setBulkWarning(
          t('agents.bulkRooms', {
            count: overridden.length,
            rooms: overridden
              .slice(0, 3)
              .map((room) => room.name)
              .join(', ') + (overridden.length > 3 ? ' …' : ''),
          }),
        );
      }
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBulkBusy(false);
    }
  };
  return (
    <div className="mx-auto w-full max-w-[1320px] px-5 py-4 sm:px-7 lg:px-6 lg:pb-8">
      <Headline
        eyebrow={t('ui.eyebrow.agents')}
        title={t('agents.title')}
        description={t('agents.description')}
        actions={
          <>
            <Action variant="secondary" onClick={()=>setShowPersonaImport(true)}><FolderInput size={16}/> {t('agents.import')}</Action>
            <Action
              variant="secondary"
              onClick={() => {
                setBulk((x) => !x);
                setSelected([]);
                setError("");
                setBulkNotice("");
                setBulkWarning("");
              }}
            >
              <Settings2 size={16} /> {t('agents.bulk')}
            </Action>
            <Action
              onClick={() => {
                setError("");
                setEdit({
                  name: t('agents.new'),
                  description: "",
                  aliases: [],
                  systemPrompt:
                    t('agents.defaultPrompt'),
                  providerId: "",
                  model: "",
                  color: accents[agents.value.length % accents.length],
                });
              }}
            >
              <Plus size={17} /> {t('agents.create')}
            </Action>
          </>
        }
      />
      <div className="mb-5 flex items-center gap-4 rounded-xl border border-brand-wash bg-brand-subtle p-5">
        <div className="grid size-12 shrink-0 place-items-center rounded-xl bg-brand-wash text-brand">
          <BrainCircuit size={22} />
        </div>
        <div>
          <strong>{t('agents.modelLater')}</strong>
          <p>
            {t('agents.modelLater.desc')}
          </p>
        </div>
      </div>
      {bulkNotice && (
        <div className="my-3 flex items-center gap-2 rounded-xl border border-emerald-200 bg-emerald-50 p-3 text-sm text-emerald-700">
          <Check size={16} />
          {bulkNotice}
        </div>
      )}
      {bulkWarning && (
        <div
          role="status"
          className="my-3 flex items-start gap-2 rounded-xl border border-amber-200 bg-amber-50 p-3 text-sm leading-6 text-amber-900"
        >
          <UsersRound size={16} className="mt-0.5 shrink-0" />
          <span>{bulkWarning}</span>
        </div>
      )}
      {bulk && (
        <Panel className="mb-6 grid gap-4 p-5">
          <Subheading
            title={t('agents.bulk.title')}
            extra={
              <span className="text-ui-micro font-bold uppercase tracking-widest text-muted">
                {t('agents.selectedCount', { total: agents.value.length, selected: selected.length })}
              </span>
            }
          />
          <p>
            {t('agents.bulk.desc')}
          </p>
          <div className="grid grid-cols-1 items-end gap-3 md:grid-cols-3">
            <label>
              <TextInput
                type="checkbox"
                checked={
                  selected.length === agents.value.length &&
                  agents.value.length > 0
                }
                onChange={(e) =>
                  setSelected(
                    e.target.checked ? agents.value.map((a) => a.id) : [],
                  )
                }
              />{" "}
              {t('agents.selectAll')}
            </label>
            <FormField label={t('agents.api')}>
              <SelectInput
                value={bulkProvider}
                onChange={(e) => {
                  setBulkProvider(e.target.value);
                  setBulkModel("");
                  setBulkEffort("");
                }}
              >
                <option value="">{t('agents.select')}</option>
                {enabledProviders.map((p) => (
                  <option value={p.id} key={p.id}>
                    {p.name}
                  </option>
                ))}
              </SelectInput>
            </FormField>
            <FormField label={t('agents.model')}>
              <ModelPicker
                providerId={bulkProvider}
                catalogue={bulkModels}
                value={bulkModel}
                onChange={model=>{setBulkModel(model);setBulkEffort("")}}
                placeholder={t('agents.modelPick')}
                className="w-full"
                ariaLabel={t('agents.model')}
              />
            </FormField>
            <FormField label={t('chat.reasoningEffort')}>
              <ReasoningSelect value={bulkEffort} onChange={setBulkEffort} model={bulkModels.value.find(item=>item.id===bulkModel)} requireCatalog={enabledProviders.find(item=>item.id===bulkProvider)?.kind==='codex'} disabled={bulkBusy||!bulkModel}/>
            </FormField>
            <Action
              disabled={
                !selected.length ||
                !bulkProvider ||
                !bulkModel.trim() ||
                bulkBusy
              }
              onClick={applyBulk}
            >
              <Check size={16} />
              {bulkBusy ? t('agents.applying') : t('agents.apply', { count: selected.length })}
            </Action>
          </div>
        </Panel>
      )}
      <div className="grid grid-cols-1 items-stretch gap-4 md:grid-cols-2 xl:grid-cols-3">
        {agents.value.map((a, i) => (
          <Panel className="flex min-w-0 flex-col gap-3 p-5" key={a.id}>
            <div className="flex items-start justify-between gap-3">
              <div
                className="grid size-12 shrink-0 place-items-center overflow-hidden rounded-xl bg-brand text-white"
                style={{ background: a.color || accents[i % accents.length] }}
              >
                {(a.avatar || a.avatarUrl) ? (
                  <img src={String(a.avatar || a.avatarUrl)} alt="" className="size-12 object-cover" />
                ) : (
                  <Bot size={26} />
                )}
              </div>
              <div className="flex flex-wrap items-center gap-1">
                {bulk && (
                  <label className="inline-flex items-center gap-2">
                    <TextInput
                      type="checkbox"
                      aria-label={a.name + ' ' + t('agents.select')}
                      checked={selected.includes(a.id)}
                      onChange={(e) =>
                        setSelected((prev) =>
                          e.target.checked
                            ? [...prev, a.id]
                            : prev.filter((id) => id !== a.id),
                        )
                      }
                    />
                  </label>
                )}
                <Button
                  size="icon"
                  variant="ghost"
                  aria-label={a.name + ' ' + t('agents.editShort')}
                  onClick={() => { setError(""); setEdit({ ...a }); }}
                >
                  <Edit3 size={16} />
                </Button>
                {a.id !== "general" && (
                  <Button
                    size="icon"
                    variant="ghost"
                    onClick={async () => {
                      if (confirm(a.name + ' ' + t('agents.confirmDelete'))) {
                        try {
                          await del("/api/agents/" + encodeURIComponent(a.id));
                          setSelected(previous => previous.filter(id => id !== a.id));
                          await agents.reload();
                        } catch (e) {
                          setError((e as Error).message);
                        }
                      }
                    }}
                  >
                    <Trash2 size={16} />
                  </Button>
                )}
              </div>
            </div>
            <h3>{a.name}</h3>
            {a.role&&<span className="text-ui-tiny font-semibold text-feature-gold-ink">{a.role==='독립 에이전트'?'독립 비서':String(a.role)}</span>}
            <p className="line-clamp-2" title={a.description || ""}>{a.description || t('agents.noDescription')}</p>
            <div className="my-2 h-px bg-surface-warm" />
            <div className="mt-auto flex flex-col gap-1 border-t border-divider-soft pt-3 text-xs text-muted">
              <span>
                <Sparkles size={15} />{" "}
                {providers.value.find((p) => p.id === a.providerId)?.name ||
                  (a.providerId ? t('agents.providerMissing') : t('agents.modelInChat'))}
              </span>
              {a.providerId&&<span>{a.model || enabledProviders.find(p=>p.id===a.providerId)?.model || t('agents.modelNeeded')}</span>}
              <a href={"#/chat?agent="+encodeURIComponent(a.id)} className="mt-1 inline-flex items-center gap-1 font-semibold text-brand hover:underline">{t('agents.chatWith')} <ArrowRight size={13}/></a>
            </div>
          </Panel>
        ))}
      </div>
      {!edit && <Notice message={error || agents.error || providers.error} />}
      {showPersonaImport&&<PersonaImportDialog onFile={async file=>{
        const item=await readDefinition(file,'assistant')
        setShowPersonaImport(false)
        setError('')
        setEdit({name:item.name,systemPrompt:item.instructions,providerId:'',model:''})
      }} agents={agents.value} onClose={()=>setShowPersonaImport(false)} onImported={async(count)=>{await agents.reload();refresh();setBulkNotice(t('agents.personaImported', { count }))}}/>}
      {edit && (
        <DialogBackdrop onDismiss={closeEditor}>
          <DialogPanel size="wide">
            <div className="flex items-center justify-between border-b border-divider-soft p-5">
              <div>
                <small>{t('agents.roleAndModel')}</small>
                <h2>{edit.id ? t('agents.edit') : t('agents.new')}</h2>
              </div>
              <Button size="icon" variant="ghost" onClick={closeEditor} disabled={saving}>
                <X size={19} />
              </Button>
            </div>
            <div className="grid gap-4 p-5">
              <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                <FormField label={t('agents.name')}>
                  <TextInput
                    value={edit.name || ""}
                    onChange={(e) => setEdit({ ...edit, name: e.target.value })}
                  />
                </FormField>
                <FormField label={t('agents.color')}>
                  <TextInput
                    type="color"
                    className="h-10 w-full cursor-pointer rounded-xl border border-divider bg-white p-1"
                    value={edit.color || "var(--color-feature-info)"}
                    onChange={(e) =>
                      setEdit({ ...edit, color: e.target.value })
                    }
                  />
                </FormField>
              </div>
              <FormField label={t('agents.role')}>
                <TextInput
                  value={edit.description || ""}
                  onChange={(e) =>
                    setEdit({ ...edit, description: e.target.value })
                  }
                  placeholder={t('agents.rolePlaceholder')}
                />
              </FormField>
              <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                <FormField label={t('agents.api')}>
                  <SelectInput
                    value={edit.providerId || ""}
                    onChange={(e) =>
                      setEdit({
                        ...edit,
                        providerId: e.target.value,
                        model: "",
                        reasoningEffort: "",
                      })
                    }
                  >
                    <option value="">{t('agents.selectInChat')}</option>
                    {edit.providerId&&!editProvider&&<option value={edit.providerId} disabled>{t('agents.previousMissing')}</option>}
                    {enabledProviders.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.name}
                      </option>
                    ))}
                  </SelectInput>
                </FormField>
                <FormField label={t('agents.useModel')} hint={edit.providerId ? t('agents.modelIdHint') : t('agents.modelLaterHint')}>
                  <ModelPicker
                    providerId={editProvider?.id || ""}
                    catalogue={editModels}
                    value={edit.model || ""}
                    onChange={(model) => setEdit({ ...edit, model, reasoningEffort: "" })}
                    placeholder={editProvider?.model ? t('agents.defaultModel') : editProvider ? t('agents.pickModel') : t('agents.pickProviderFirst')}
                    className="w-full"
                    ariaLabel={t('agents.agentModel')}
                  />
                </FormField>
              </div>
              <FormField label={t('chat.reasoningEffort')} hint="이 비서의 기본 추론 강도입니다. 대화나 회의실에서 지정한 값이 있으면 해당 값이 우선합니다.">
                <ReasoningSelect value={edit.reasoningEffort||""} onChange={reasoningEffort=>setEdit({...edit,reasoningEffort,thinking:undefined})} model={editModels.value.find(item=>item.id===(edit.model||editProvider?.model))} requireCatalog={editProvider?.kind==='codex'} disabled={saving}/>
              </FormField>
              <FormField label={t('agents.maxUtterances')} hint={t('agents.maxUtterancesHint')}>
                <TextInput
                  type="number"
                  min={0}
                  max={1000}
                  value={edit.maxUtterances ?? 0}
                  onChange={(e) => {
                    const value = Math.min(1000, Math.max(0, Number(e.target.value) || 0));
                    setEdit({ ...edit, maxUtterances: value > 0 ? value : undefined });
                  }}
                />
              </FormField>
              <FormField
                label={t('agents.alias')}
                hint={t('agents.aliasHint')}
              >
                <TextInput
                  value={(edit.aliases || []).join(", ")}
                  onChange={(e) =>
                    setEdit({ ...edit, aliases: e.target.value.split(",") })
                  }
                  placeholder={t('agents.aliasPlaceholder')}
                />
              </FormField>
              <FormField label={t('agents.avatar')} hint={t('agents.imageHint')}>
                <div className="flex items-center gap-3">
                  <div className="grid size-14 shrink-0 place-items-center overflow-hidden rounded-xl border border-divider bg-surface-soft">
                    {(edit.avatar || edit.avatarUrl) ? (
                      <img src={String(edit.avatar || edit.avatarUrl)} alt="" className="size-14 object-cover" />
                    ) : (
                      <Bot size={22} className="text-brand" />
                    )}
                  </div>
                  <label className="cursor-pointer rounded-xl border border-divider-strong bg-surface px-3 py-2 text-ui-xs font-semibold text-ink-soft hover:bg-surface-hover">
                    {t('agents.imagePick')}
                    <input
                      type="file"
                      className="hidden"
                      accept="image/png,image/jpeg,image/webp"
                      onChange={(e) => {
                        const file = e.target.files?.[0];
                        if (!file) return;
                        if(!['image/png','image/jpeg','image/webp'].includes(file.type)){setError(t('agents.imageTypeError'));return;}
                        if(file.size>1024*1024){setError(t('agents.imageSizeError'));return;}
                        const reader = new FileReader();
                        reader.onload = () => {
                          const image = String(reader.result || "");
                          setEdit({ ...edit, avatar: image });
                        };
                        reader.readAsDataURL(file);
                      }}
                    />
                  </label>
                  {edit.avatar && (
                    <Button
                      variant="ghost"
                      className="!px-2 !text-ui-tiny text-brand-hover"
                      onClick={() => setEdit({ ...edit, avatar: "" })}
                    >
                      {t('agents.remove')}
                    </Button>
                  )}
                </div>
              </FormField>
              <FormField label={t('agents.instructions')} hint={t('agents.instructions.hint')}>
                <TextArea
                  className="min-h-28"
                  rows={6}
                  value={edit.systemPrompt || ""}
                  onChange={(e) =>
                    setEdit({ ...edit, systemPrompt: e.target.value })
                  }
                />
              </FormField>
              <Notice message={error}/>
            </div>
            <div className="flex flex-wrap justify-end gap-2 border-t border-divider-soft p-5">
              <Button disabled={saving||!edit.name?.trim()||!edit.systemPrompt?.trim()} onClick={()=>{
                try{downloadDefinition('assistant',edit.name,edit.systemPrompt)}catch(e){setError((e as Error).message)}
              }}>{en?'Export name and instructions':'이름·지침 내보내기'}</Button>
              <Action variant="secondary" onClick={closeEditor} disabled={saving}>
                {t('agents.cancel')}
              </Action>
              <Action onClick={save} disabled={saving||!edit.name?.trim()}>
                <Save size={16} /> {saving ? t('agents.saving') : t('agents.save')}
              </Action>
            </div>
          </DialogPanel>
        </DialogBackdrop>
      )}
    </div>
  );
}


type PersonaProfile={sourceProfile:string;id:string;name:string;description:string;role:string;hasAvatar:boolean;personaPreview:string;exists:boolean;available:boolean;error?:string}
function PersonaImportDialog({agents,onClose,onImported,onFile}:{onFile:(file:File)=>Promise<void>;agents:Agent[];onClose:()=>void;onImported:(count:number)=>Promise<void>}){
 const [profiles,setProfiles]=useState<PersonaProfile[]>([]),[selected,setSelected]=useState<string[]>([]),[loading,setLoading]=useState(true),[busy,setBusy]=useState(false),[error,setError]=useState(''),[refreshIdentity,setRefreshIdentity]=useState(false)
 useEffect(()=>{let mounted=true;get<{profiles:PersonaProfile[]}>('/api/personas/import/preview').then(result=>{if(!mounted)return;setProfiles(result.profiles.filter(p=>p.available||!p.exists));setSelected(result.profiles.filter(profile=>profile.available&&!profile.exists).map(profile=>profile.sourceProfile))}).catch(e=>{if(mounted)setError(e.message)}).finally(()=>{if(mounted)setLoading(false)});return()=>{mounted=false}},[])
 const available=profiles.filter(profile=>profile.available&&(!profile.exists||refreshIdentity))
 const apply=async()=>{
  if(busy||!selected.length)return;setBusy(true);setError('')
  try{const result=await post<{imported:number;skipped:number;errors:{sourceProfile:string;error:string}[]}>('/api/personas/import',{apply:true,profileIds:selected,...(refreshIdentity?{refreshIdentity:true}:{})});await onImported(result.imported);if(result.errors.length)setError(result.errors.map(item=>item.sourceProfile+': '+item.error).join(' · '));else onClose()}
  catch(e){setError((e as Error).message)}finally{setBusy(false)}
 }
 return <DialogBackdrop onDismiss={()=>{if(!busy)onClose()}}><DialogPanel size="wide" aria-label={t('agents.import')}><div className="flex items-center justify-between border-b border-divider-soft p-5"><div><small className="text-ui-micro tracking-widest text-muted">{t('ui.label.personas')}</small><h2 className="mt-1 font-bold">{t('agents.persona.title')}</h2></div><Button size="icon" variant="ghost" aria-label={t('agents.close')} disabled={busy} onClick={onClose}><X size={18}/></Button></div><div className="grid gap-4 p-5"><label className="grid gap-2 text-sm font-medium">
  {useLocale()==='en'?'Open shared assistant JSON to review':'공유 비서 JSON 열고 검토하기'}
  <TextInput type="file" accept=".json,application/json" disabled={busy} onChange={event=>{
   const file=event.target.files?.[0];event.target.value=''
   if(file)void onFile(file).catch(e=>setError(e.message))
  }}/>
 </label>
 <p className="text-ui-xs text-muted">{t('agents.persona.desc')}</p>{loading?<div className="flex items-center justify-center gap-2 py-10 text-muted"><LoaderCircle size={17} className="animate-spin"/> {t('agents.persona.loading')}</div>:<><div className="flex items-center justify-between text-ui-tiny text-feature-gold-ink"><span>{t('agents.persona.found', { count: profiles.filter(p=>p.available).length, selected: selected.length })}</span><button className="underline underline-offset-2" disabled={busy||!available.length} onClick={()=>setSelected(selected.length===available.length?[]:available.map(profile=>profile.sourceProfile))}>{selected.length===available.length?t('agents.persona.clear'):t('agents.persona.selectAll')}</button></div><div className="grid max-h-[48vh] gap-3 overflow-auto sm:grid-cols-2">{profiles.map((profile,index)=>{const agent=agents.find(item=>item.id===profile.id);const enabled=profile.available&&(!profile.exists||refreshIdentity);const checked=selected.includes(profile.sourceProfile);return <div className={'rounded-xl border p-3 '+(checked?'border-muted-faint bg-status-warning-surface':'border-divider bg-surface')} key={profile.sourceProfile}><label className="flex cursor-pointer items-center gap-3"><input type="checkbox" className="accent-feature-gold" checked={checked} disabled={busy||!enabled} onChange={()=>setSelected(previous=>checked?previous.filter(id=>id!==profile.sourceProfile):[...previous,profile.sourceProfile])}/><span className="grid size-10 shrink-0 place-items-center overflow-hidden rounded-xl text-ui-sm font-semibold text-white" style={{background:agent?.color||accents[index%accents.length]}}>{(agent?.avatar||agent?.avatarUrl)?<img src={String(agent.avatar||agent.avatarUrl)} alt="" className="size-10 object-cover"/>:profile.name.slice(0,1)}</span><span className="min-w-0 flex-1"><strong className="block text-ui-xs text-muted-strong">{profile.name}</strong><small className="block text-ui-micro text-muted">{profile.role||profile.description}</small></span>{profile.exists&&<span className="rounded bg-divider-quiet px-1.5 py-0.5 text-ui-micro text-muted">{t('agents.persona.imported')}</span>}</label><div className="mt-3 flex gap-2 text-ui-micro text-muted"><span>{profile.hasAvatar?t('agents.persona.avatar'):t('agents.persona.defaultAvatar')}</span><span>·</span><span>{t('agents.persona.mine')}</span></div>{profile.personaPreview&&<details className="mt-2 text-ui-micro text-feature-gold-ink"><summary className="cursor-pointer">{t('agents.persona.preview')}</summary><pre className="mt-2 max-h-40 overflow-auto whitespace-pre-wrap rounded-lg bg-surface-warm p-3 font-sans text-ui-micro leading-6 text-feature-gold-ink">{profile.personaPreview}</pre></details>}{profile.error&&<p className="mt-2 text-ui-micro text-rose-600">{profile.error}</p>}</div>})}</div>{!profiles.length&&<p className="py-7 text-center text-ui-xs text-muted">{t('agents.persona.none')}</p>}<label className="flex items-start gap-2 text-ui-tiny text-feature-gold-ink"><input type="checkbox" className="mt-1 accent-feature-gold" checked={refreshIdentity} disabled={busy} onChange={e=>{setRefreshIdentity(e.target.checked);if(!e.target.checked)setSelected(previous=>previous.filter(id=>!profiles.find(profile=>profile.sourceProfile===id)?.exists))}}/><span>{t('agents.persona.refresh')}<small className="mt-1 block text-ui-micro text-muted">{t('agents.persona.refreshHint')}</small></span></label></>}<Notice message={error}/></div><div className="flex items-center justify-end gap-2 border-t border-divider-soft p-5"><Button variant="ghost" disabled={busy} onClick={onClose}>{t('agents.close')}</Button><Button variant="primary" disabled={loading||busy||!selected.length} onClick={()=>void apply()}>{busy?<LoaderCircle size={15} className="animate-spin"/>:<FolderInput size={15}/>} {t('agents.persona.apply', { count: selected.length })}</Button></div></DialogPanel></DialogBackdrop>
}

import { useState } from "react";
import { BrainCircuit, Check, FolderInput, Plus, Settings2, UsersRound } from "lucide-react";
import { Agent, Provider, Room, del, get, post } from "../api";
import { useProviderModels } from "../hooks/useProviderModels";
import { Action, Headline, Notice, refresh, useRemote } from "../components/UI";
import { t, useLocale } from "../i18n";
import { agentAccents as accents } from "./agents/accents";
import { AgentCard } from "./agents/AgentCard";
import { AgentEditorDialog } from "./agents/AgentEditorDialog";
import { BulkModelPanel } from "./agents/BulkModelPanel";
import { PersonaImportDialog } from "./agents/PersonaImportDialog";
import { ChannelsPanel } from "./Channels";
import { Button } from "../components/Primitives";

export function AgentsPage() {
  const locale = useLocale();
  const [tab, setTab] = useState<"agents" | "channels">("agents");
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
    <div className="w-full px-4 py-4 lg:pb-8">
      <nav className="mb-4 flex flex-nowrap items-center gap-1 overflow-x-auto whitespace-nowrap border-b border-divider pb-2" aria-label={locale === "en" ? "Agents" : "에이전트"}>
        {([["agents", locale === "en" ? "My agents" : "내 에이전트"], ["channels", locale === "en" ? "Channels" : "채널"]] as const).map(([id, label]) => (
          <Button key={id} variant="bare" type="button" aria-current={tab === id ? "page" : undefined}
            onClick={() => setTab(id)}
            className={"flex min-h-10 shrink-0 items-center rounded-[9px] px-3 py-2 text-ui-xs " + (tab === id ? "bg-brand-subtle font-[650] text-brand-hover" : "text-muted hover:bg-divider-soft")}>
            {label}
          </Button>
        ))}
      </nav>
      <Headline
        eyebrow={t('ui.eyebrow.agents')}
        title={t('agents.title')}
        description={t('agents.description')}
        actions={tab === "agents" ? (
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
        ) : undefined}
      />
      {tab === "channels" ? <ChannelsPanel embedded /> : <>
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
        <BulkModelPanel
          agents={agents.value} enabledProviders={enabledProviders}
          selected={selected} setSelected={setSelected}
          bulkProvider={bulkProvider} setBulkProvider={setBulkProvider}
          bulkModel={bulkModel} setBulkModel={setBulkModel}
          bulkEffort={bulkEffort} setBulkEffort={setBulkEffort}
          bulkBusy={bulkBusy} bulkModels={bulkModels} onApply={applyBulk}
        />
      )}
      <div className="grid grid-cols-1 items-stretch gap-4 md:grid-cols-2 xl:grid-cols-3">
        {agents.value.map((a, i) => (
          <AgentCard key={a.id} agent={a} index={i} providers={providers.value} enabledProviders={enabledProviders}
            bulk={bulk} selected={selected.includes(a.id)}
            onToggle={(checked) => setSelected((prev) => checked ? [...prev, a.id] : prev.filter((id) => id !== a.id))}
            onEdit={() => { setError(""); setEdit({ ...a }); }}
            onDelete={async () => {
              if (confirm(a.name + ' ' + t('agents.confirmDelete'))) {
                try {
                  await del("/api/agents/" + encodeURIComponent(a.id));
                  setSelected(previous => previous.filter(id => id !== a.id));
                  await agents.reload();
                } catch (e) { setError((e as Error).message); }
              }
            }} />
        ))}
      </div>
      {!edit && <Notice message={error || agents.error || providers.error} />}
      {showPersonaImport&&<PersonaImportDialog agents={agents.value} onClose={()=>setShowPersonaImport(false)} onImported={async(count)=>{await agents.reload();refresh();setBulkNotice(t('agents.personaImported', { count }))}}/>}
      {edit && (
        <AgentEditorDialog edit={edit} setEdit={setEdit} error={error} setError={setError} saving={saving}
          enabledProviders={enabledProviders} editProvider={editProvider} editModels={editModels}
          onClose={closeEditor} onSave={save} />
      )}
      </>}
    </div>
  );
}

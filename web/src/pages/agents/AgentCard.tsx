import { ArrowRight, Bot, Edit3, Sparkles, Trash2 } from "lucide-react";
import { Agent, Provider } from "../../api";
import { Button, TextInput } from "../../components/Primitives";
import { Panel } from "../../components/UI";
import { t } from "../../i18n";
import { agentAccents } from "./accents";

export function AgentCard({ agent, index, providers, enabledProviders, bulk, selected, onToggle, onEdit, onDelete }: {
  agent: Agent; index: number; providers: Provider[]; enabledProviders: Provider[];
  bulk: boolean; selected: boolean;
  onToggle: (checked: boolean) => void; onEdit: () => void; onDelete: () => void;
}) {
  return (
  <Panel className="flex min-w-0 flex-col gap-3 p-5">
    <div className="flex items-start justify-between gap-3">
      <div
        className="grid size-12 shrink-0 place-items-center overflow-hidden rounded-xl bg-brand text-white"
        style={{ background: agent.color || agentAccents[index % agentAccents.length] }}
      >
        {(agent.avatar || agent.avatarUrl) ? (
          <img src={String(agent.avatar || agent.avatarUrl)} alt="" className="size-12 object-cover" />
        ) : (
          <Bot size={26} />
        )}
      </div>
      <div className="flex flex-wrap items-center gap-1">
        {bulk && (
          <label className="inline-flex items-center gap-2">
            <TextInput
              type="checkbox"
              aria-label={agent.name + ' ' + t('agents.select')}
              checked={selected}
              onChange={(e) => onToggle(e.target.checked)}
            />
          </label>
        )}
        <Button
          size="icon"
          variant="ghost"
          aria-label={agent.name + ' ' + t('agents.editShort')}
          onClick={onEdit}
        >
          <Edit3 size={16} />
        </Button>
        {agent.id !== "general" && (
          <Button
            size="icon"
            variant="ghost"
            aria-label={agent.name + ' ' + t('agents.remove')}
            onClick={onDelete}
          >
            <Trash2 size={16} />
          </Button>
        )}
      </div>
    </div>
    <h3>{agent.name}</h3>
    {agent.role&&<span className="text-ui-tiny font-semibold text-feature-gold-ink">{String(agent.role)}</span>}
    <p className="line-clamp-2" title={agent.description || ""}>{agent.description || t('agents.noDescription')}</p>
    <div className="my-2 h-px bg-surface-warm" />
    <div className="flex flex-col gap-1 border-t border-divider-soft pt-3 text-xs text-muted">
      <span>
        <Sparkles size={15} />{" "}
        {providers.find((p) => p.id === agent.providerId)?.name ||
          (agent.providerId ? t('agents.providerMissing') : t('agents.modelInChat'))}
      </span>
      {agent.providerId&&<span>{agent.model || enabledProviders.find(p=>p.id===agent.providerId)?.model || t('agents.modelNeeded')}</span>}
      <a href={"#/chat?agent="+encodeURIComponent(agent.id)} className="mt-1 inline-flex items-center gap-1 font-semibold text-brand hover:underline">{t('agents.chatWith')} <ArrowRight size={13}/></a>
    </div>
  </Panel>
  );
}

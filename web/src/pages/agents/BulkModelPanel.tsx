import { Check } from "lucide-react";
import { Agent, Provider } from "../../api";
import { ModelPicker } from "../../components/ModelPicker";
import { SelectInput, TextInput } from "../../components/Primitives";
import { ReasoningSelect } from "../../components/ReasoningSelect";
import { Action, FormField, Panel, Subheading } from "../../components/UI";
import { useProviderModels } from "../../hooks/useProviderModels";
import { t } from "../../i18n";

export function BulkModelPanel({ agents, enabledProviders, selected, setSelected, bulkProvider, setBulkProvider, bulkModel, setBulkModel, bulkEffort, setBulkEffort, bulkBusy, bulkModels, onApply }: {
  agents: Agent[]; enabledProviders: Provider[];
  selected: string[]; setSelected: (ids: string[]) => void;
  bulkProvider: string; setBulkProvider: (v: string) => void;
  bulkModel: string; setBulkModel: (v: string) => void;
  bulkEffort: string; setBulkEffort: (v: string) => void;
  bulkBusy: boolean; bulkModels: ReturnType<typeof useProviderModels>;
  onApply: () => void;
}) {
  const applyBulk = onApply;
  return (
  <Panel className="mb-6 grid gap-4 p-5">
    <Subheading
      title={t('agents.bulk.title')}
      extra={
        <span className="text-ui-micro font-bold uppercase tracking-widest text-muted">
          {t('agents.selectedCount', { total: agents.length, selected: selected.length })}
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
            selected.length === agents.length &&
            agents.length > 0
          }
          onChange={(e) =>
            setSelected(
              e.target.checked ? agents.map((a) => a.id) : [],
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
  );
}

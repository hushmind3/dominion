import { Bot, Save, X } from "lucide-react";
import { Agent, Provider } from "../../api";
import { DialogBackdrop, DialogPanel } from "../../components/Dialog";
import { ModelPicker } from "../../components/ModelPicker";
import { Button, PresetChoice, SelectInput, TextArea, TextInput } from "../../components/Primitives";
import { ReasoningSelect } from "../../components/ReasoningSelect";
import { Action, FormField, Notice } from "../../components/UI";
import { useProviderModels } from "../../hooks/useProviderModels";
import { t, useLocale } from "../../i18n";
import { tx } from "../../i18n/uiExtra";

export function AgentEditorDialog({ edit, setEdit, error, setError, saving, enabledProviders, editProvider, editModels, onClose, onSave }: {
  edit: Partial<Agent>; setEdit: (edit: Partial<Agent>) => void;
  error: string; setError: (v: string) => void; saving: boolean;
  enabledProviders: Provider[]; editProvider?: Provider;
  editModels: ReturnType<typeof useProviderModels>;
  onClose: () => void; onSave: () => void;
}) {
  useLocale();
  return (
  <DialogBackdrop onDismiss={onClose}>
    <DialogPanel size="wide">
      <div className="flex items-center justify-between border-b border-divider-soft p-5">
        <div>
          <small>{t('agents.roleAndModel')}</small>
          <h2>{edit.id ? t('agents.edit') : t('agents.new')}</h2>
        </div>
        <Button size="icon" variant="ghost" onClick={onClose} disabled={saving}>
          <X size={19} />
        </Button>
      </div>
      <div className="grid gap-4 p-5">
        <FormField label={t('agents.name')}>
          <TextInput
            value={edit.name || ""}
            onChange={(e) => setEdit({ ...edit, name: e.target.value })}
          />
        </FormField>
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
        <details className="rounded-xl border border-divider-soft px-4 py-3">
          <summary className="cursor-pointer text-ui-xs font-semibold text-muted">
            {tx('agedit.more.you.can.also.just.ask.in.chat.0eab3a')}
          </summary>
          <div className="mt-4 grid gap-4">
          <FormField label={t('agents.color')}>
            <TextInput
              type="color"
              className="h-10 w-full cursor-pointer rounded-xl border border-divider bg-white p-1"
              value={edit.color || "var(--color-ink)"}
              onChange={(e) =>
                setEdit({ ...edit, color: e.target.value })
              }
            />
          </FormField>
        <FormField label={t('chat.reasoningEffort')} hint={tx('agedit.this.agent.s.default.reasoning.effort.a.d15909')}>
          <ReasoningSelect value={edit.reasoningEffort||""} onChange={reasoningEffort=>setEdit({...edit,reasoningEffort,thinking:undefined})} model={editModels.value.find(item=>item.id===(edit.model||editProvider?.model))} requireCatalog={editProvider?.kind==='codex'} disabled={saving}/>
        </FormField>
        <FormField label={t('agents.maxUtterances')} hint={t('agents.maxUtterancesHint')}>
          <PresetChoice
            ariaLabel={t('agents.maxUtterances')}
            value={String(edit.maxUtterances ?? 0)}
            disabled={saving}
            onChange={(value) => {
              const count = Number(value) || 0;
              setEdit({ ...edit, maxUtterances: count > 0 ? count : undefined });
            }}
            options={[
              { value: "1", label: t('preset.one') },
              { value: "3", label: t('preset.three') },
              { value: "0", label: t('preset.unlimited') },
            ]}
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
          </div>
        </details>
        <Notice message={error}/>
      </div>
      <div className="flex flex-wrap justify-end gap-2 border-t border-divider-soft p-5">
        <Action variant="secondary" onClick={onClose} disabled={saving}>
          {t('agents.cancel')}
        </Action>
        <Action onClick={onSave} disabled={saving||!edit.name?.trim()}>
          <Save size={16} /> {saving ? t('agents.saving') : t('agents.save')}
        </Action>
      </div>
    </DialogPanel>
  </DialogBackdrop>
  );
}

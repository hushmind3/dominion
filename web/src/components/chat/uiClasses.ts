/** Shared Tailwind class strings for the direct/group conversation surfaces.
 * These replace the former @layer components rules in theme.css; colors and
 * sizes come from the design tokens, never literal values. */

/** Composer shell shared by the Chat page and Rooms. */
export const composerWrapClass =
 'shrink-0 bg-surface px-4 pt-2 pb-[max(8px,env(safe-area-inset-bottom))] max-[767px]:px-2.5 max-[767px]:pt-1.5'
export const composerClass =
 'mx-auto w-full max-w-[760px] overflow-visible rounded-[26px] border border-divider-strong bg-surface shadow-[0_8px_30px_color-mix(in_srgb,var(--color-ink)_8%,transparent)] focus-within:border-brand focus-within:shadow-[0_0_0_4px_color-mix(in_srgb,var(--color-brand)_10.2%,transparent),0_8px_30px_color-mix(in_srgb,var(--color-ink)_7.8%,transparent)]'
export const composerInputClass =
 'block max-h-[180px] !min-h-12 !resize-none !rounded-2xl !border-0 !bg-surface !px-5 !pt-3 !pb-0 !text-ui-body !leading-7 !shadow-none !outline-none placeholder:text-muted-placeholder'
export const composerControlsClass =
 'flex items-center justify-between gap-2 px-2 pt-1 pb-2 max-[767px]:gap-1'
export const composerOptionsClass =
 'flex min-w-0 items-center gap-1 [&>div]:min-w-0 [&_svg]:shrink-0 max-[767px]:flex-1 max-[767px]:!gap-0'
export const composerSendClass =
 '!grid size-9 !min-h-9 shrink-0 place-items-center !rounded-full !border-brand !bg-brand !p-0 !text-white hover:!bg-brand-hover'

/** Private Chat transcript message body (Rooms keeps its own message layout). */
export const messageContentClass =
 'min-w-0 break-words font-sans text-ui-lg leading-[1.75] tracking-[-.012em] text-ink-soft [&_p]:my-2 [&_pre]:overflow-x-auto [&_pre]:rounded-xl [&_pre]:bg-slate-950 [&_pre]:p-4 [&_pre]:text-slate-100 [&_code]:break-words [&_ul]:list-disc [&_ul]:pl-6 max-[767px]:text-ui-body max-[767px]:leading-[1.72]'
export const messageContentUserClass =
 'w-fit max-w-full border border-divider bg-surface-warm px-[17px] py-[11px] whitespace-pre-wrap [border-radius:18px_18px_6px_18px] [word-break:break-word] max-[767px]:px-3.5 max-[767px]:py-2.5'
export const messageContentAssistantClass = 'w-full whitespace-normal [word-break:break-word]'

/** Chat/Rooms toolbar switch; the current side keeps its quiet shadow. */
export const conversationSwitchClass =
 'flex flex-none items-center gap-[3px] whitespace-nowrap [&>[aria-current]]:shadow-[0_1px_4px_color-mix(in_srgb,var(--color-ink)_3.9%,transparent)] max-[767px]:[&_svg]:size-3.5'

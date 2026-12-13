/**
 * Readable provider/model text for agent cards and pickers.
 *
 * A device relay names its route `device/<host-id>/<model>`, and the provider
 * record built from it is `DOMINION Cloud · <route>`. Printing both put the
 * same raw hex route on two lines of every card. These helpers split the
 * provider label from the model and shorten the device route to the part that
 * names the model, while the exact id stays available for requests and titles.
 */
export function readableModel(model: string, name?: string | null): string {
  const exact = (model || '').trim()
  const titled = (name || '').trim()
  if (titled) return titled
  if (!exact) return ''
  if (exact.toLowerCase().startsWith('device/')) {
    const slug = exact.split('/').filter(Boolean).pop() || ''
    return slug || exact
  }
  return exact
}

/** True when the provider label already ends with this model route. */
export function providerNamesModel(providerName: string, model: string): boolean {
  const name = (providerName || '').trim()
  const exact = (model || '').trim()
  if (!name || !exact) return false
  return name.endsWith(' · ' + exact) || name.endsWith(' · ' + readableModel(exact))
}

/**
 * One provider line plus at most one model line: the model is never repeated
 * inside the provider label and never printed twice.
 */
export function modelCardLabel(
  providerName: string,
  model: string,
  name?: string | null,
): { provider: string; model: string } {
  const provider = (providerName || '').trim()
  const exact = (model || '').trim()
  const readable = readableModel(exact, name)
  if (!exact) return { provider, model: '' }
  for (const suffix of [exact, readable]) {
    if (!suffix) continue
    const tail = ' · ' + suffix
    if (provider.endsWith(tail)) {
      return { provider: provider.slice(0, provider.length - tail.length).trim() || provider, model: readable }
    }
  }
  return { provider, model: readable }
}

/** Accept only object records from external registry responses.
 * A registry/gateway can return a JSON error object with HTTP 200 or a
 * differently shaped payload. Keep local integrations visible instead of
 * crashing the entire Connections workspace.
 */
export function records<T extends object>(value: unknown): T[] {
 return Array.isArray(value)
  ? value.filter((item): item is T => item !== null && typeof item === 'object' && !Array.isArray(item))
  : []
}

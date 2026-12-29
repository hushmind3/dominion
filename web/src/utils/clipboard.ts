/**
 * Copy text to the OS clipboard. The async Clipboard API can reject even on a
 * click (embedded browsers and WebViews deny write permission). Its rejection
 * is asynchronous, and awaiting it consumes the click's transient user
 * activation, so a legacy copy attempted afterwards also fails. The
 * synchronous copy command therefore runs FIRST while the click is still
 * active; the async Clipboard API is the fallback when that command is not
 * available. Returns whether the text was actually copied so callers can show
 * real feedback instead of failing silently.
 */
export async function copyText(value: string): Promise<boolean> {
  if (!value) return false
  if (legacyCopy(value)) return true
  try {
    if (navigator.clipboard && window.isSecureContext) {
      await navigator.clipboard.writeText(value)
      return true
    }
  } catch {
    // Permission denied or no focused document: report the failure honestly.
  }
  return false
}

function legacyCopy(value: string): boolean {
  try {
    const area = document.createElement('textarea')
    area.value = value
    area.setAttribute('readonly', '')
    area.style.position = 'fixed'
    area.style.top = '0'
    area.style.left = '0'
    area.style.width = '1px'
    area.style.height = '1px'
    area.style.opacity = '0'
    const previous = document.activeElement as HTMLElement | null
    document.body.appendChild(area)
    area.focus()
    area.select()
    area.setSelectionRange(0, value.length)
    const copied = typeof document.execCommand === 'function' && document.execCommand('copy')
    area.remove()
    previous?.focus?.()
    return copied === true
  } catch {
    return false
  }
}

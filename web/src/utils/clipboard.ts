/**
 * Copy text to the OS clipboard. The async Clipboard API can reject even on a
 * click (embedded browsers and WebViews deny write permission), so a hidden
 * textarea plus the legacy copy command is kept as the fallback. Returns
 * whether the text was actually copied so callers can show real feedback.
 */
export async function copyText(value: string): Promise<boolean> {
  if (!value) return false
  try {
    if (navigator.clipboard && window.isSecureContext) {
      await navigator.clipboard.writeText(value)
      return true
    }
  } catch {
    // Permission denied or no focused document: fall back below.
  }
  try {
    const area = document.createElement('textarea')
    area.value = value
    area.setAttribute('readonly', '')
    area.style.position = 'fixed'
    area.style.top = '0'
    area.style.left = '-9999px'
    area.style.opacity = '0'
    const previous = document.activeElement as HTMLElement | null
    document.body.appendChild(area)
    area.focus()
    area.select()
    area.setSelectionRange(0, value.length)
    const copied = document.execCommand('copy')
    area.remove()
    previous?.focus?.()
    return copied
  } catch {
    return false
  }
}

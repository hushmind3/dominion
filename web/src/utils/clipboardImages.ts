// A screenshot or a copied image file becomes an ordinary attachment. Pasted
// text keeps the browser's own behaviour; only image payloads are intercepted.
export const CLIPBOARD_IMAGE_TYPES = ['image/png', 'image/jpeg', 'image/webp', 'image/gif']

export function isClipboardImage(type: string) {
  return CLIPBOARD_IMAGE_TYPES.includes((type || '').toLowerCase())
}

function extension(type: string) {
  const subtype = (type || '').split('/')[1]?.toLowerCase() || 'png'
  return subtype === 'jpeg' ? 'jpg' : subtype
}

function pastedName(file: File, index: number, now: Date) {
  const pad = (value: number) => String(value).padStart(2, '0')
  const day = `${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}`
  const time = `${pad(now.getHours())}${pad(now.getMinutes())}${pad(now.getSeconds())}`
  return `pasted-image-${day}-${time}${index ? `-${index + 1}` : ''}.${extension(file.type)}`
}

/** Image files on a clipboard payload, named and de-duplicated. */
export function clipboardImageFiles(data: DataTransfer | null, now = new Date()): File[] {
  if (!data) return []
  const files: File[] = []
  const push = (file: File | null | undefined) => {
    if (!file || !isClipboardImage(file.type)) return
    const duplicate = files.some(
      (known) =>
        known === file ||
        (known.size === file.size && known.lastModified === file.lastModified && known.name === file.name),
    )
    if (!duplicate) files.push(file)
  }
  // `files` is what macOS and Windows put on a screenshot paste; `items` also
  // carries the image when a site copies one as part of a rich selection.
  for (const file of Array.from(data.files || [])) push(file)
  if (!files.length) {
    for (const item of Array.from(data.items || [])) {
      if (item.kind !== 'file' || !isClipboardImage(item.type)) continue
      push(item.getAsFile())
    }
  }
  return files.map((file, index) => {
    const name = file.name?.trim()
    if (name) return file
    return new File([file], pastedName(file, index, now), {
      type: file.type,
      lastModified: file.lastModified || now.getTime(),
    })
  })
}

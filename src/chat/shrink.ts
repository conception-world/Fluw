const MAX_SIDE = 1568

export function fitSide(width: number, height: number, max = MAX_SIDE): { width: number; height: number } {
  const k = Math.min(1, max / Math.max(width, height))
  return { width: Math.max(1, Math.round(width * k)), height: Math.max(1, Math.round(height * k)) }
}

export const jpegName = (name: string): string => `${name.replace(/\.[^.\\/]+$/, '')}.jpg`

const base64 = (blob: Blob) =>
  new Promise<string>((ok, bad) => {
    const reader = new FileReader()
    reader.onload = () => ok(String(reader.result).split(',')[1] ?? '')
    reader.onerror = () => bad('Could not read the image')
    reader.readAsDataURL(blob)
  })

export async function shrinkImage(src: string): Promise<string> {
  const bitmap = await createImageBitmap(await (await fetch(src)).blob())
  const { width, height } = fitSide(bitmap.width, bitmap.height)
  const canvas = new OffscreenCanvas(width, height)
  const ctx = canvas.getContext('2d')
  if (!ctx) throw new Error('Could not shrink the image')
  ctx.fillStyle = '#ffffff'
  ctx.fillRect(0, 0, width, height)
  ctx.drawImage(bitmap, 0, 0, width, height)
  bitmap.close()
  return base64(await canvas.convertToBlob({ type: 'image/jpeg', quality: 0.85 }))
}

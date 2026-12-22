(async (address, kind, data) => {
  const SIDE = 32;
  if (address.startsWith('data:')) {
    const comma = address.indexOf(',');
    const head = address.slice(5, comma).split(';');
    const body = decodeURIComponent(address.slice(comma + 1));
    kind = head[0];
    data = head.at(-1).trim() === 'base64' ? body : btoa(String.fromCharCode(...new TextEncoder().encode(body)));
  }
  const bytes = Uint8Array.from(atob(data), it => it.charCodeAt(0));
  const file = new Blob([bytes], { type: kind || (bytes[0] === 0x3c ? 'image/svg+xml' : 'image/x-icon') });
  let picture;
  try {
    picture = await createImageBitmap(file);
  } catch {
    // Only an image element reads a drawing.
    const at = URL.createObjectURL(file);
    picture = new Image(SIDE, SIDE);
    picture.src = at;
    try {
      await picture.decode();
    } finally {
      URL.revokeObjectURL(at);
    }
  }
  const [wide, high] = [picture.width, picture.height];
  const times = Math.min(SIDE / wide, SIDE / high);
  const canvas = new OffscreenCanvas(SIDE, SIDE);
  const pen = canvas.getContext('2d');
  pen.imageSmoothingQuality = 'high';
  pen.drawImage(picture, (SIDE - wide * times) / 2, (SIDE - high * times) / 2, wide * times, high * times);
  const drawn = new Uint8Array(await (await canvas.convertToBlob({ type: 'image/png' })).arrayBuffer());
  return btoa(String.fromCharCode(...drawn));
})

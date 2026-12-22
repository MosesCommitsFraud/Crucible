(rate, most) => {
  const canvas = document.createElement('canvas');
  const context = canvas.getContext('2d');
  const chunks = [];
  const ARROW = new Path2D('M4.037 4.688a.495.495 0 0 1 .651-.651l16 6.5a.5.5 0 0 1-.063.947l-6.124 1.58a2 2 0 0 0-1.438 1.435l-1.579 6.126a.5.5 0 0 1-.947.063z');
  const RING = 400, PRESS = 600, KEY = 900;
  const BLUE = '#2563eb';
  let recorder = null, started = null, stopped = null;
  let bytes = 0, full = false;
  let frame = null, cursor = null, ring = null, timer = null;
  let press = null, key = null;

  const drawPress = (left, top, scale) => {
    const over = press.released ? Math.min(1, (performance.now() - press.released) / PRESS) : 0;
    if (over === 1) return void (press = null);
    context.save();
    context.strokeStyle = context.fillStyle = BLUE;
    context.lineWidth = 2 * scale;
    context.beginPath();
    context.arc(left + press.x * scale, top + press.y * scale, 20 * scale * (1 + over / 2), 0, Math.PI * 2);
    context.globalAlpha = 0.9 * (1 - over) * 0.15;
    context.fill();
    context.globalAlpha = 0.9 * (1 - over);
    context.stroke();
    context.restore();
  };

  const drawKey = (middle, bottom, room, scale) => {
    if (key.until && performance.now() > key.until) return void (key = null);
    context.save();
    context.font = `500 ${26 * scale}px system-ui, sans-serif`;
    const wide = Math.min(room - 32 * scale, context.measureText(key.label).width + 36 * scale);
    const high = 54 * scale, top = bottom - 24 * scale - high;
    context.fillStyle = 'rgba(32,32,34,.86)';
    context.beginPath();
    context.roundRect(middle - wide / 2, top, wide, high, 14 * scale);
    context.fill();
    context.fillStyle = 'white';
    context.textAlign = 'center';
    context.textBaseline = 'middle';
    context.fillText(key.label, middle, top + high / 2, wide - 24 * scale);
    context.restore();
  };

  const paint = () => {
    if (!frame) return;
    const fit = Math.min(canvas.width / frame.width, canvas.height / frame.height);
    const wide = frame.width * fit, high = frame.height * fit;
    const left = (canvas.width - wide) / 2, top = (canvas.height - high) / 2;
    context.fillStyle = '#000';
    if (left > 0 || top > 0) context.fillRect(0, 0, canvas.width, canvas.height);
    context.drawImage(frame, left, top, wide, high);
    const scale = wide / frame.points;
    const age = ring ? (performance.now() - ring.at) / RING : 1;
    if (age < 1) {
      context.beginPath();
      context.arc(left + ring.x * scale, top + ring.y * scale, (8 + 18 * age) * scale, 0, Math.PI * 2);
      context.strokeStyle = `rgba(59,130,246,${0.9 * (1 - age)})`;
      context.lineWidth = 3 * scale;
      context.stroke();
    }
    if (press) drawPress(left, top, scale);
    if (key) drawKey(left + wide / 2, top + high, wide, scale);
    if (!cursor) return;
    context.save();
    context.translate(left + (cursor.x - 2) * scale, top + (cursor.y - 2) * scale);
    context.scale(20 / 24 * scale, 20 / 24 * scale);
    context.lineWidth = 2;
    context.lineJoin = context.lineCap = 'round';
    context.fillStyle = '#fff';
    context.strokeStyle = BLUE;
    context.shadowColor = 'rgba(0,0,0,0.25)';
    context.shadowBlur = 2;
    context.fill(ARROW);
    context.shadowColor = 'transparent';
    context.stroke(ARROW);
    context.restore();
  };

  const start = () => {
    const kinds = ['video/mp4;codecs=avc1.640033', 'video/webm;codecs=vp9', 'video/webm'];
    const mimeType = kinds.find(it => MediaRecorder.isTypeSupported(it));
    const videoBitsPerSecond = Math.min(50e6, Math.max(2.5e6, canvas.width * canvas.height * rate * 0.05));
    recorder = new MediaRecorder(canvas.captureStream(rate), { mimeType, videoBitsPerSecond });
    started = new Promise((resolve, reject) => {
      recorder.onstart = resolve;
      recorder.onerror = event => reject(event.error);
    });
    stopped = new Promise(resolve => { recorder.onstop = resolve; });
    recorder.ondataavailable = ({ data }) => {
      if (full || data.size === 0) return;
      // What came before still plays.
      if (bytes + data.size > most) {
        full = true;
        clearInterval(timer);
        if (recorder.state !== 'inactive') recorder.stop();
        return;
      }
      bytes += data.size;
      chunks.push(data);
    };
    recorder.start(1000);
    // The stream only goes on with what is painted, also while the page stands still.
    timer = setInterval(paint, 1000 / rate);
  };

  window.crucible = {
    async frame(jpeg, points) {
      if (full) return false;
      const picture = await createImageBitmap(await (await fetch('data:image/jpeg;base64,' + jpeg)).blob());
      if (!recorder) [canvas.width, canvas.height] = [picture.width, picture.height];
      picture.points = points;
      frame?.close();
      frame = picture;
      paint();
      if (!recorder) start();
      await started;
      return true;
    },
    cursor(x, y, click) {
      cursor = { x, y };
      if (click) ring = { x, y, at: performance.now() };
    },
    // What `input.js` tells.
    input(said) {
      const now = performance.now();
      if ('key' in said) key = said.key ? { label: said.key } : null;
      if (said.up && key) key.until ??= now + KEY;
      if ('x' in said) press = { x: said.x, y: said.y };
      if (said.released && press) press.released ??= now;
    },
    async stop() {
      if (!recorder) return { count: 0 };
      if (recorder.state !== 'inactive') {
        // The last picture has to reach the stream first.
        const video = document.createElement('video');
        video.muted = true;
        video.srcObject = recorder.stream;
        const next = () => Promise.race([
          new Promise(resolve => video.requestVideoFrameCallback(resolve)),
          new Promise(resolve => setTimeout(resolve, 1000)),
          stopped,
        ]);
        const first = next();
        video.play().catch(() => {});
        await first;
        const last = next();
        paint();
        await last;
        video.pause();
        video.srcObject = null;
        if (recorder.state !== 'inactive') recorder.stop();
      }
      clearInterval(timer);
      await stopped;
      return { mime: recorder.mimeType, count: chunks.length, full };
    },
    async chunk(at) {
      const url = await new Promise((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(reader.result);
        reader.onerror = () => reject(reader.error);
        reader.readAsDataURL(chunks[at]);
      });
      return url.slice(url.indexOf(',') + 1);
    },
  };
}

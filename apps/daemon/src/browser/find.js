(words, back, on) => {
  const chosen = getSelection();
  if (!words) {
    chosen?.removeAllRanges();
    return [0, 0];
  }
  if (!on && chosen?.rangeCount) chosen.collapseToStart();
  // Around the end, and also in frames.
  if (!window.find(words, false, back, true, false, true, false)) return [0, 0];

  // The text as one reads it, and where in it the hit begins.
  const flat = (text) => text.toLowerCase().replace(/\s+/g, " ");
  const found = getSelection();
  const hit = found?.rangeCount ? found.getRangeAt(0) : null;
  let said = "";
  let place = -1;
  let follows = false;
  let last = null;
  const texts = document.createTreeWalker(document.body ?? document, NodeFilter.SHOW_TEXT);
  while (texts.nextNode()) {
    const node = texts.currentNode;
    const inside = node.parentElement;
    if (!inside?.checkVisibility({ visibilityProperty: true })) continue;
    let block = inside;
    while (block && getComputedStyle(block).display.startsWith("inline")) block = block.parentElement;
    if (block !== last) said += "\n";
    last = block;
    if (follows) place = said.length;
    follows = false;
    if (node === hit?.startContainer) {
      if (hit.startOffset < node.data.length) {
        place = said.length + flat(node.data.slice(0, hit.startOffset)).length;
      } else {
        follows = true;
      }
    }
    said += flat(node.data);
  }

  const wanted = flat(words);
  let count = 0;
  let active = 0;
  for (let at = said.indexOf(wanted); at >= 0; at = said.indexOf(wanted, at + wanted.length)) {
    count += 1;
    if (at <= place) active = count;
  }
  // What is only in a frame is not counted.
  return [Math.max(count, 1), active];
}

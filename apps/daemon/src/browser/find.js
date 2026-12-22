(words, back, on) => {
  const chosen = getSelection();
  if (!words) {
    chosen?.removeAllRanges();
    return 0;
  }
  if (!on && chosen?.rangeCount) chosen.collapseToStart();
  const said = (document.body?.innerText ?? "").toLowerCase();
  const count = said.split(words.toLowerCase()).length - 1;
  // Around the end, and also in frames.
  return window.find(words, false, back, true, false, true, false) ? Math.max(count, 1) : 0;
}

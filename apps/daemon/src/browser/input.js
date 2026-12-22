(mac => {
  if (window !== top || window.crucibleTellsInput) return;
  window.crucibleTellsInput = true;
  const tell = said => window.crucibleInput?.(JSON.stringify(said));
  const SIGNS = {
    Enter: '↵', Tab: '⇥', Backspace: '⌫', Delete: '⌦', Escape: 'Esc',
    ArrowUp: '↑', ArrowDown: '↓', ArrowLeft: '←', ArrowRight: '→', ' ': 'Space',
  };
  const NAMES = [
    ['ctrlKey', 'Control', '⌃', 'Ctrl'], ['altKey', 'Alt', '⌥', 'Alt'],
    ['shiftKey', 'Shift', '⇧', 'Shift'], ['metaKey', 'Meta', '⌘', 'Win'],
  ];
  // Where the kind of the field cannot be seen, it counts as one for a password.
  const secret = () => {
    let at = document.activeElement;
    while (at?.shadowRoot?.activeElement) at = at.shadowRoot.activeElement;
    return at?.tagName === 'IFRAME' || at?.tagName.includes('-') || at?.getAttribute('type')?.toLowerCase() === 'password';
  };
  addEventListener('keydown', event => {
    if (secret() || ['Dead', 'Process', 'Unidentified', ''].includes(event.key)) return tell({ key: null });
    const held = NAMES.filter(([on, key]) => event[on] || event.key === key).map(it => mac ? it[2] : it[3]);
    if (!NAMES.some(it => it[1] === event.key)) {
      held.push(SIGNS[event.key] ?? (event.key.length === 1 ? event.key.toUpperCase() : event.key));
    }
    tell({ key: held.join(mac ? '' : ' + ') });
  }, true);
  addEventListener('keyup', () => tell({ up: true }), true);
  addEventListener('blur', () => { tell({ up: true }); tell({ released: true }); });
  let down = false;
  const at = (event, more) => tell({ x: event.clientX, y: event.clientY, ...more });
  addEventListener('pointerdown', event => { down = true; at(event); }, true);
  addEventListener('pointermove', event => { if (down) at(event); }, true);
  for (const over of ['pointerup', 'pointercancel']) {
    addEventListener(over, event => { if (down) { down = false; at(event, { released: true }); } }, true);
  }
})

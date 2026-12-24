# 0017: Quiet controls

As of 24 December 2026. Reason: The quiet controls come from [refurnish](https://github.com/maria-rcks/refurnish). This document is about buttons, fields, menus and notices, the composer is in [0016](0016-composer-and-pill.md). Colors and project rail stay. Where this document contradicts [0001](0001-design.md) or [0005](0005-project-rail.md), this one applies.

- **Decided** means: explicitly asked for.
- **Derived** means: concluded from that. May be adjusted without a new question of principle.

## Principle

**Decided:** Controls are flat and quiet as in refurnish (asked for by the user, 24 December 2026).

**Derived:**

- What can be pressed or filled in is only a little of the text color on its background: 8% in dark, 6% in light. Under the pointer, open or switched on, it is 12% and 10%. There are no edges, shadows or shine for it.
- Because it is the text color, the fill fits every background and every theme, also over a picture.
- Whoever asks for more contrast in the system or uses a theme with contrast gets the edges back.
- All measurements are in one place in the theme.

## Buttons

**Derived:**

- A button is 28 px high, the two larger ones are 32 and 36 px. The words are 13 px everywhere, only the very small ones in a row have 11 px.
- The main action keeps the accent color but loses light and colored shadow. Delete is just as flat.
- The color changes under the pointer in 100 ms. When pressed, a button no longer gives way.
- A button for refreshing shows our turning ring as long as it is working. Its arrows no longer turn.

## Fields and pickers

**Derived:**

- Fields for writing and for choosing have the same fill, are 28 px high and have 13 px text.
- If a field has the keyboard, a ring of 1 px in the text color at 45% lies on its edge. Everything else gets 2 px at 60% when used with the keyboard, because there is no text cursor there to help. The system's color for the focus no longer applies, that of a Windows contrast theme still does.
- Cards from which one is chosen have a fine line. The chosen one is filled and carries a check mark where there is room.

## Menus and cards that open

**Derived:**

- Menus, select lists and cards are rounded by 12 px, their rows by 8 px. A row is 28 px high, the text 13/18.
- Highlighting uses the text color instead of a color of the theme.
- The shadow is soft and short: 8 px down, 24 px soft, 24% black, in dark 12, 32 and 70%. Dialogs still lie higher.

## Notices at the top right

**Derived:**

- They stand 12 px from the edge and still keep the card with the thread details clear.
- Icon, words, button and cross stand in one row. What there is to say about it stands below the title next to the icon. The cross no longer sits on the corner.
- A notice that something worked is only as wide as its words.

## Steps and actions

**Derived:**

- The steps of a dialog are text with an arrow in between, the current one a little stronger. There are no numbers and check marks. Pressing a past one leads back.
- The dialog for actions no longer explains itself. Its switches are plain rows of 36 px, and only what has an effect is visible: "Open preview" with an address, waiting only for new worktrees.

# 0001: Basic design

> During the [port](../porting.md), the look of T3 Code and DevBench applies.

> Partly replaced by [0004: Depth and color](0004-depth-and-color.md): window, color, interface font and the structure of several views.

As of 19 December 2026. Based on the answers from the design survey. The logo and wordmark were already settled before that.

- **Decided** means: chosen this way or explicitly asked for.
- **Derived** means: concluded from that, so that `ui/theme` has a complete set of values. May be adjusted without a new question of principle.
- **Open** items are collected in [section 8](#8-open).

All px values are logical pixels at 100% scaling.

What the individual views look like is described in [0002](0002-views.md).

## Summary

| Topic | Decision |
|---|---|
| Direction | Layout with sidebar, conversation and work area. Style of a modern browser: a translucent frame with a calm content card on it. No browser tabs in the window frame |
| Fonts | IBM Plex Sans for the interface, OpenMono for code, both SIL OFL 1.1 |
| Density | medium: 13 px interface, 14 px chat, 12.5 px code |
| Glass | only frame and sidebar, 88% opaque, otherwise an opaque replacement |
| Window | one card with 8 px margin and 10 px rounding |
| Colors | neutral without an accent color, starts with the system setting, themes with an editor |
| Chat | behavior as in OpenCode, diffs open in the newest turn, everything else as one line |
| Icons | Tabler, line style |
| Motion | two levels to choose from, plus "Reduce motion" |

## 1. Font and density

### Interface font

**Question:** Which freely licensed font does the interface get?

**Decided:** IBM Plex Sans.

**Reason:** Geist and Inter are too common. The rounder fonts that were compared did not fit. Plex Sans is similarly neutral but has more angular shapes.

**License:** SIL OFL 1.1, `Copyright © 2017 IBM Corp. with Reserved Font Name "Plex"`. Ship the files unchanged. A modified version, for example with a reduced character set, would not be allowed to carry the name "Plex" without permission. Checked version: `@ibm/plex-sans` 2.0.0.

### Code font

**Question:** Which font for code, diffs and terminal, with or without ligatures?

**Decided:** OpenMono, ligatures off and available as an option in the settings.

**Reason:** Explicitly asked for. Without ligatures, code shows exactly the characters that are in the file.

**License:** SIL OFL 1.1, Copyright Renzhi Li, Ahmed Hatem and Anomaly. Checked version: [v1.002](https://github.com/anomalyco/openmono). Ligatures are controlled by the OpenType feature `calt`. They apply to code blocks, diffs and files. Commands, approvals and terminals always show every character on its own, so that nobody misreads a command.

Both license texts are shipped with the app and named in `tools/licenses.toml`.

### Sizes

**Question:** How large and dense is the default?

**Decided:** medium. The font size stays adjustable.

| Use | Font | Size / line | Weight | Status |
|---|---|---|---|---|
| Interface, lists, buttons | Plex Sans | 13 / 20 px | 400, buttons 500 | size decided |
| Chat text | Plex Sans | 14 / 22 px | 400 | decided |
| Code and diff | OpenMono | 12.5 / 20 px | 400 | size decided |
| Thoughts, expanded | Plex Sans | 13 / 20 px | 400 | derived |
| Secondary text, group titles | Plex Sans | 12 / 18 px | 400 | derived |
| Title of a thread | Plex Sans | 13 / 20 px | 500 | derived |
| Headings in the chat | Plex Sans | 16 / 24 px | 600 | derived |

A list row is 30 px high (decided).

## 2. Glass

### Surfaces and strength

**Question:** Which surfaces are see-through, and how much?

**Decided:** The frame and sidebar are made of glass. Chat and work area lie on an opaque card. The frame is subtle, with 88% opacity.

**Reason:** The background stays visible as a hint. Chat, code and diff colors never depend on the background.

| Value | Dark | Light | Status |
|---|---|---|---|
| Frame color | `#222222` | `#ECECEC` | decided (neutral) |
| Opacity with glass | 88% | 88% | decided |
| Opacity without glass | 100% | 100% | decided |
| Text on the frame | `#EBEBEB` | `#1F1F1F` | derived |
| Secondary text on the frame | `#B0B0B0` | `#555555` | derived |

Secondary text on glass needs its own values. At 88% opacity, the gray of the card reaches only 3.99:1 (dark over white) and 3.44:1 (light over black) in the worst case. The values above reach at least 5.05:1 and 4.82:1.

Menus, command palette and dialogs are opaque (derived). Glass never lies on glass.

### Without glass

**Question:** What happens with reduced transparency and on systems without glass?

**Decided:** On every system the real system glass, otherwise the same layout with an opaque frame in the same base color. The system setting always takes precedence.

| System | Glass | Opaque |
|---|---|---|
| macOS | system material behind the window | "Reduce transparency" |
| Windows 11 from 22H2 (build 22621) | system backdrop via DWM | older versions, transparency effects off, energy saver, high contrast |
| Linux with Wayland | blur by the compositor, if supported | compositor without support, or blur off |
| Linux with X11 | none | always |

Rune offers `WindowBackdrop`, `SystemMaterial` and the query for reduced transparency for this. The app asks for the state that is actually active and not just the platform. Windows itself replaces the background of a window without focus with a solid color. Windows and macOS additionally tint their material, Wayland does not.

## 3. Window and sidebar

**Question:** Card or flat, which dimensions, and how does the sidebar collapse?

**Decided:** one shared card for chat and work area. Only a fine line lies between them. When collapsed, a narrow icon bar remains.

**Reason:** Looks like a modern browser and stays calmer than two separate cards. Projects and running work can be reached even when collapsed.

| Dimension | Value | Status |
|---|---|---|
| Margin of the card at the top, right and bottom | 8 px | decided |
| Distance between sidebar and card | 0 px, the bar has 8 px inside | derived |
| Rounding of the card | 10 px | decided |
| Rounding of buttons, list rows and fields | 8 px | decided |
| Rounding of menus, dropdown lists and messages | 12 px, see [0017](0017-quiet-controls.md) | derived |
| Sidebar open | 260 px | decided |
| Sidebar collapsed | 52 px | decided |
| Rounding of code blocks, diffs and commands | 8 px | derived |
| Rounding of composer and messages | 10 px | derived |
| Rounding of code in text | 4 px | derived |
| Divider in the card | 1 px | derived |
| Header in the card | 44 px | derived |
| Button and field | 28 px high, 10 px padding, see [0017](0017-quiet-controls.md) | derived |
| Surface in the icon bar | 36 × 36 px | derived |
| Spacing | 4, 8, 12, 16, 24 px | derived |

The window corners come from the operating system.

## 4. Colors

### Light and dark

**Question:** What does the app start with?

**Decided:** with the setting of the operating system. Light and dark can be chosen permanently.

### Base tone and accent

**Question:** Which base tone and which accent?

**Decided:** pure gray, black and white without a colored accent. The interface does not have to follow the logo. Personal taste comes through themes.

**Reason:** No conspicuous accent color. The primary action stands out through brightness. Running work is shown by a spinner and not by a colored dot.

This replaces the warm red from section 8 of the plan.

The theme "Monochrome" is the default:

| Role | Dark | Light | Status |
|---|---|---|---|
| Frame | `#222222` | `#ECECEC` | decided |
| Card | `#161616` | `#FFFFFF` | decided |
| Text | `#EBEBEB` | `#1F1F1F` | decided |
| Secondary text on the card | `#9C9C9C` | `#6B6B6B` | decided |
| Line | white 10% | black 12% | derived |
| Code surface, header of blocks | white 4% | black 3% | derived |
| Own message, code in text, active tab | white 8% | black 6% | derived |
| Selected row in the sidebar | white 11% | white 69% | derived |
| Primary action, surface | `#EBEBEB` | `#1F1F1F` | decided |
| Primary action, text | `#161616` | `#FFFFFF` | decided |
| Error text | `#FF8A8A` | `#B3261A` | derived |

Contrast on the card: text 15.2:1 and 16.5:1, secondary text 6.6:1 and 5.3:1, error text 8.0:1 and 6.5:1. Errors always have an icon and text as well.

Below that, Rune's Kit has an even paler text color, which it uses for the explanation line of a menu item, keyboard shortcuts, line numbers and "13 unmodified lines", and it keeps it at only 3:1. On a menu that was 3.7:1 in dark and 3.0:1 in light. Crucible keeps this one at 4.5:1 too, on the card, on whatever opens, and on code (derived).

**More contrast when the system asks for it (derived):** If the system asks for more contrast ("Increase contrast" on macOS, a contrast theme on Windows, "High Contrast" on GNOME), the theme keeps its colors and makes three things stronger: secondary text moves halfway toward the text color, lines move a third of the way there, and the palest text is kept at 7:1. The Kit strengthens its own edges and also keeps the colors in code higher. Crucible does not yet take over the colors of a Windows contrast theme itself.

**Contrast theme of the system (derived):** If the system brings its own colors (Windows: Settings › Accessibility › Contrast themes), Crucible draws with them, and nothing remains of the chosen theme. A contrast theme knows one background and one text color: frame and card are the window, secondary text is text. The primary action takes the color of the selection and the text on it. Every edge (groups, fields, buttons, menus, switches) takes the color the system gives the edge of a button. Whatever is raised, selected or pointed at is the window with a little text color in it (16, 24 and 12%), so that the same text color stays readable on it; taking the color of the selection for this would have required a second text color in each of these places. Glass, shadows and light edges are dropped. Red, green, error and warning stay distinguishable and are kept readable on the window. Two scenes (`contrast-night`, `contrast-desert`) show it with the colors of "Night sky" and "Desert".

**Secondary text on the row pointed at (derived):** In the palette and the command list, the row the keyboard or pointer is on is clearly lighter than its background (17% of the text color in dark). Secondary text reached only 4.0:1 on it, and so did the text on the keys, which have the same background. The theme has its own color for this, which keeps 4.5:1 on this background (7:1 if the system asks for more contrast). Where the secondary text already reaches that, it stays with it.

**Colors that say something, readable where they stand (derived):** The color of the theme, red and green of the line counts, error red and warning yellow were only checked against the card, red and green not at all. But they also stand on lighter backgrounds: a state such as "Connected" in a group, the numbers in the selected tab, an error in a field. The red number in the selected tab reached 4.0:1 in dark, and in Grove only 4.2:1 even on the card. Each of these colors is now moved toward the text color until it keeps 4.5:1 on the card and on its lightest background. In the default theme, this makes the red of the numbers in dark a little lighter (from `#ff2e3f` as drawn to about `#fd5664`), and the color of the theme slightly so. The colors in the code lines of the diff stay as they are.

**Whatever can be pressed measures at least 24 × 24 points (derived, WCAG 2.2, 2.5.8):** This applies to buttons, links, tabs, checkboxes and switches. Where the icon should stay smaller, only the area that takes the pointer grows, and the icon stays in its place. Two cases are exempt, which the rule itself exempts: whatever stands in a line of code (the plus at the edge of the line and "Discard hunk" in the diff are as high as the line, 20 points), and the button with which the Kit closes a dialog (20 × 20 points, alone in its corner). A test goes through every scene.

### Code and diff

**Question:** How colorful is code?

**Decided:** colored as in T3 Code and OpenCode.

**Derived:** The basis is [`@pierre/theme`](https://github.com/pierrecomputer/pierre) 2.1.0, which T3 Code uses too. It is under Apache 2.0. License and `NOTICE.md` come along. The theme from OpenCode is not adopted.

| Role | Dark | Light |
|---|---|---|
| Keyword | `#FF678D` | `#B12251` |
| Text in quotation marks | `#5ECC71` | `#106A2B` |
| Function | `#9D6AFB` | `#693ACF` |
| Type | `#D568EA` | `#912BA7` |
| Number, constant | `#68CDF2` | `#0B5267` |
| Variable | `#FFA359` | `#8F4E17` |
| Comment | `#8A8A8A` | `#5C5C5C` |
| Punctuation | `#8A8A8A` | `#4B4B4B` |
| Diff, number added | `#0DBE4E` | `#0F7A4E` |
| Diff, number removed | `#FF2E3F` | `#D52C36` |
| Diff, bar added / removed | `#0DBE4E` / `#FF2E3F` | `#18A46C` / `#D52C36` |
| Diff, line added | `#0DBE4E` 10% | `#18A46C` 10% |
| Diff, line removed | `#FF2E3F` 10% | `#D52C36` 8% |

Differences from the original: The light syntax colors are darkened using T3 Code's method, because some original values reach only about 3:1 on white. In dark mode, comments and punctuation are raised from `#737373` and `#636363` to `#8A8A8A` (5.2:1).

### Themes

**Question:** How far do themes go in 1.0?

**Decided:** the themes from T3 Code and an editor for your own themes. Instead of "T3 Chat" there is our own theme "Monochrome".

**Reason:** A good start without our own design work. "T3 Chat" is someone else's brand name.

That makes five themes: Monochrome (default), Grove, Ocean, Ember and Iris. Each has a light and a dark version.

| Theme | Mode | Frame | Card | Text | Secondary text | Line | Primary action | Text on it |
|---|---|---|---|---|---|---|---|---|
| Grove | dark | `#21362B` | `#1B2821` | `#FFFAFF` | `#919595` | `#415F4F` | `#69D69A` | `#241523` |
| Grove | light | `#E2EDE7` | `#F3F7F4` | `#241523` | `#746C73` | `#CBD5D1` | `#1B7D50` | `#FFFAFF` |
| Ocean | dark | `#1E2D3B` | `#17212B` | `#FFFAFF` | `#8D8F97` | `#405567` | `#70B9EE` | `#241523` |
| Ocean | light | `#E4ECF2` | `#F5F7F8` | `#241523` | `#746C75` | `#CDD4DC` | `#2672AF` | `#FFFAFF` |
| Ember | dark | `#39281F` | `#291E1A` | `#FFFAFF` | `#968E8F` | `#664C3F` | `#F09A64` | `#241523` |
| Ember | light | `#F3EAE5` | `#F9F7F5` | `#241523` | `#766C74` | `#DDD2CE` | `#AE552A` | `#FFFAFF` |
| Iris | dark | `#272139` | `#1D1929` | `#FFFAFF` | `#8E8A95` | `#4D4366` | `#9D7DF2` | `#241523` |
| Iris | light | `#EDEAF4` | `#F8F7F9` | `#241523` | `#766C76` | `#D6D1DE` | `#7253B9` | `#FFFAFF` |

Source: [T3 Code](https://github.com/pingdotgg/t3code), `packages/shared/src/themePalettes.ts`, commit `36d4d711b79c73eb33131944f73ea4a8c6156484`, MIT, `Copyright (c) 2026 T3 Tools Inc.` The values are converted from OKLCH to sRGB. The other roles are in the same file. The license notice goes into `tools/licenses.toml`.

Text, secondary text and primary action of these four themes reach at least 4.5:1 on their card. But secondary text also stands in fields and in whatever opens, and there the value from T3 Code reaches only 3.5:1 in dark and 4.3:1 in light. Crucible therefore shifts it toward the text color far enough that it reaches 4.5:1 on a field too (derived):

| Theme | Dark | Light |
|---|---|---|
| Grove | `#A7A9AA` | `#70686F` |
| Ocean | `#A4A4AC` | `#706871` |
| Ember | `#ABA4A5` | `#726870` |
| Iris | `#A5A0AA` | `#726872` |

On glass, every theme needs its own secondary text, just like Monochrome (derived):

| Theme | Dark | Light |
|---|---|---|
| Grove | `#BDBDBF` | `#5C525B` |
| Ocean | `#B6B6BC` | `#5D535D` |
| Ember | `#BBB4B6` | `#5E535D` |
| Iris | `#B0ACB5` | `#5E535E` |

In each case this is the secondary text from T3 Code, shifted toward the text color far enough that it reaches at least 4.5:1 even in front of a pure white and a pure black background. Code colors, errors and notices are the same in all themes and are only shifted in the same way where they would be harder to read on a card.

**Editor (derived):** A theme of your own starts as a copy of the chosen one and, like any other, has a light and a dark version. You can set the frame, card, text, secondary text, secondary text in the frame, lines, primary action and its text. Everything else follows from that. An exported file is JSON with `version`, `name`, `dark` and `light`, with the colors in it as `#rrggbb`. A file with an unknown version or an invalid color is rejected.

The editor checks the contrast and warns below 4.5:1 (derived). It checks secondary text on the card and on a field. All colors in the code go through named roles, never through fixed values.

## 5. Chat

**Question:** How do thoughts, tools, commands and diffs appear, and how wide is the text?

**Decided:** The behavior follows OpenCode. Finished steps are shown as one line, only diffs are open. The text is at most 736 px wide, and wider through a setting.

**Reason:** The conversation stays short, yet changes are visible right away. OpenCode collapses changes by default. Here our own choice applies: diffs open.

| Element | Default | Display |
|---|---|---|
| Running thoughts | one line | "Thinking" with a shimmer and the last heading of the thoughts. Expanding shows the text live |
| Finished thoughts | collapsed | "Thought", heading and duration. Expanded in the secondary text color with a line on the left, indented by 12 px. Thoughts that directly follow each other are one line |
| Reading and searching | summarized, collapsed | gray sentence without an icon, for example "Read 3 files, 2 searches" |
| Commands | collapsed | command in OpenMono, duration on the right. Failed commands expand by themselves |
| Older turns | collapsed | "Worked for 48s", with the answer below. Expanding shows all steps and diffs |
| File changes in the newest turn | open | frame with file name, folder, `+` and `−`, with the diff below |
| Subagents | their own line | never hidden in a summary |
| Code blocks in text | open | code surface, 8 px rounding, copy button on hover |
| Own message | open | on the right, filled surface, at most 85% of the text width |
| Answer | open | without a surface, full text width |

The collapsed older turns and the steps without an icon were added on 19 December 2026, see [0002, section 8](0002-views.md#8-conversation-approvals-questions-errors).

Rules:

- Whatever was expanded or collapsed by hand stays that way.
- Expanding and collapsing does not move the reading position.
- An expandable line is 28 px high, the header of a block 32 px (derived).
- Diffs are single-column: line number, 2 px bar on the left, tinted line, no separate column for `+` and `−` (derived). The split view belongs in the work area.
- Files and search results stay reachable by click in the summary too.

The behavior is adopted. Code, brands and themes from OpenCode do not come along.

## 6. Icons

**Question:** Which icon set?

**Decided:** [Tabler Icons](https://github.com/tabler/tabler-icons), line style.

**Reason:** Large selection and somewhat more angular shapes, matching Plex Sans.

**License:** MIT, `Copyright (c) 2020-2026 Paweł Kuna`. Checked version: `@tabler/icons` 3.60.0. Ship only the icons that are used.

| Use | Size | Status |
|---|---|---|
| Lists, buttons, chat | 16 px | derived |
| Narrow icon bar | 18 px | derived |
| Line width in the 24 grid | 1.75 | derived, shown this way in the comparison |

Icons take the text color. Icons without a label get a name for screen readers and a tooltip on hover.

## 7. Motion

**Question:** How much motion?

**Decided:** one setting with the levels "Calm" and "Lively". "Reduce motion" in the system turns both off.

**Reason:** Both variants are wanted.

| Transition | Calm | Lively | Reduced |
|---|---|---|---|
| Color on hover and press | 120 ms | 120 ms (derived) | instant |
| Expanding and collapsing | 200 ms, without overshoot | 300 ms, springy | instant |
| Sidebar | 220 ms | 300 ms, springy | instant |
| "Thinking" | shimmer | shimmer | still text |
| Spinner | turns | turns | still icon with text |

The times for "Calm" and the 300 ms for "Lively" are decided, how they are spread over the individual transitions is derived. There is continuous motion only while work is running. When idle, there is no constant GPU load, as the plan requires.

## 8. Open

1. **Default level of motion.** Suggestion: "Calm".
2. **System material per platform.** On macOS, Rune offers several materials to choose from, on Windows Mica, Mica Alt and Acrylic. Suggestion for Windows: Acrylic, because Mica only tints the wallpaper. Compare on a real device.
3. **Effect of the 88%.** The value comes from a drawn mockup. Because macOS and Windows tint on their own, the opacity may have to be adjusted there.
4. **Secondary text on glass** for Grove, Ocean, Ember and Iris. Decided, see section 4.
5. **Window buttons.** On macOS, at their original size, they need more than the 52 px of the collapsed bar. Possible solutions: place the buttons over the start of the card or make the bar wider there. On Windows and Linux, it is open whether they go in the frame or in the card.
6. **Scope of the theme editor.** Decided, see section 4.
7. **Work area:** minimum and starting width, behavior in narrow windows. Preliminary values in [0002, section 16](0002-views.md#16-lack-of-space).

## Effects on the plan

The [plan](../plan.md) has been adjusted. What changed:

- Section 8, "Color": The warm red for primary action and running work is dropped.
- Section 8, "without textures and effects": The glass on the frame is the exception.
- Section 8, "fixed sidebar": It can be collapsed to an icon bar.
- Section 14, item 4 "Colors of the interface": decided.
- Themes and theme editor are part of the scope of 1.0.

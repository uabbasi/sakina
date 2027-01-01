---
version: alpha
name: Sakina
description: One personal workspace with five starting points. The values below are Calm in dark mode, the default. The Colors section lists all five experiences.
colors:
  primary: "#98e2c9"
  bg: "#0e191b"
  card: "#18272a"
  ink: "#f3f6f1"
  quiet: "#a2b8b7"
  tint: "#203f3b"
  line: "#293d40"
  error: "#ff999b"
typography:
  title:
    fontFamily: system-ui
    fontSize: 30px
    fontWeight: 540
    letterSpacing: -0.032em
  heading:
    fontFamily: system-ui
    fontSize: 19px
    fontWeight: 540
    letterSpacing: -0.032em
  body:
    fontFamily: system-ui
    fontSize: 15px
    fontWeight: 450
  field:
    fontFamily: system-ui
    fontSize: 16px
    fontWeight: 450
    lineHeight: 22px
  label:
    fontFamily: system-ui
    fontSize: 14px
    fontWeight: 600
  small:
    fontFamily: system-ui
    fontSize: 13px
    fontWeight: 450
  caption:
    fontFamily: system-ui
    fontSize: 12px
    fontWeight: 500
  tab:
    fontFamily: system-ui
    fontSize: 11px
    fontWeight: 500
rounded:
  mark: 3px
  tool: 8px
  row: 10px
  control: 11px
  card: 16px
spacing:
  xs: 4px
  sm: 6px
  md: 8px
  lg: 12px
  xl: 16px
  card: 18px
components:
  button-primary:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.bg}"
    typography: "{typography.label}"
    rounded: "{rounded.control}"
    height: 44px
    padding: 13px
  button-action:
    backgroundColor: "{colors.tint}"
    textColor: "{colors.primary}"
    typography: "{typography.label}"
    rounded: "{rounded.control}"
    height: 44px
    padding: 13px
  button-tool:
    backgroundColor: "{colors.bg}"
    textColor: "{colors.quiet}"
    typography: "{typography.label}"
    rounded: "{rounded.control}"
    height: 44px
    padding: 13px
  icon-button:
    textColor: "{colors.quiet}"
    rounded: "{rounded.tool}"
    size: 44px
  field:
    backgroundColor: "{colors.bg}"
    textColor: "{colors.ink}"
    typography: "{typography.field}"
    rounded: "{rounded.control}"
    height: 44px
    padding: 12px
  card:
    backgroundColor: "{colors.card}"
    textColor: "{colors.ink}"
    typography: "{typography.body}"
    rounded: "{rounded.card}"
    padding: 18px
  divider:
    backgroundColor: "{colors.line}"
    height: 1px
  error-text:
    backgroundColor: "{colors.card}"
    textColor: "{colors.error}"
    typography: "{typography.small}"
  tab-bar:
    backgroundColor: "{colors.bg}"
    textColor: "{colors.quiet}"
    typography: "{typography.tab}"
    height: 56px
---

# Sakina native design system

## Overview

Sakina is one personal workspace. Give each mode its own Home screen while keeping the library, search, capture and navigation predictable. Switching experiences preserves content and permissions.

| Experience | First action | Visual language | Control radius | Card radius | Heading |
| --- | --- | --- | --- | --- | --- |
| Calm | Write in today’s note | Pine and mint, a quiet lake or meadow, medium-weight titles and a lotus | 11 px | 16 px | 19 px, weight 540 |
| Pace | Start a 25-minute session | Graphite and orange, bold task title, lightning and play symbols | 7 px | 12 px | 20 px, weight 780 |
| Folio | Plan assignments and deadlines | Warm paper and blue ink, serif note titles, an open book | 8 px | 12 px | 22 px serif, weight 500 |
| Rhythm | Check in with Daybook | White and slate, a misty landscape and expressive mood choices | 20 px | 16 px | 19 px, weight 680 |
| Compass | Review monthly spending | Navy and sky blue, clear month and year, compass needle | 9 px | 12 px | 19 px, weight 620 |

An experience changes its first action, tools, palette, heading type, corner rounding, symbol and landscape. Everything else is shared. Keep names alongside symbols in the experience selector. Each mode has three optional tools. Show only the tools the user has enabled.

This file governs the shared app in `crates/sakina-app`, which draws the same screens on Mac, iPhone, Android and Linux. The web app keeps the five palettes as variables in `web/style.css`. Daybook always opens on white with slate ink, even when the rest of the workspace is dark. Use the original mountain artwork, mood faces and activity icons in the native and Rune web apps. Keep Today, Mood, Log and Trends together at the bottom.

Older screens still carry values outside the lists below. When you change one, move it to the nearest listed value.

## Colors

Use the local palette for all navigation, panels, fields and actions. A new workspace follows the device’s light or dark setting. Choosing a theme in Settings stops that, and Match device theme turns it back on. A workspace saved before this rule keeps its theme, where Folio starts light and the others start dark.

Use background for the page, card for grouped actions, ink for content, quiet for supporting text, accent for action, tint for selection, line for dividers and error for failures.

| Experience | Appearance | bg | card | ink | quiet | accent | tint | line | error |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Calm | dark | #0e191b | #18272a | #f3f6f1 | #a2b8b7 | #98e2c9 | #203f3b | #293d40 | #ff999b |
| Calm | light | #f5f8f5 | #ffffff | #152d28 | #496660 | #09634e | #d9eee6 | #d4e1dc | #ad2032 |
| Pace | dark | #141416 | #222225 | #fbf9f6 | #b6b3b1 | #ff915f | #46271f | #353437 | #ff999b |
| Pace | light | #f7f6f4 | #ffffff | #211d1b | #655e59 | #9e3307 | #ffe6d8 | #e4dcd6 | #ad2032 |
| Folio | light | #f8f5ed | #fffdf7 | #202b46 | #56627a | #314c9a | #e2e8f8 | #dcd9cf | #ad2032 |
| Folio | dark | #191c2b | #24293d | #fff9e7 | #b8bfd4 | #b3c6ff | #303d61 | #393e53 | #ff999b |
| Rhythm | dark | #221925 | #332437 | #fff5f7 | #ceb8c9 | #ffb2cc | #503047 | #49354a | #ff999b |
| Rhythm | light | #ffffff | #f3f7f9 | #1c2b35 | #536776 | #2d4353 | #e4edf2 | #c9d6dd | #ad2032 |
| Compass | dark | #0a1528 | #112440 | #f2f6ff | #a6bbd5 | #77ceff | #163956 | #223855 | #ff999b |
| Compass | light | #f2f6fc | #ffffff | #102847 | #48607a | #075896 | #d9edff | #d1deed | #ad2032 |

- Take colour from `Theme` (`t.bg`, `t.accent` and so on). Write no colour values in a screen. A test in Look fails when this table and the code differ.
- Chart series in `crates/sakina-app/src/ui/finance.rs` and graph categories in `crates/sakina-app/src/ui/network.rs` are data colours. Use them only to tell data apart, never for actions or state.
- Reserve the solid accent for New note in the library. On any other screen, at most one button uses the solid accent. Use quieter actions for tools.
- Keep text contrast at or above 4.5 to 1 across the three solid surfaces. The lowest pair today is 5.0 to 1. The photograph uses a separate shade under white text.
- Dividers are faint on purpose, between 1.3 and 1.6 to 1. Never rely on a line alone to show focus, selection or an error.

## Typography

Use the system font. Size text with `labelled`, `font` or `display_style`, which follow the system text size. Never call `TextStyle::new` for words people read. Use `capped` for labels in a fixed-width space, such as the tab bar. Folio sets titles and headings in its serif. Pick a role from this list before choosing a size.

| Role | Size and weight | Use | Helper |
| --- | --- | --- | --- |
| title | 30 in the experience’s heading type, 26 on phones | The name of a page | `t.look.display` |
| heading | The experience’s heading | Cards and sections | `t.heading` |
| body | 15, weight 450 | Content | `t.body` |
| field | 16, weight 450, line height 22 | Text the user types | `t.field`, `t.text_area` |
| label | 14, weight 600 | Buttons and controls | `t.button`, `t.action`, `t.primary` |
| small | 13, weight 450, quiet | Supporting text | `t.small` |
| caption | 12, weight 500 | Dates and chart labels | `labelled` |
| tab | 11, weight 500 | Tab bar labels | `nav.rs` |

- Use weights 450, 500 and 600, plus the experience’s heading weight. A selected item may be heavier than its neighbours.
- Use sentence case. Set no small capitals or letter-spaced labels above a heading.

## Layout

- Use 4, 6, 8, 12 and 16 for gaps and padding. Cards pad 18 and space their contents 12. Controls in a row sit 8 apart. A title and its supporting line sit 6 apart.
- Keep short fields and actions at least `controls::HEIGHT` high: 44 logical pixels, 48 on Android. Give anything that holds text a minimum height, not a fixed one. Group each note’s title and preview within one hit target.
- On phones place search below the heading. At narrow widths compact Bookmarks and More to labeled icons. Preserve room for the first result.
- Below 760 wide, navigation is a tab bar 56 high with a label under each icon and extra pages under More. From 760, it is a sidebar 216 wide. Keep Notes, Tasks, Learning, Health and Money in that order. Indent pages under the selected mode and pin Settings below the scrolling list.
- Cap the width of every page. A column of text stays at 860 or narrower.

Each platform keeps its own habits. The screens share values and may differ in size and placement.

- Phones: icon buttons are 44 square, 48 on Android. Above an open note show Back, Edit and one menu. Back closes the innermost thing first and never discards a draft. Pressing a button dismisses the keyboard. Respect safe areas, the Android back gesture and the system text size.
- Desktop: icon buttons are 36 square and sidebar rows on Mac are 36 high. Show hover states and keep every action reachable by keyboard.

## Elevation & Depth

Sakina is flat. A card is one step lighter or darker than the page and has a 1 px line. Use no shadows, blur, glass or glow. A layer that covers the page sits above a black scrim at 0.54.

The only gradient is the shade under white text on the welcome photograph.

## Shapes

- Buttons and fields use the experience’s control radius. Cards use its card radius.
- Icon buttons use 8. Navigation rows use 10. Small marks such as bars and swatches use 3.
- A shape inside another uses a smaller radius than its parent.
- Icons are outlines on a 24 grid with a 1.75 stroke and round ends. Draw them at 16 in buttons, 18 to 20 in rows and tools, and 23 in the tab bar.
- Give an icon to actions and navigation. Leave headings and list rows without one unless the icon carries state.

## Motion

Keep normal typing and reading free of recurring animation.

- Changing page or tab is instant.
- A press answers with a colour step: accent at 0.14 on hover and 0.22 on press. The solid accent drops to 0.9 and 0.8. Tab bar items also shrink to 0.94.
- Add movement only when it shows where something went. Keep it at 200 ms or less. Run it once.
- Use no entrance animation when a page opens.
- Follow the system’s Reduce Motion setting.

## Voice & Content Strategy

- Avoid unnecessary secondary labels and descriptions. Let the layout do the explaining.
- A button says what happens: Start writing, Check in, Start review.
- An error says what to do next: “Choose a target between 30 and 10,080 minutes.”
- Label sample content as a sample. Never invent testimonials, logos, user counts or stats. Show the user’s own numbers or none.
- Label a note row with its title and put the folder and date in the description. Give page and section titles the heading role. Show messages above the scrolling page, where they are also announced.
- Put state in the accessible label, as in “Notes, selected”. Draw arrows and check marks as icons and keep them out of label text.

## Components

- Use [Look](crates/sakina-app/src/ui/look.rs) for color pairs, heading type, symbols, rounding and landscapes. Calm retains its original storage name, Still.
- Use [Theme](crates/sakina-app/src/ui.rs) for cards and text, and [shared controls](crates/sakina-app/src/ui/controls.rs) for fields, editors, buttons and icon actions.
- `t.primary` is the solid accent button. `t.action` and `t.button` fill with tint and write in accent. `t.tool` fills with the page colour and writes in quiet.
- `t.card`, `card_header` and `card_footer` build every grouped panel. `t.field` and `t.text_area` build every input and show a 2 px accent ring when focused.
- Pair any icon-only action with an accessible label and help text. `t.icon_button` takes the label and shows it as help.
- When a control is missing, add it to the shared controls. Style nothing in place.

## Do's and Don'ts

Do:

- Give a screen one obvious thing to do. On Home, show the selected mode’s main action first. Reserve writing for Calm.
- Spend an experience’s character on its heading type, accent and symbol. Keep the rest shared.
- Reach for a helper first and a listed value second. Ask before adding a new value.

Don’t:

- Put a card inside a card, or a card around a single line.
- Add a gradient, shadow, glow or blurred panel.
- Give two buttons side by side the same weight.
- Add a badge, pill or counter that carries no state.
- Put an icon on every row, or use emoji as icons.
- Write a subtitle under a heading that already says it.
- Centre a page of content or split it into three equal columns.
- Add a colour to make a screen feel designed.
- Fade or slide content in when a page loads.
- Show made-up numbers, quotes or activity.

## Privacy

Keep private information on its own page until requested. Mood shortcuts appear only with Daybook and mood tracking enabled and at most five active choices. A tap prepares a check-in for review. Compass shows spending by category. Balances and holdings are optional. Keep financial records and check-ins out of Markdown.

## Verification

- Run the [layout and interaction tests](crates/sakina-app/src/ui/notes.rs) and the palette tests in Look: `cargo test --locked -p sakina-app --features sqlite`.
- Run `npx @google/design.md lint DESIGN.md` after editing the values at the top of this file.
- Inspect both appearances. Check the narrow phone, regular phone and desktop layouts with long titles, an active timer and optional tools.
- Check a phone at the largest system text size and with Reduce Motion on.
- Read the Don’t list against a screenshot of the finished screen.

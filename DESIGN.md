# Sakina native design system

Sakina is one personal workspace. Make the first action in Notes feel specific to the experience while keeping the library, search, capture and navigation predictable. Switching experiences preserves content and permissions.

## Five starting points

| Experience | First action | Visual language | Control radius |
| --- | --- | --- | --- |
| Calm | Write in today’s note | Pine and mint, a quiet lake or meadow, medium-weight titles and a lotus | 11 px |
| Pace | Start a 25-minute session | Graphite and orange, bold task title, lightning and play symbols | 7 px |
| Folio | Capture ideas and questions | Warm paper and blue ink, serif note titles, an open book | 8 px |
| Rhythm | Check in with Daybook | Plum and rose, soft corners and expressive mood choices | 20 px |
| Compass | Review monthly spending | Navy and sky blue, clear month and year, compass needle | 9 px |

Use the local palette for all navigation, panels, fields and actions. Folio starts in light mode. Every experience also supports the opposite appearance. Keep names alongside symbols in the experience selector. Each mode has three optional tools. Show only the tools the user has enabled.

## Shared controls

- Use [Look](crates/sakina-app/src/ui/look.rs) for color pairs, heading type, symbols, rounding and landscapes. Calm retains its original storage name, Still.
- Use [Theme](crates/sakina-app/src/ui.rs) for cards and text, and [shared controls](crates/sakina-app/src/ui/controls.rs) for fields, editors, buttons and icon actions. Reserve the solid accent for New note in the library. Use quieter actions for tools. Pair any icon-only action with an accessible label and help text.
- Use background for the page, card for grouped actions, ink for content, quiet for supporting text, accent for action, tint for selection, line for dividers and error for failures. Keep text contrast at or above 4.5 to 1 across the three solid surfaces. The photograph uses a separate shade under white text.
- Keep short fields and actions 44 logical pixels high. On phones place search below the heading. At narrow widths compact Bookmarks and More to labeled icons. Preserve room for the first result. Group each note’s title and preview within one hit target.
- Keep private information on its own page until requested. Mood shortcuts appear only with Daybook and mood tracking enabled and at most five active choices. A tap prepares a check-in for review. Compass opens a blank review template without displaying account balances.

## Verification

Run the [layout and interaction tests](crates/sakina-app/src/ui/notes.rs) and the palette contrast test in Look. Inspect both appearances. Check the narrow phone, regular phone and desktop layouts with long titles, an active timer and optional tools. Keep normal typing and reading free of recurring animation.

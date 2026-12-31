# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

## Users

Sakina is designed first for a household, adults and children, who use it as part of ordinary days: writing notes, planning a day, keeping up with tasks and classes, and tracking habits.

Other people are a secondary audience. They can download it, start without an account and use it on their own.

Open decisions:

- The children's ages, and which pages they use.
- Whether anything is shared between people. Today each device keeps its own workspace, and a paired phone reads what its Mac allows.

## Product Purpose

Sakina keeps notes, tasks, calendar, the Daybook journal and money records in one personal workspace, and helps a person see what is next. It succeeds when someone gets something useful done before granting any access, and later has a reason to return.

## Positioning

Private and local first. Writing, search and planning work on the device with no account and no language model. The person chooses what may leave the device. An answer about a note shows the passage behind it.

When this conflicts with convenience or reach, privacy wins.

## Operating Context

- One Rust app draws the same screens on Mac, iPhone, Android and Linux. A smaller web app runs locally or through a private connection to a Mac.
- Notes are Markdown files in a folder the person chooses, which may be an existing Obsidian vault.
- Calendar, Reminders, Contacts, mail, courses, boards and bank files are optional sources, each with its own permission.
- People arrive with different first needs, so Notes opens on one of five experiences: Calm, Pace, Folio, Rhythm or Compass. All five use the same library.

## Capabilities and Constraints

- Switching experiences never changes content or permissions.
- Features differ by platform. Check `docs/platforms.md` before promising one.
- Answers start on the device. Sending a question to another provider is the person's choice.
- Importing, sharing and restoring show what will happen before it happens.
- The free edition stays useful on its own forever: no trial countdowns, upgrade nags or paywalls on existing records. A one-time Pro purchase may come later. Its contents and price are undecided, so design nothing for it yet.

## Brand Commitments

- Name: Sakina. The journal inside it is Daybook.
- Line in use: "Your life is personal. Keep your AI that way."
- Voice: plain and calm. It offers choices, assigns no roles and never scolds. A pause in tracking is not a broken streak.

## Evidence on Hand

- Fictional sample notebooks and a tour (`docs/looks.md`, `docs/walkthrough.md`), with screenshots in `docs/looks/`.
- Privacy details in `docs/privacy.md`.
- An optional first-week study design in `docs/first-week.md`. Its time targets are hypotheses, not results.
- No testimonials, user counts, press or study results are on hand. Do not invent any.

## Product Principles

1. Useful before any permission, account or model.
2. Private by default. Sensitive records stay on their own page until someone asks for them.
3. Show the source behind every answer and suggestion.
4. One familiar workspace, whichever way a person starts.
5. Words and steps that a child in the household can follow, without talking down to adults.

## Accessibility & Inclusion

- Every main task stays usable at the largest system text sizes.
- Keep the baseline in `DESIGN.md`: text contrast, target size, labels on icon-only actions and Reduce Motion.
- Use plain words. Explain a technical term where it first appears, or leave it out.

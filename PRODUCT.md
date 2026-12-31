# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

## Users

Sakina is designed first for adults and children in a household. Each person needs to catch a thought before it slips away and find it again, sometimes years later. A student might jot down a question between classes. A parent might save a detail from an appointment and need it again at the next visit.

Other people are a secondary audience. They can download it, start without an account and use it on their own.

Two questions remain open.

- Which age groups and activities should we prioritize for children?
- What, if anything, should people share with one another? Today each device keeps its own workspace, and a paired phone reads what its Mac allows.

## Product Purpose

Sakina’s goal is to let people capture a note in seconds and keep it for years. They can start writing without choosing a title, folder or category. Later they can pick up the thought, connect it to other notes or act on it.

The first test is whether someone can save a useful note before connecting a service. The longer test is whether they can find it again without remembering the exact words, understand its context and open the Markdown file outside Sakina.

## Positioning

Quick capture and a lasting personal library belong together. The inbox gives people time to organize later. Plain Markdown files keep their writing usable in other tools. Links, backlinks and search help them follow an idea across years of notes.

Writing, search and planning work on the device with no account and no language model. The person chooses what may leave the device. An answer about a note shows the passage behind it.

When convenience conflicts with privacy, privacy wins.

## Operating Context

- One Rust app draws the same screens on Mac, iPhone, Android and Linux. A smaller web app runs locally or through a private connection to a Mac.
- Notes are Markdown files in a folder the person chooses, which may be an existing Obsidian vault.
- Calendar, Reminders, Contacts, mail, courses, boards and bank files are optional sources, each with its own permission.

### Five ways into one workspace

People can settle into one preferred experience and switch whenever they choose. All five share notes, tasks, calendar and search. On [platforms with a knowledge graph](docs/platforms.md), they share that graph too. Each starts with one main action and a small set of optional tools.

| Experience | What the person wants to do | Where they start |
| --- | --- | --- |
| Calm | Reflect on what matters and live with purpose | Write in today’s note |
| Pace | Make progress on a task | Start a 25-minute focus session |
| Folio | Keep track of questions and coursework | Start a study note |
| Rhythm | Notice patterns in habits and mood | Check in with Daybook |
| Compass | Understand where money went | Start a monthly spending review in a note |

## Capabilities and Constraints

- People can type or dictate a quick note using the Mac shortcut or phone capture tools. Dictation uses the device’s speech service, which may use the network. See [Quick notes](docs/notes.md#quick-notes) for platform differences.
- Quick notes stay in the inbox on the device that captured them. Search and the assistant cannot see them there. People can file one note or the whole inbox. Each entry goes into the daily note for its original date.
- Rediscover brings back up to five notes that have gone at least six months without an edit.
- Switching experiences preserves content and permissions. Each device remembers the tools selected for each experience.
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

1. Let people write first and organize later. Keep capture within reach in every experience.
2. Keep notes useful for years. Preserve readable files, their links and ways to rediscover forgotten ideas.
3. Protect privacy by default. Keep sensitive records on their own page until someone asks for them.
4. Show the source behind every answer and suggestion.
5. Keep one familiar workspace. Changing how someone starts should never require moving their notes.

## Accessibility & Inclusion

- Every main task stays usable at the largest system text sizes.
- Keep the baseline in `DESIGN.md`: text contrast, target size, labels on icon-only actions and Reduce Motion.
- Use words and steps a child in the household can follow without talking down to adults. Explain a technical term where it first appears, or leave it out.

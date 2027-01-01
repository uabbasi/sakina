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

Sakina gives each person a starting point for the work they care about. Use Notes, Tasks, Learning, Health and Money as the five visible names. Keep Calm, Pace, Folio, Rhythm and Compass as internal theme names. Only Notes starts with writing. The other four modes start with a task, study plan, check-in or expense. A useful first session should require no account or service connection. On a return visit people should recognize the work they saved.

**Every experience must earn its first 30 seconds.** From first launch, someone new to Sakina should recognize where to start, do something useful with their own information and understand the result without instruction. [Test each mode separately](docs/product/README.md#the-first-30-seconds). In Compass, even one purchase is enough to start.

## Positioning

Quick capture and a lasting personal library belong together. The inbox gives people time to organize later. Plain Markdown files keep their writing usable in other tools. Links, backlinks and search help them follow an idea across years of notes.

Writing, search and planning work on the device with no account and no language model. The person chooses what may leave the device. An answer about a note shows the passage behind it.

Each mode must be useful with no downloads. Google and Apple are built-in connections on supported devices. People opt in to each service. Community plugins add optional workflows such as routing quick notes to an Obsidian vault. Removing a plugin must leave the person's files usable. See [what ships with Sakina](docs/modules.md#what-ships-with-sakina).

When convenience conflicts with privacy, privacy wins.

## Operating Context

- One Rust app draws the same screens on Mac, iPhone, Android and Linux. On a Mac, opening Sakina in the browser adds a view of the running app. The same workspace, settings and approved connections apply in both windows.
- Notes are Markdown files in a folder the person chooses, which may be an existing Obsidian vault.
- Calendar, Reminders, Contacts, mail, courses, boards and bank files are optional sources, each with its own permission.

### Five ways into one workspace

Read the [five product specs](docs/product/README.md) for the proposed workflows, interaction details and acceptance tests. The table below describes the current starting points.

People can settle into one preferred experience and switch whenever they choose. All five share notes, tasks, calendar and search. On [platforms with a knowledge graph](docs/platforms.md), they share that graph too. Each starts with one main action and a small set of optional tools.

| Experience | What success feels like | Where they start today |
| --- | --- | --- |
| Calm | I can pick up an idea I cared about and see how my thinking changed. | Write in today’s note |
| Pace | Even after an interruption, I know the next step and can finish it. | Choose a task and start a focus session |
| Folio | I can answer a question I missed last time and check my reasoning. | Plan what to study, with an optional subject and due date |
| Rhythm | I can keep a physical or mental health routine that fits my life, even after a break. | Check in with Daybook |
| Compass | I know what’s left after commitments and can explain the amount. | See this month’s budget and trace spending to transactions |

### What the shared workspace should do

Each experience must deliver its [defining outcome](docs/first-week.md#test-each-experience-with-ai-off) with AI off, using records someone can enter locally. Coaching can start with a question the person saved, a date they chose or a comparison with their own history. They can always inspect the source, correct it or stop.

Connecting two parts of Sakina should save a step or improve a decision. A student can reserve time for an assignment in Folio and resume that same task in Pace. A workout can occupy a calendar slot while sets, mood and health history stay private in Rhythm. Link to the original record, respect its permissions and avoid making a second copy. No one should have to change modes to finish.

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

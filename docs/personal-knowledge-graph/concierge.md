# Sakina, your personal concierge

For the features available in the Rune preview, see [Set up Sakina](../onboarding.md) and [Chat](../conversation.md). This design also describes future features.

**Phase 6 design for review.** [Try the conversation](../../prototype/connections/concierge.html) or [explore connections](../../prototype/connections/index.html). Download the HTML files into the same folder and open them in a browser. Both run offline with separate fictional workspaces. Reloading clears each example. The sample replies, media and model labels illustrate the experience. No provider runs, no request leaves the page and no reminder is scheduled.

## The promise

You name your assistant. You choose what it can see, bring a model you trust, and decide what to keep. It can find something you wrote, answer a question about your life, make something with you, and come back when you asked it to. Change models and keep the same assistant.

One conversation should carry across the parts of life that matter to you. A question about the week might start with a meeting, lead to a decision in an old note, and end with a follow-up for Friday. A weekly check-in might connect a goal to what actually happened. You can always see the sources and correct what the assistant remembered.

- **Chat** is where you ask, create, compare, decide and delegate. The assistant has the name you give it. Skip naming and it stays “Your assistant”. Renaming changes the label everywhere without changing identity, history or access.
- **Today** is where the assistant brings back things that need attention. A morning brief, meeting preparation and a follow-up each show why they appeared. You control what it watches, when it can interrupt and how to stop it.
- **Your Personal Knowledge Graph** is the memory you own. Read, correct, export or forget a detail in ordinary Markdown. Keep direct observations, suggestions and your confirmations distinguishable. A conversation can draw on approved knowledge without becoming a permanent addition to it.

## First use

1. **What would you like to call your assistant?** Give it a name or skip. Show one example of the assistant noticing something helpful. Keep model and account setup optional.
2. **What can I help with?** Start in conversation with four examples. Someone can try the whole sample without opening a folder, signing into a provider, or connecting a task list.
3. **Connect only what helps with this request.** Offer a note for a search, a calendar for meeting preparation, or a selected record for a data question. Reuse the [connection choices and limits](first-connections.md). A refusal leaves the conversation usable.
4. **Choose where to run it.** Start on device when available. Keep local search and direct reports available without a model. Offer a supported local model or a provider account the person supplies. Show capability, destination and any cost before using an external service. Keep the current choice visible.
5. **Come back to it.** Let a person approve a single follow-up and see it again in Today. Show what was kept and how to stop it. Let the person change models in between.

## Four jobs in the first experience

| What someone asks | What the assistant should do | Check before release |
| --- | --- | --- |
| “What should I bring to science night?” | Search allowed notes and connections. Quote the relevant line with a link to the original. Offer deeper help separately. | Find the line with networking and models off. Exclude a private folder even from counts. A changed note invalidates the prior excerpt. |
| “How did I sleep last week?” | Use a report to compute totals and averages over explicit dates. A model can explain the result. Follow-up questions keep the dates in context. | With 51 and 47 hours across two seven-night weeks, show 7 h 17 min versus 6 h 43 min. Flag missing nights. A gap is never zero sleep. |
| “Make a science night invitation.” | Offer an image, a short video or audio. Select a capable model independently for each format. Show the prompt, attachments, duration, destination and likely cost. Preview the result, retry, save a local file or discard it. | Exercise all three formats, missing capabilities and cancellation. A retry needs a new cost check. No chat history or private notes go into the prompt by default. Saving, adding to memory and sending are separate choices. |
| “Give me a second opinion.” | Let the person choose two models. Collect the allowed evidence once. Give both the same question and evidence. Show replies side by side, optionally hide names until a choice, and let people reveal them without voting. | Show private inputs and both destinations before either request. Approval for one provider never covers another. No write tools run. Preserve the first answer if the second fails. A preference never silently changes the default model. |

## What stays with the person

The assistant's name, conversation history, confirmed knowledge, active commitments and preferences belong to the workspace. Each has its own retention controls. A model sees only the approved context for the request. Switching providers neither uploads the past nor grants the new provider access. If a local model is unavailable, offer a direct source or ask the user to choose another model. Never fall back to cloud on their behalf.

The [Markdown contract](design.md) governs what the person chooses to keep. The app stores credentials, permissions and actual schedules separately on the device. A written reminder can describe a commitment. Only a user action can authorize a notification, provider request, outgoing message or edit. Recheck access when work runs. Show what happened and where. Disabling a connection stops subsequent reads and invalidates dependent live results. An explicitly kept copy remains visible and removable.

Plugins provide the actual work. A calendar reader, Trello task provider, sleep report, media generator and model can all be replaced independently. The host enforces access across them. A person should never have to choose a different assistant to ask about a different part of life. The same conversation operations should be available from the native app, web and CLI, subject to each device's permissions. No Mac should be required to use a phone.

## What to carry forward

Weeklies already separates finding a passage from analyzing it, calculates reports outside the model, uses different engines for media, and compares answers using common evidence. Carry those behaviors into Sakina through its own services. The standalone product must work without a Weeklies installation, personal server, specific account or preset agent name.

The current [native Ask view](../../crates/sakina-app/src/ui/assistant.rs), [coach memory](../../crates/sakina-coach/src/memory.rs) and [web and CLI search](../application-services.md) provide starting points. The [older conversation UI](https://github.com/uabbasi/sakina/blob/61008b3/Native/CoachRoom.swift) also shows turns and follow-up questions. A shared conversation over approved graph data, general model setup, live creative tools, blind comparisons and scheduled follow-through still need implementation and device tests.

## Test the design

Open the conversation preview, name the assistant, choose **Find a note**, then **Follow up on Friday** and **Keep in preview**. Change the model, rename your assistant and choose **Preview Friday**. The same follow-up should be there. Open Chat and ask about sleep. Choose **Compare answers** to review the shared source, then pick an answer or reveal both. Under **Examples**, try **Create something** for each format.

Run `NODE_PATH="$PWD/target/web-test/node_modules" node prototype/connections/check-concierge.mjs` using the [browser setup](../application-services.md#test-the-browser). This checks the offline walkthrough, including cancellation, source selection and narrow layouts. It cannot establish real provider, privacy, cost or media quality guarantees.

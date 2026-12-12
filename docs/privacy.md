# Your life is personal. Keep your AI that way.

Sakina starts on your Mac. The Sakina app does not send your notes, prompts, answers, finances or health data to its publisher for training, analytics or crash reporting.

## Where answers happen

**Canvas** contacts the school only when you connect or refresh. The private calendar feed link is stored in this Mac’s Keychain. Activity shows the kind of request and its outcome. The feed link and course contents stay out of that entry. The optional bundled Hermes Canvas skill receives up to twenty assignments from your selected course on your Mac. It has no school credential or network transport. When you choose to run Hermes, Settings keeps the exact local tool request and response until you clear activity history.

**A morning-brief skill in Sakina** runs only when you choose **Run on this Mac**. Sakina pairs the reviewed instructions with the current morning brief and records the local request and reply. **Share copy with Hermes** is a separate choice that writes the reviewed file into the selected Hermes profile. An export receipt in Settings includes the file contents. A person can remove the file in Finder. Hermes’ provider settings govern later uses and any copies in its own chat history.

**Only on this Mac** is the starting choice. Sakina searches the vault you selected and gives one matching note passage to Apple Intelligence, Qwen, or Gemma on your Mac. If the model is unavailable, you can read the passage.

**Start on my Mac** gives you the local answer first. If you want ChatGPT’s help, preview the question, note title, excerpt and instructions. You can shorten the quotation or remove the title using **Share less**. **Send to ChatGPT** sends that message to OpenAI through your eligible ChatGPT plan.

**Use my ChatGPT** gives Sakina permission to send each question you ask and one matching passage, including its title, directly to your selected ChatGPT account. You can still preview and shorten the message before asking. Searching for text, connecting a vault and signing in do not send passages. Automatic summaries and the welcome demo run on your Mac in every mode. You can turn automatic summaries off separately.

OpenAI handles sign-in in your browser. Answers appear inside Sakina. OpenAI applies its own terms and data handling. Sakina requests a response with storage disabled. [OpenAI privacy controls](https://openai.com/consumer-privacy/) · [OpenAI sign-in](https://developers.openai.com/siwc/quickstart)

If you previously chose **My subscription**, Sakina starts on your Mac and asks before sending. A previous **No AI** choice stays paused until you choose a mode.

## Check an action

Open **AI & cloud activity** in Settings and select an entry. Local entries show the instructions, exact prompt and completed response. A ChatGPT entry includes the exact outgoing message and JSON request body, the permission used and the completed response. Entries include time, provider, model and outcome, with elapsed time when the operation finishes. Interrupted attempts can remain unconfirmed. Earlier versions saved only metadata, so their prompts and replies are unavailable.

Connection receipts identify which service Sakina tried to reach, why, what kinds of information it sent, and the time and outcome. These include Google account permissions, Calendar, Gmail headers, Drive, Fitbit, Tiller in Google Sheets, Trello board calendars, each subscribed news publisher and optional model downloads from Hugging Face. These services operate under their own connection settings. A Google read can require several requests, each with its own receipt. Connection receipts leave out private links, workbook and message IDs, credentials and returned records. An interrupted request can show an unconfirmed outcome.

ChatGPT sign-in, token refresh, model discovery and sign-out record their operation, time, duration and outcome. Credentials and account details are excluded. The history can contain private note passages and facts from your connected sources. Sakina keeps it in the app’s private Application Support folder on your Mac and excludes it from backups. **Clear activity history** removes all saved AI and connection entries, including their prompts and replies. Clearing during an active request also discards its later completion record. Future activity starts a new history.

Your AI routing preferences live on this Mac. AI settings let you export those preferences as JSON or forget them. The AI choices apply to the same notes and modules when you switch models. Local vault files remain under your control. Signing out of ChatGPT removes local tokens and attempts to revoke the provider grant. Old API key records from an earlier preview can be removed explicitly in AI settings.

The ChatGPT integration uses a narrow part of the CaMeL runtime. Before every text submission, the recipient must have permission for the exact question and excerpt authorized by the selected route. The app also checks the active policy and account. [Implementation and upstream comparison](camel-inference.md)

## Module help

Open **Settings → Module help**, or choose **Ask about this module** while setting up a connection. In the help window you can choose whether to include its setup status and the last two exchanges. Status describes which step worked or failed. Workbook contents, tracker readings and private connection links are excluded. To use your ChatGPT subscription, review the full outgoing message and choose **Send to ChatGPT**. The activity history on your Mac records the request and reply. Module help can explain a fix or draft an improvement for you to review.

## Conversations and messaging

Each conversation uses its selected sources and the text you saved for it. Threads and unsent drafts stay in the running Mac app. Choosing **Remember…** opens an editable preview before writing to the selected vault. Each conversation has its own Markdown note. **Make a to-do…** saves a standard checkbox in `Sakina Tasks.md`. The fictional workspace uses its own conversations.

**Settings → Messaging** offers Signal, Telegram and WhatsApp. Pairing connects one Sakina conversation to one private chat. A linked Signal device receives account traffic. Sakina routes only questions beginning with `/ask` or the older `/coach` in Note to Self. Telegram and WhatsApp deliver messages through their own services. Incoming questions appear in Sakina for you to open. Sending a reply requires reviewing the recipient and exact text. A send receipt appears in **Settings → AI & cloud activity**.

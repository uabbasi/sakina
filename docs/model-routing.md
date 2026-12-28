# Choosing where your assistant answers

The native Rune app starts with **On this device**. You can change this choice in Chat or revisit setup in Settings. Your Apple and Google connections have separate permissions. Connecting a calendar, typing a question or opening a note never asks a model to answer.

| Choice | What happens when you ask |
| --- | --- |
| On this device | Choose a device model. If it cannot answer, you can still search. |
| Ask before each cloud request | Check the recipient, exact message and any quoted passage. You can trim a passage before choosing **Send once**. |
| Smart routing | Sakina shows the destination before you ask. It can send a recognized general question to the ChatGPT plan or API model you confirmed without another review. Personal questions start on this device. |
| Use search without AI | Search and direct lookups still work. Model calls are paused. |

## Try Smart routing

1. Choose **Smart routing** during setup or **Use Smart routing** in Chat. To try the cloud route, first configure a model as described below. With no cloud model configured, you can still try the local route.
2. Type “Why do seasons change?” If a note matches, choose **Use my message alone**. Check the displayed account and model. **Ask in the cloud** sends just that question to your confirmed destination.
3. Ask about a note, use **What’s next today?** or continue an answer. Personal context rules out an automatic cloud request. For an eligible message, you can choose **Review for the cloud** and approve it once. A shorter quote keeps the original note’s privacy level.
4. Try “How has my sleep changed?” or ask about your Personal Knowledge Graph. These requests stay on the device. If you see a warning about a password or access code, remove it before trying again. Use fictional examples for testing.
5. Inspect **AI activity** in Chat. Model requests and replies are saved locally, including approved excerpts. Clearing the conversation and clearing activity are separate actions. Stopping a request cannot recall information a service already received.

Recognition is deliberately limited. A small English vocabulary covers common general questions. Unfamiliar phrases and other languages default to personal. Text checks can miss sensitive wording or flag innocent text. Always check the destination and any preview. Choose **Keep on device** for a firm limit on cloud model use.

## Connect a model

**Device models.** Open the model menu in Chat to choose an available model. Sakina checks whether the operating system can run Apple Intelligence and whether the desktop runtime and expected Qwen or Gemma weights are installed. It verifies the weights before running them. It uses your last available device choice, then Apple Intelligence where available, then a ready desktop model. Android uses Gemini Nano on supported devices. A failed device request never retries in the cloud.

**Splash.** While desktop Chat is open and AI is enabled, Sakina checks the local [Splash server](https://github.com/incoai/splash) on port 8000 every five seconds. The menu offers its loaded model once ready. Sakina never starts Splash or downloads its models. If you use **On this device**, select **Allow providers with review** to use separate services. Choose **Review for Splash** and check the exact prompt before approving. If the server stops or changes models, choose again.

### ChatGPT accounts and models

The desktop preview uses OpenAI’s [Sign in with ChatGPT for open-source and locally hosted apps](https://developers.openai.com/siwc/token-sharing-open-source). [Connect through your browser](onboarding.md#connect-chatgpt) without an API key. Sakina sends requests directly to OpenAI. It never reads credentials from Hermes, Pi or another app.

Open **Settings → ChatGPT plan** or **ChatGPT accounts and models** in Chat.

- **Add another account** lets you connect another account or workspace. Check the short code next to the email when two entries share an address.
- If an interrupted sign-in keeps failing, open **Reload saved accounts** and choose **Start a new connection**. This resets only the unfinished connection.
- **Choose model** loads the models available to the selected account. **Recommended model** uses the first listed model. If a chosen model disappears, select another. After changing accounts or models, choose **Use Smart routing** again to confirm the new destination.
- **Manage usage** opens [ChatGPT usage settings](https://chatgpt.com/settings/usage). Eligible requests use your plan allowance or available credits. A limit can apply to Sakina alone. If your account or workspace is ineligible or you reach a limit, you can still search or use a device model. Sakina never switches billing automatically.
- **Sign out** ends the selected local session. On Mac, Keychain keeps saved accounts across launches. Linux and Windows keep the connection in memory for this session. See [what stays on your device](privacy.md#native-rune-preview).

On Mac or Linux, you can [allow a paired phone to ask about notes](rune-migration.md#permissions-and-saved-destinations). Each send requires review on the phone, even with Smart routing. The computer holds the ChatGPT credentials.

### OpenAI API

API usage is billed separately. For the native preview, supply both settings to the process that launches Sakina. Use a secret manager to inject the key. Launching from Finder may omit shell settings. This preview has no in-app API key entry.

| Variable | Value |
| --- | --- |
| `SAKINA_OPENAI_API_KEY` | Your API key for the intended account |
| `SAKINA_OPENAI_MODEL` | The exact ID of a text model available to that key through the [Responses API](https://developers.openai.com/api/docs/guides/streaming-responses/) |

If a plan is selected, choose **Use my OpenAI API key** in **Settings → ChatGPT plan** to switch. To switch back on Mac, choose **Reload saved accounts** if needed. Choose **Use this ChatGPT plan** for a connected account. Confirm Smart routing again after changing the billing choice, key or model.

The workspace stores an opaque fingerprint for Smart routing. Sakina ignores the generic `OPENAI_API_KEY` variable. It makes no discovery call with the API key and sends `store: false` with the request. A partial configuration disables this cloud path.

### Other integrations

An existing host can provide `SAKINA_CHATGPT_ACCOUNT` and `SAKINA_CHATGPT_PLAN_TOKEN` from a single eligible session. This legacy adapter always requires review. API keys do not enable phone sharing. Ollama, comparisons using your own services and ComfyUI have [separate per-request reviews](conversation.md#use-your-own-desktop-services). Those services can forward data, so sensitive requests cannot use them.

## How native integrations preserve privacy

The `sakina-camel` Rust crate implements the subset of CaMeL used here. A host-owned plan selects a bounded read and may request an answer. The app does not run Python, SQL, arbitrary agent scripts or model-generated tools. The hosted web app and CLI receive no new provider permissions.

| Input | Minimum protection |
| --- | --- |
| Standalone question matching the general grammar | Public, eligible for the confirmed Smart destination |
| Unknown text, notes, Today and continued exchanges | Personal, requires one-time review to share |
| Personal Knowledge Graph, Android external notes folder, recognized sensitive text or a private note | Sensitive, built-in device models only |
| Recognized credentials and access codes | Restricted, no model or model activity entry |

When adding a source or model, follow these rules.

1. Register a typed read in `sakina_camel::agent`. Check live grants and bound the query and result. Keep the source identity local. Treat extracted text as data. It cannot choose a tool, change permission or specify a recipient.
2. Assign a minimum protection level when reading the source. Classify the original before clipping anything, including note paths and properties. Carry the highest level through selection, summaries, replies and follow-ups. The most restrictive input wins.
3. Keep authorization separate from the model recommendation. A one-use permit binds the exact question and excerpt, provider identity, policy and revision. Recheck the source, grants and recipient before a network effect. A missing grant, changed recipient, stale workspace or closed view must stop the request.
4. Use a fixed endpoint and prevent redirects. Show the exact disclosure, record the local activity before submitting and handle cancellation. Keep credentials out of previews and activity. Test all failure paths with fake transports.
5. Run `cargo test --locked --all-features -p sakina-camel -p sakina-chatgpt -p sakina-assistant -p sakina-app`. With the upstream checkout available, set `CAMEL_REFERENCE_ROOT` to its repository root for the five direct-reader parity cases in `Tests/camel-reference.py`. The standalone tests always check grants, including changed text, Unicode, recipient, role order and policy revision.

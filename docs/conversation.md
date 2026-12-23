# Chat with your assistant

In the native app, **Chat** uses the name you choose during setup. You can try the sample day without a sign-in, model or internet connection. Choose **What did we agree at Harbor?** and **Show first match in chat**, then **What’s next today?**. The example reads fictional data. It never runs a model or writes to AI activity.

## Choose a model

Start on your device, ask for a preview before every cloud request, choose **Smart routing** or pause AI. [Choosing where your assistant answers](model-routing.md) explains how to connect a model and check the destination. Smart routing uses only a standalone general question for automatic cloud requests. No personal source goes along with it.

On desktop, choose **Continue with ChatGPT** in an empty Chat to [connect your plan](onboarding.md#connect-chatgpt). Open **ChatGPT accounts and models** to switch accounts or choose a model. Chat shows the current account and whether cloud requests are enabled. **Manage usage** opens ChatGPT settings.

## Find information and follow up

- Type a phrase to search your allowed Markdown notes. The app shows the first matching source and line. You can read the results without a model or keep the first match in the conversation.
- Choose **What’s next today?** for the next visible appointment and the number of tasks due in Today. The answer lists up to eight tasks and respects hidden calendar and task settings. It reflects Today’s current data and may be incomplete.
- On Mac or Linux, open your Personal Knowledge Graph first. Enter a search in Chat, then choose **Search my open knowledge graph**. Note search never adds graph results automatically.
- Choose **Ask about this source** to use a specific result with another question. If it has changed, look it up again. **Continue this answer** adds an excerpt of the selected exchange to your next question. You can inspect that excerpt before asking. For an independent question, choose **Use my message alone**.

Direct lookups run locally. A model answer uses the chosen source or the first note match. Select a supported device model, verified desktop model or a separately configured provider. Availability depends on the device and installed models. The app does not silently retry a local question with a cloud provider.

The last 12 turns stay in the current app session across tabs and model changes. **New conversation** clears them. Model requests and results also go to **AI activity** on this device. Review or clear activity there. Neither action removes copies in other apps. Chat does not automatically make graph entries, create tasks or send messages.

## Compare answers on a desktop

After installing both desktop models and their bundled runtime, enter a question and choose **Compare Qwen and Gemma**. The app gives them the same question and source, one at a time. Pick an answer to reveal both names, or choose **Reveal both models**. The vote stays in the conversation and leaves your defaults unchanged. If just one model answers, its result is still available.

## Use your own desktop services

Choose **Ask me before each cloud request** or **Use Smart routing**, then **My models and creative tools**. The integrations below require a separately running service. They use fixed loopback addresses with no HTTP proxies or redirects. They are disabled when AI is paused or restricted to built-in on-device processing. Each request requires approval. Only use services and workflows you trust. They can keep data, contact other providers and incur charges outside Sakina. Stopping the wait cannot withdraw data a service already received.

**Ollama.** Start your [Ollama server](https://docs.ollama.com/api/generate) on this computer. Type a question and enter an installed model tag in Chat. Choose **Review my question**. To compare models, enter two different tags and choose **Compare my models**. Verify the destinations and exact shared prompt. Approval sends a non-streaming request to `127.0.0.1:11434/api/generate` for each model. Sakina rejects tags containing `cloud`. Check your own server configuration for routing and retention. Do not enter an API key as a tag.

**Images, short videos and audio.** Start [ComfyUI](https://docs.comfy.org/development/comfyui-server/comms_routes) on `127.0.0.1:8188`. For each format you want, test a trusted workflow in ComfyUI and export it in API format. Set exactly one node’s `inputs.text` or `inputs.prompt` value to the literal string `{{prompt}}`. Use a workflow with a save node that writes to the ComfyUI output folder. Set clip duration, quality and model in that workflow. Avoid credentials or private data in workflow files.

Set the corresponding environment variables in the process that launches Sakina. For example, from the root of a source checkout on a desktop with all three files available, run

```sh
export SAKINA_COMFY_IMAGE_WORKFLOW="$HOME/Workflows/image.json"
export SAKINA_COMFY_VIDEO_WORKFLOW="$HOME/Workflows/short-video.json"
export SAKINA_COMFY_AUDIO_WORKFLOW="$HOME/Workflows/audio.json"
cargo run --locked -p sakina-app
```

In Chat, describe what you want in the message field and select a format. Review the description and workflow name. **Approve once** sends your description as a JSON string inside that workflow. It sends no previous turns or note excerpts. The app checks the returned job ID for up to 20 minutes and shows the output filename on success. View or play the file in ComfyUI’s output folder. The app does not copy media into your knowledge graph.

The creative tools accept absolute workflow paths, regular files up to 512 KiB and descriptions up to 8192 bytes. The app expects a standard ComfyUI job ID and a successful history record with an output file matching the selected format. A missing result does not guarantee the service ran nothing. Check its queue before retrying.

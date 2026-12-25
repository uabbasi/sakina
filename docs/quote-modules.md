# Author a quote module

Copy the [Field Notes Quotes example](../examples/field-notes.quote-module.json) and edit it in a text editor. Save a UTF-8 `.json` file. This developer example stays in the repository. For personal quotes, choose your Markdown file in Quote Library. In Sakina, open **Settings → Modules**, choose **Import Quote Module…**, select the file and review it. **Add Module** adds its own sidebar entry. Readers can use its presets, choose a Markdown quote file, or mix both in that module’s **Quote Library**.

| Field | Format |
| --- | --- |
| `version` | Required. Use `1`. |
| `id` | Required and stable. Use lowercase dot-separated components such as `com.publisher.field-notes`. Each component starts with a letter and can contain letters, digits and hyphens. The `sakina.` namespace is reserved. Maximum 80 characters. |
| `name` | Required. The sidebar name, up to 52 characters. |
| `presentation` | Optional. `landscape` shows Sakina’s photos. `readingPage` uses a typeset reading page. The default is `landscape`. |
| `presets` | Required array of 1 to 160 quotes. Each entry needs `text` up to 800 characters. |
| `attribution`, `work` | Optional strings on each preset, up to 160 characters each. |
| `source` | Optional absolute HTTPS link on a preset, up to 2,048 bytes with no embedded credentials. Opens only when a reader selects it. |
| `landscape` | Optional asset name on a preset. Choose `DawnMeadow`, `Tideland`, or `Moonlake`. |

The manifest can be up to 128 KiB, and you can install up to 16 quote modules alongside the built-in Quotes module. Keep the ID steady as you edit your file. Sakina rejects an import whose ID is already installed. To replace a module, remove its installed copy and import the revised file. Removal clears that module’s saved source and daily selection. It leaves the original JSON and any Markdown quote file on disk. The built-in Quotes module can be disabled and enabled separately.

The manifest supplies text and display choices. Sakina copies the reviewed definition locally, never executes the file, and opens source links only on request.

## Use a Markdown file as a quote collection

For a personal collection, choose **Quote Library → Choose Markdown File…** inside the module. It can live inside or outside your vault. **My collection** draws from the file alone. **Mix both** adds that module’s presets to the rotation.

Save the file as UTF-8 Markdown with a `.md` extension, up to 256 KiB. Start each line of a quote with `> `. Put the optional attribution on the final line with `> — `. Separate entries with a blank line. For example,

```markdown
> The long way home goes past the orchard.
> — Field notes

> Take a spare pencil.
```

An existing `Final Quotes.md` can also use the earlier numbered-list format. Choosing a file gives that module read access. **Disconnect collection** returns it to its presets.

## Phone apps

The iPhone and Android apps share the Mac’s seven included readings. Each phone can import one alternate quote module and combine its presets with a personal Markdown collection. iPhone reads its collection from the selected notes folder. Android saves the Markdown collection you select and review. You can return to the included readings on either phone.

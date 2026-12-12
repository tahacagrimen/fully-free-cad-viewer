# CAD Free View for iPhone and iPad

Open a drawing from Files with the plus button, or share it with CAD Free View. The app keeps the imported copy in Documents. The language selector on the Drawings screen defaults to the first iOS language. English, Turkish, German, Italian, Spanish and French are supported. An unsupported first preference uses English. Choosing a language manually keeps that choice until you select **System language** again.

## Photos and voice notes

1. Open a drawing and select **More → Media notes**.
2. Choose **Attach photo** to pick a JPEG or PNG in Files. For audio, choose **Record voice note**. The first time, allow microphone access and tap the button again to begin. Choose **Finish recording** or wait for the two-minute limit.
3. Tap the drawing to place the marker. Each placement is one undo step. Open **Media notes** and select a marker in the list to preview the attachment.
4. Save the drawing. Each attachment is limited to 8 MiB. CAD Free View embeds the original bytes in the drawing, including any metadata in the photo. Sharing the drawing also shares those bytes.

The drawing contains a text marker on the Markup layer and an extension dictionary with the attached data. Use DXF or a DWG version that preserves extension dictionaries and XRECORDs. Other viewers may display only the marker. Exporting a plot renders the marker without embedding the media.

Automation uses `markup.attach` with `at`, `format` (`jpg`, `png` or `m4a`) and a base64 `data` string. `label` and `height` are optional. `markup.media.list` returns the markers and `markup.media` takes the marker’s hexadecimal `handle` to read its attachment.

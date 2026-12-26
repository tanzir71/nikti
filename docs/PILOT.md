# Pilot and local tool providers

Pilot is experimental and initially off. Settings → Pilot contains the switch, site permissions and a local MCP server picker. The built-in retrieval path can read static public HTML, display public links and import an explicitly approved PDF. For a public table, choose **Open in Library** to see the saved cells, source address, file hash and step history. The reader preserves text, headers and merged cells from static HTML. A partial extract is labelled when rows, nested layouts or large cells fall outside the reader’s limits of 150 rows, 64 cells per row and 512 KiB of text per page. Scripts and redirects are disabled. A decision to allow a site affects reading only. A file always needs its own decision.

## Keep Pilot visible over another app

With Pilot enabled, open it and choose **Float Pilot above other windows** in the header before entering a request. Drag the title to move it away from the cells you plan to read. The main workspace keeps its own size and position. Use **Return Pilot to the app** on an empty panel to move back. On displays too small for the panel, use Pilot inside the main window.

Only the focused panel can approve the current job. A floating panel starts empty and cannot take over an existing plan. Opening Pilot again brings the panel forward. Closing the panel stops the current read and cancels its outstanding permission. A completed download or import can remain in the Library. Use **Open in Library** to return to the saved evidence. Window placement and hand-back still await desktop testing.

## Cite a saved row

Open the saved reading in the Library and use the thread button beside a row. The review quotes that row exactly as stored, including trailing zeros. The evidence card links back to the highlighted row. Expand it to see the public address or Excel range and any image saved with the original reading. Opening a review never visits the site or reopens the workbook. For a partial extract, the review also flags the missing context.

## Compare a filing with an earlier copy

Include “compare” or “diff” in a filing request. For example, “Get the latest annual report and compare it with last year’s.” Review the download in the usual way. The final step searches the local Library. Choose the earlier PDF for the same issuer and reporting period, then select **Compare text**. The search can use the file title, saved issuer or period. Check the hash prefixes if two files share a title.

The two columns show wording unique to each version on the same numbered page. Unchanged sentences are omitted. Reordering text across pages can appear as a change. A page with no readable text in either copy is flagged separately. Use the page links to check the original PDFs. The comparison uses indexed text, including OCR with confidence of at least 0.8. It makes no model or website request.

If the earlier PDF is missing, import it in the Library or request it separately. Reopen Pilot and choose **Recent filing comparisons**. The eight most recent eligible requests are listed. A previously chosen PDF is preselected only while its identifier and hash still match. Each comparison adds a step to the new PDF’s import history.

## Voice controls

Tap **Ctrl J** to open Pilot. To dictate a request, hold **Ctrl J** until the panel says **Listening**, then speak. Release either key to finish. You can also hold the microphone button. Dictation lasts up to 30 seconds and requires the local recognition pack. Leaving the window cancels capture. Check the text and public address before choosing **Show plan**. Dictation cannot approve a step.

**Settings → Pilot → Speak short status updates** is off by default. This option requires a build with speech output and the local speaking voice pack. Pilot uses the voice selected in Calls for a small set of fixed English phrases, such as “Review the download in Pilot.” It never reads goals, file names or page text aloud. It skips updates while a call or listening session is active. Use the speaker button in the panel to mute the current session. Closing the panel or switching windows stops playback. Switching off Experimental also turns off spoken updates.

## Choose a plan

Enter a public address and a retrieval request. **Use request keywords** recognises common filing and table requests. When the request is unclear, select **Find a filing** or **Read a table**. A direct PDF address leads to a download decision. A table plan needs the page containing the table. On Windows a request for an open Excel workbook takes you to the range form.

**Ask the on-device model** appears when a loopback model with structured output is ready. Choosing it and pressing **Show plan** sends the request text to that model through the logged inference path. The separate address field, page content and workbook data are excluded. Direct PDF links skip the model. Leave private information out of your request.

The model can suggest a filing or table plan or return an unsupported result. The app supplies the actual steps. A suggestion grants no access. If planning fails, choose a plan manually. Always check the address and steps before allowing a read.

## Reviewing a filing

On a wide window the left side shows public page and PDF links extracted from the approved page. On a narrow window the list stays inside the panel. Pilot shows up to 100 links, with PDFs first. Each page needs a separate review. You can follow up to six pages in one route. **Back to register** and **Previous page** use saved results without sending another request. The highlighted row shows the selected document. Read the full address in the approval card, especially when the download uses a different host. The title, filing date and file size are page labels and can be misleading. The actual download limit is 50 MB. Selecting a link makes no request. Only **Allow once** can start a download, and the decision applies to the address shown.

## Importing an Excel range on Windows

**Excel range** creates a local plan from the exact window title, worksheet name and range you enter. For example, use **Holdings.xlsx - Excel**, **Revenue** and **B4:E9**. The request labels are saved in the local step record. Planning does not query Excel. Choose **Allow once** for values or **Read and save image once** for the optional image. The permission cannot be saved for later or used by a browser provider.

The reader targets one existing, visible, non-elevated Excel window in a standard Microsoft Office 16 installation. It requires the exact title ending in “ - Excel” and a single accessible grid with the entered worksheet name. By default all the cells need to be in view. If your Excel build, language, window title or worksheet does not expose this layout, import the saved workbook through the Library instead.

Choose up to 100 unmerged cells in one rectangle. Keep sensitive data out of the range. The reader stops on protected controls and recognised sensitive labels. These checks cannot identify every secret typed into an ordinary cell. It reads accessible values twice and saves only matching results, with the original range, cell coordinates, step history and a digest of the cell values. Pilot never edits cells, changes focus or uses the clipboard.

**Scroll to these cells if needed** is off by default. If you select it, the approval card lists the change under **View**. For this read only, Pilot can ask Excel to scroll to the last cell and then the first cell if either is off screen. It logs each request. The worksheet may stay in the new position even if the import stops. The entire range must fit in view for both reads. If Excel does not expose those cells or support scrolling to them, bring the cells into view yourself and approve a fresh read. Saving an image is a separate choice.

During the second read, a temporary outline and **Pilot** label mark the approved cells. You can click through the outline. It disappears when the read ends or pauses. If Excel cannot report the cell positions, the label will not fit or another window covers a corner of the range, the outline may be absent. A values-only read takes no image.

**Save an image of these cells** is off by default. Select it before showing the plan. Check the range and the **Save** line before allowing the read. Use a plain grid without panes, overflow text, comments, pictures or overlays. Anything drawn over these cells in Excel might appear in the image. The app asks Excel to render the rectangle into memory. No desktop capture or browser provider is used.

Pilot checks the visible positions and values twice. Windows OCR must also match the combined cell text after removing whitespace. This check can miss changes to cell boundaries or non-text content. OCR cannot supply a figure. If the layout changes, Windows cannot render the region or text recognition fails, the import stops. Try a smaller range or start a new plan for values only.

The Library keeps the cell values, image and image digest with the step record on this device. Open **Saved Excel range image** to compare the display at import with the extracted table. The saved copy stays in the workspace when the workbook changes. This experimental path still needs testing on Windows.

## Taking control

Move the pointer or press a key to pause an approved transfer. Switching away from the panel also pauses it. On Windows, the transfer checks the current session’s last input timestamp during network requests and Excel reads. Press Escape twice within 1.2 seconds to stop. On Windows this also works outside the panel while a plan is open. Pilot samples only the pressed state of Escape. It does not capture typed text or pointer coordinates, intercept other shortcuts or store keystrokes. On other platforms, use the panel to stop. Resume returns to the approval step. A pause cannot undo an import already being committed to the Library.

## Discover a server

The picker is intended for already-installed, trusted programs. No package manager runs during setup. A local program runs with your operating system permissions. Its own network activity is outside the app’s control. The app logs the launch decision. Keep Pilot off or use offline mode when external programs must not run.

1. For [Playwright MCP](https://github.com/microsoft/playwright-mcp), choose the installed Node executable and the server’s local cli.js. The review shows the exact paths and arguments. The profile is separate from your ordinary browser.
2. For [DeskDive](https://github.com/lymvista/DeskDive) or [Freefall](https://github.com/walidboulanouar/freefall), use a reviewed local executable that starts an MCP server over standard input and output without additional arguments. Choose it under **Choose a local server**. A graphical application, a loopback HTTP endpoint and a shell command are not supported by the picker.
3. Inspect the executable, argument list, working directory and digest. Select **Start and list tools** only if they match what you intended. The client pins the selection, initialises the [stdio transport](https://docs.rs/rmcp/latest/rmcp/transport/child_process/struct.TokioChildProcess.html), requests the tool list and disconnects. Discovery uses a restricted environment. By default no tools are permitted.
4. **Forget command** removes the saved consent record. It does not delete software or its profile. Discovery requires another explicit selection to run again.

Arbitrary desktop actions and sites requiring JavaScript are unsupported. External tool output cannot approve a step. No third-party agent is bundled. Compatibility with individual releases still needs an end-to-end check.

## Optional browser preview

Choose **Playwright MCP** under **Settings → Pilot**. Inspect the command and enable **Offer read-only previews in Pilot**. To allow navigation, clicks on selected public links and single-field searches, also enable **Also offer page views and register searches**. Choose **List tools and enable previews**. Registration checks for the required [Playwright MCP tools](https://github.com/microsoft/playwright-mcp#tools). If the executable, command, initializer or required tools change, review the command again.

**No browser** is the default for ordinary reads. For one screenshot, select the provider by its command hash and choose **Read and preview once**. Each use needs a fresh decision even on sites you have previously approved.

- **Text extract** gives the isolated browser the public address and the first complete rows or links that fit. It uses snapshot and screenshot tools. The browser sees escaped text in a new layout.
- **Page view** starts a fresh isolated browser. Pilot opens the reviewed address, follows the one link you selected or submits the search you approved. A [page route](https://playwright.dev/docs/api/class-page#page-route) accepts only one matching main-frame GET. The app requests that exact address through its network gate. The browser receives a [local response](https://playwright.dev/docs/api/class-route#route-fulfill) with scripts, original form controls, images and external styles removed. The rendering can differ from the original. Other page requests are blocked.

The panel and Library show the preview with its public address, source hash and image hash. A preview attached to a PDF shows the register that linked to it. The PDF has its own hash. If a preview fails, ordinary reads can be retried with **No browser**. A second failed attempt at the same step stops the job.

## Search a register

Some registers offer one search box that sends a GET request back to the same site. When Pilot recognises a supported form, enter a public company name or filing title and choose **Review search**. This prepares the address locally. Review the full term and destination, choose a page-view provider and select **Type and search once**. Your term is visible to the provider and the register and becomes part of the saved address. Keep private information out of the search box.

Pilot recreates a blank field for the approved search. A query copied into the starting address, an arbitrary form, hidden fields, a different host and a POST request are unsupported. If a page requires authentication, payment or a one-time code, stop and handle it separately.

The server runs with the permissions of your operating system account. Its isolated profile protects the separation from your usual browser. It cannot sandbox a malicious installation. The app checks the executable, CLI entry point, arguments and initializer before a preview. Dependencies loaded by the provider still require your trust. The provider may keep screenshots or logs in its working folder. **Forget command** revokes future use and leaves saved files in place.

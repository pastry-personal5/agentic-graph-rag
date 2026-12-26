# User guide

Status: Active

Agentic Graph RAG combines photos and videos from multiple Google accounts in a local Neo4j library. The macOS app queues Google Takeout imports, generates photo and video titles and descriptions, and runs Analyze on saved descriptions. Browse imported items by capture time or verified Google Photos order. Use Basic Search for saved text, Ask for questions with citations, and Traverse to explore saved relationships. Index computes vectors from retained thumbnails for visual similarity. Use Correct details to edit metadata and graph findings, and Review to check findings against the images. [Roadmap](roadmap.md)

## Try the search preview

Run `cargo run --quiet -- --search-preview` from the repository root. Press Command–F to focus **Find photos**, enter `coast` and press Return to see the first page of synthetic records. Select a result to see its sample photo when available. Choose **Next page** to see the remaining match. The preview runs without a database or account.

## Open your library

1. Install Neo4j Community 2026.11.0 separately with Homebrew. Set a nondefault password and run the service under your macOS account. Keep `dbms.security.auth_enabled=true` and set `server.default_listen_address=127.0.0.1` in `neo4j.conf`. Dedicate the standard database to this app and stop other writers during first use.
2. Check that only your account can read the Neo4j data and logs and, for HTTPS, its private key. The app checks ownership, link targets, ACLs and the effective access through parent directories. Paths must have a private owner-controlled ancestor or owner-only access at the target. Keep transaction logs under the data directory. Remove group or other write access on writable ancestors of the protected directories and the PID file. A default Homebrew installation can need `chmod g-w /opt/homebrew/var /opt/homebrew/Cellar`. This stops other administrator accounts from adding Homebrew packages.
3. Copy `config/global_config.example.yaml` to `config/global_config.yaml` and set your Neo4j password in quotes. Run `chmod 600 config/global_config.yaml`. The app refuses the file if another account can open it. The password is stored as plain text, so keep the file out of shared backups.
4. Start your service. For the installed Homebrew layout, run `scripts/start-neo4j.sh` in a terminal, then start the app from the repository root with `make dev-run-mac`. The app looks for `config/` in the folder it starts from.
5. Choose **Initialize Library** only after confirming the displayed endpoint and database are the dedicated empty store. Choose **Open Library** if offered for the existing library you want to use. **Cancel** leaves the database unchanged. Later launches check the saved identity automatically.

The app qualifies the Homebrew Apple silicon installation at `/opt/homebrew/opt/neo4j/libexec`, the `neo4j` account and standard database, and the endpoint `http://127.0.0.1:7474` by default. It expects Homebrew’s data in `/opt/homebrew/var/neo4j/data`, logs in `/opt/homebrew/var/log/neo4j`, and the PID file in `run/neo4j.pid` under the installation. [Local library architecture](software-architecture.md#local-library) · [Neo4j macOS installation](https://neo4j.com/docs/operations-manual/current/installation/osx/)

To back up the library, stop Neo4j and run `scripts/backup-neo4j.sh`. It dumps every database into a timestamped folder under `assets/neo4j-graph-backup/`, which Git ignores. Restore one with `neo4j-admin database load --from-path=<folder> <database> --overwrite-destination` while Neo4j is stopped.

### Use the main window

- Choose a destination in the sidebar or the **Navigate** menu. Use Search, Browse and Traverse to explore the library. Use Import, Update, and Analyze to build the library, and Index to enable visual similarity. Use Review to check and fix saved findings.
- Open **Settings** with the sidebar gear, the app menu, or Command–Comma. The window remembers the selected category until you quit.
- Change shortcuts in **Settings → Keyboard Shortcuts**. Select **+** to add one and press the keys, then choose **Apply**. Select **−** to remove one, or the reset button to restore the original. A shortcut needs Command or Control, or can be a function key. For an action that repeats in every row, such as **Undo**, click the row first, or press Tab to reach the list and the arrow keys to choose a row. An outline marks the current row.
- Select **Activity**, **Jobs**, or **Problems** to expand the bottom pane. Use **Collapse bottom pane** to close it. Drag the top divider, or focus **Resize bottom pane** and press Up or Down Arrow. **Activity** records library and job changes for the session. **Jobs** lists running, queued and stopped jobs. **Problems** lists what needs your attention.
- The next session opens with the window size and position, the list pane widths, navigation sidebar state, and the bottom pane height, state and tab you left. Traverse restores its layout mode, inspector width, and saved claim, entity category, and Observed Next filters. The **Statistics** and **Activity Details** windows also keep their size and position, and **Activity Details** its two dividers. A window returns to its default position when its screen is gone. The app saves the layout in `layout.ini` in `~/Library/Application Support/Agentic Graph RAG`. To reset it, quit the app and delete that file.

### Upgrade the library

Import and Browse need the current library schema. If **Import** shows **Upgrade library**, back up the library first.

1. Run the commands shown on the screen in Terminal. They stop Neo4j, save a dump that only you can read, and start Neo4j again. If your service uses a different layout, adapt the commands to it.
2. Select **Retry** when Neo4j is running, then return to **Import**.
3. Select **Choose Backup…** and pick the dump. Confirm that it came from this library and select **Upgrade Library**.

If the upgrade is interrupted, repeat step 3.

### Customize the connection

For a different local layout, add settings next to `password` under `config.backend.neo4j` in `config/global_config.yaml`. Only `password` is required. Override only values that differ from the installed layout. The app rejects unknown settings. It no longer reads `connection.json` or the Keychain item from earlier versions, so move any settings over and delete both.

| Setting | Value |
| --- | --- |
| `password` | The Neo4j password, in quotes. |
| `host` | An IPv4 loopback address, such as `127.0.0.1`. |
| `port` | Neo4j’s local Query API port. HTTP defaults to `7474` and HTTPS to `7473`. |
| `database`, `username` | The dedicated standard database and Neo4j account. |
| `home`, `conf` | Absolute paths to the Neo4j installation and the running service’s configuration directory. |
| `data`, `logs`, `pid_file` | Absolute paths to the running service’s data directory, log directory, and PID file. |
| `tls` | A mapping with absolute `certificate` and `private_key` paths. The certificate is the pinned leaf in PEM format. The private key path is used for access checks. |

For pinned HTTPS, enable Neo4j’s HTTPS connector. Set `dbms.ssl.policy.https.enabled=true` and `dbms.ssl.policy.https.base_directory`, then disable the plain HTTP connector with `server.http.enabled=false`. Use the configured HTTPS private key path in the app settings. Replace the pinned certificate in your settings when you rotate the server certificate. [Neo4j TLS configuration](https://neo4j.com/docs/operations-manual/current/security/ssl-framework/)

### Recover a connection

Select **Recheck** next to **Library connected** to run a manual check. If the status shows a problem, open **Problems** and select **Go to library setup** to focus the available recovery control. A successful check returns you to the selected destination.

- If Neo4j is unavailable or the listener cannot be verified, start the configured service under your account and check the endpoint, PID file, and installation paths. Select **Retry** after correcting the service.
- If the app rejects file access, check the resolved data, log, and TLS key paths, including permissions and ACLs on ancestors. Continue after the owner-only access checks pass.
- If the password changed, update `config/global_config.yaml` and select **Retry**. The app rereads the file for every check.
- If startup or initialization was interrupted, restart the service and select **Retry**. Keep the original database and the app’s private `library-state.json` together. The app uses the recorded identity to resume the approved setup.
- If the app reports a different library, reconnect the original database. For an incompatible schema or a failed required index, check your Neo4j database and use a compatible app version. Keep an occupied database or unresolved initialization intact while investigating.

## AI backends

**Add a backend.** In **Settings → AI backends**, select **Add Backend**, choose its **Type**, and give it an alias. Codex also needs a **Profile Home** folder. **Ollama native chat - Local** connects to `127.0.0.1:8186` and **oMLX Chat Completions - Local** to `127.0.0.1:8196`, both with thinking off. To change that, select the **More** button (⋯) at the end of its row, then **Settings…**. The host must be on this Mac, because the connection is not encrypted. For oMLX, enter an IP address such as `127.0.0.1`, not `localhost`. If your oMLX server needs an API key, set `OMLX_API_KEY`, or add it under `config.ai_backend.omlx.api_key` in `config/global_config.yaml` as the [example file](../config/global_config.example.yaml) shows. Every oMLX backend uses that one key, and Settings never shows it. Select **Test Backend** to send one short prompt and see whether the backend answered. **Read files** and **Run commands** start off.

**Assign tasks.** Open **Settings → AI Task → Task assignments**. In each task card, expand **AI backends**, expand the saved backend you want, and select a model. Choose **Reasoning Effort** when offered. Claude Code shows its pinned model. **Task status** explains whether the selected combination is supported or what needs attention. To reuse one task’s selection, scroll to **Copy task assignment**, select its radio button, and choose **Apply selected backend and model to all tasks**. Each task’s reasoning effort follows its normal model selection rules. Remote backends receive the data needed for the tasks you assign to them.

**Limit and pace calls.** Set **Default call limit** for new jobs in **Settings → AI Task**. In **Settings → AI backends → Throttling**, set the sleep interval after each AI call of a job. **Auto** sleeps half the call duration, and 0 disables throttling. **Parallel requests** sets how many calls a job sends at once, from 1 to 4. It starts at 1. A running import uses a change from its next batch, and other jobs when they start or resume. Organizing labels always sends one at a time. Each parallel request sleeps separately. [AI processing](product-behavior.md#ai-processing)

**Choose a reasoning effort.** Choose **Off** in a task’s **Reasoning Effort** dropdown to disable thinking where the selected model supports it. The other choices depend on the model. A supported positive effort enables thinking for that task. For local models, **Use backend default** follows the backend’s **Allow thinking** setting. Existing local assignments inherit this setting until you make an explicit choice. Qwen4 models and presets support **Off**, **Low**, **High**, and **Extra High**. With thinking enabled and no saved effort, Qwen4 uses **High**. Photo and video assignments can use different backends, models, and efforts.

Task support checks accept unqualified model and effort combinations on implemented one-shot connector paths. You can use listed oMLX model presets, Codex reasoning efforts and Ollama vision models. The provider can still reject a request or return an invalid reply. If the task status is unavailable, check the backend and its selected model, then resume the job.

## Capture place

Configure a [Geoapify Free](https://www.geoapify.com/pricing/) API key in the app's `GEOAPIFY_API_KEY` environment variable or under `config.backend.geoapify.api_key` in the [private global config](../config/global_config.example.yaml). A nonblank environment key takes precedence. Restart the app after changing its environment. A YAML change takes effect on the next lookup.

**Settings → Import → Look up capture places** is on by default. Turn it off before starting a Takeout import to skip place lookups and keep that job from sending coordinates to Geoapify. A Takeout import looks up places for photos and videos. It uses the Takeout sidecar `geoData` location first, then the location embedded in the file, then the sidecar `geoDataExif` location. Sidecar locations are sent to Geoapify too, including locations that Google Photos estimated or that you edited. **Update library** sends only the location embedded in the photo. **Geoapify usage**, below the setting, shows the app's rolling credit estimate and the next eligible lookup time when known.

Browse shows resolved places with attribution. If Geoapify blocks a required lookup, the app saves any valid texts and stops the job. **Resume** retries the pending lookup when eligible. In **Import History**, open the stopped import and select **Continue without capture places…** to skip its pending and remaining lookups. **Stop and resume later** is the default. Places and descriptions already saved stay in the library.

## Import and update Google Photos

1. In **Import**, select **Import Photos** and enter the Gmail name or full Google account email address. Select **Recent Accounts…** to choose an account, or type a prefix and press Tab or Right Arrow when a completion appears. Gmail accounts appear without `@gmail.com` in the app. Select **Choose Export…** to pick the extracted Takeout folder or all ZIP or TGZ parts of one export. Select **Recent Folders…** to reuse a previously checked extracted folder, including folders from earlier sessions. Choosing an entry closes the dialog. Select the trash icon beside an account or folder to remove its suggestion, or **Clear all** to empty that recent list after confirmation. When importing an extracted folder, the app checks `account.yaml` files in that folder and its child folders before counting its photos. If one names a different account, the import fails without importing the export. The failure message shows the Google account textbox value, the `account.yaml` value, and the normalized values the app compared. Set the **Call limit** in **AI call budget** if needed and select **Start Import**. The information buttons beside the four card headings explain their fields, the reimport option, and the AI call budget. The app opens the job in **Import History**. Repeat for each account you want in the library. Keep the export in place until its import is done.
2. For later changes, open **Update**, select **New update** in its secondary sidebar, and choose **Open Google Photos**, sign in to the account you already imported, and open the photo where you want to start. In the browser bar, confirm the account and starting photo, set **Slideshow interval** in seconds, and select **Start slideshow** when available. The field defaults to 15 seconds. For each photo, the app downloads the file at the quality Google Photos has stored and advances after the selected interval, the library save, and the current photo’s description work are complete. Photos backed up with Storage saver can have reduced quality. If a download fails, the slideshow stops and you can resume to retry. Use **Pause slideshow**, **Resume slideshow**, or **Stop slideshow** in the browser bar. The update continues while other windows cover the app or its window is minimized. Closing Google Photos or opening another page in the app stops it, and it doesn’t run while the Mac sleeps. Select **Update history** in the Update sidebar to open a saved run and see its progress.

Reimporting the same Takeout export can fill in source titles and matching fields that older imports did not save. This can improve matching during later updates while keeping the existing library records for unchanged originals.

Below **Choose Export…**, **Reimport previously removed photos** is checked by default. It lets this job import eligible photos from the selected export that were removed before the job was accepted. Clear the checkbox to skip previously removed photos. The choice stays with the job if you stop and resume it.

In **Import History**, **Progress** shows committed export entries and the current phase. A full entry bar can appear while the app is still writing descriptions or verifying the export. **Recent Activity** shows the item whose title and description were saved last, with its photo or video poster image. Before any text is saved, it shows the latest imported photo. Scroll the description to read it. While you’re reading, the photo and text stay until you choose **Show latest**. **AI Usage** shows metered calls and saved descriptions. Choose **Statistics** at the top right for the import’s counts, average speed with and without sleep over the whole import and its last 1, 5 and 15 minutes, time per entry and item, average sleep interval, request sizes, estimated time remaining and active AI backend in a separate window. Its AI figures cover the last seven days, and a value without data shows “Not recorded”. Choose **Activity Details** for a larger window with one item’s preview, metadata, timing, inference details and full text. The photo comes from your export and opens fitted to the window. Pinch, double-click or press Space to zoom to actual size and back, and scroll or drag to move around. The **Preview** thumbnail shows until the photo is loaded, and stays if the export was moved or changed. A photo in a TGZ export can take minutes to load, because its archives are read from the start. Turn off **Settings → Import → Show original photos in Activity Details** to show a photo resized to at most 2,180 pixels. **Previous** and **Next** step through the described items. The window follows new items until you select **Previous**, zoom or read the description, and **Latest** resumes following. Drag its two dividers to resize the text and the details. Scroll **Problems** and **Duplicates** inside their own cards. During an Update library run, the browser bar shows **Visited** after each committed slide, and **Update history** shows the same count for that session.

To delete an entry from **Import History**, click its trash icon and select **Delete**. Imported photos and videos stay in the library. Unfinished imports remain available in **Jobs**. Deleting the last visible import entry for an account also removes it from **Recent Accounts**.

In **Settings → AI Task → Task assignments**, choose a backend and model for **Generate photo title and description**. For photo tasks on **Ollama native chat - Local**, use a loopback IP such as `127.0.0.1`. Import and Update library generate and save both texts from one request using the original Takeout image or verified Google Photos download. If a job stops with description work remaining, keep the export available or reopen the saved slide before resuming. To describe Takeout videos, choose an image-capable **Codex App Server - Remote**, **Ollama native chat - Local**, or **oMLX Chat Completions - Local** assignment for **Generate video title and description**. Check **Task status** for the selected model. Use a literal loopback IP for Ollama image tasks. Import samples up to eight frames from the first eight seconds of each video, one per second, and sends them individually to the selected backend with their elapsed times. Both photos and sampled frames preserve aspect ratio with a maximum long edge of 2,180 pixels. The app can shrink inputs further to fit request limits. Each submitted video frame on a metered backend consumes one call unit. No audio, filename or caption is sent. The saved title comes from the earliest frame, and the description lists one observation per frame in elapsed order. A video whose opening has no usable frame gets one Problem and stays in Browse with its poster. If you stop a job partway through a video, resume sends only the frames that have no answer yet.

**Google Photos order** follows the portions of one account's main timeline observed during updates. [Import and timeline order](product-behavior.md#import-and-timeline-order)

### Duplicates between accounts

The library keeps one item for identical files, even when several accounts hold them. **Browse** shows that item under each of those accounts. A finished import lists such items under **Duplicates** in **Import progress**. Only identical files count, so an edited or recompressed copy is not listed. [Confirm moves and copies](#moves-and-copies-between-accounts) finds those.

The app never deletes anything in Google Photos. To remove a copy, do it yourself in Google Photos. First open the photo in the account you want to keep and check that it is there. The list reflects your imported exports, so it does not change after you delete a photo there.

### Moves and copies between accounts

If you moved or copied photos from one Google account to another, record it here so that the library shows each item once. The app only records what you already did in Google Photos.

1. Open a finished import or update and select **Confirm moves and copies…**.
2. Check **From** and **To**. Select **Swap** if the items went the other way.
3. Choose **Confirm all clear matches…**, or select some clear matches and choose **Confirm selected…**. In the sheet, choose **Move** if the items left the first account, or **Copy** if both accounts keep them.
4. Check the other matches one at a time and choose **Move**, **Copy** or **Not a match**.

After a move, the item no longer appears under its old account in any view, and its counts there drop. Choose **View → Show historical records** to see such items with a **Historical record** label. The setting is off each time you open the app.

To change your mind, open **Decided** in the same view and choose **Undo**, or use **Undo** under **Moves and copies** in **Item details**. If an update later finds a moved item in its old account, the app keeps your decision and shows **Seen again in** that account.

Removing the item that a move led to also deletes that movement history, and the old item becomes current again. The confirmation says so. [Bulk movement between accounts](product-behavior.md#bulk-movement-between-accounts)

### Google Photos browser

**Open Google Photos** is available once your library is open. You sign in on Google's own page. The line above the page names the signed-in account and the open photo or video, or tells you what to do next. **Close Google Photos** returns to where you were and keeps the page open in the background.

- The account must use the address you entered in **Import**. Capitalization does not matter, but dots and plus tags do.
- Open the item from the main Photos timeline. Albums, search results and shared items cannot start an update.
- The browser allows HTTPS links to `*.google.com` and the [additional sign-in endpoints](archive/phase-1/milestone-09-google-photos-browser-architecture.md#page-policy). It blocks new windows, unsolicited downloads, and camera, microphone, location or notification requests. The slideshow downloads only the current photo through its verified update session.
- To sign out, use the account menu on the Google page. The app keeps the session in the private folder `~/Library/Application Support/Agentic Graph RAG/browser`. To remove it completely, quit the app and delete that folder.

## Browse by capture time

Use the bitmap toggle at the top right of the navigation sidebar to collapse it to icons or expand it. Open **Browse** and select **Browse by capture time**, the calendar icon in the narrow bar beside the navigation sidebar. The **Date groups** pane lists **All accounts** and each account, with years, months and days inside. Select one or more nodes to list their items, newest first. Command-click adds or removes a node, and Shift-click selects a range. Option-click a triangle to open or close everything inside it. A day comes from the item's local capture time, or from its capture time in your Mac's time zone. **Unknown capture time** holds items without a capture date, and in the list also items with date-only values or times without a known timezone. Select a row to see its retained image or video poster and source metadata in **Item details**. The **Photo** or **Video** card shows the preview and title. **Findings**, **Captured on**, **Shows**, and **Other metadata** group the description, saved findings and source information. Video findings show supporting frame times under **Seen at**, such as `0:02.340`. Attributed capture places have small buttons that ask before opening the provider or source website.

Select **Browse by Google Photos order**, the list icon, and choose an account to see positions observed during updates. A gap separates sequences whose relative order is unknown. One row shows how many historical records are hidden at that place. **Unverified position** holds items without an observed link. When an item appears more than once in the timeline, each position opens the same item details.

- Use Up and Down Arrow to move through rows. Command-click toggles an item. Shift-click and Shift–Arrow select a range. Command–A in the timeline or **More (•••) → Select all** selects matching items throughout the current view. Browse marks each selected row with a checkmark and shows the full selection count. Escape or **Clear selection** in the **More** menu (•••) returns to the current item.
- Committed items can appear while an import runs. When **Library changes available** appears, select **Refresh** to reload around your current position and keep the current item if it still matches.

## Browse by theme

Open **Browse** and select **Browse by theme**, the tag icon. **Themes** lists the themes, activities and things that at least two of your photos or videos share, most items first. Singular and plural forms count as one theme. Translations and synonyms stay separate rows, but can share a concept. Select a theme or a concept to list its items, newest first.

- Choose an account, or show only themes, activities or things. **Filter themes** finds a theme by part of its name, or by a whole word in singular or plural form.
- Themes come from **Analyze**. When items are waiting for it, the panel shows how many, and **Analyze…** opens the setup for them.
- Choose **Tree** to see themes under their concepts, such as Plants → Trees → oak, or **Flat** for one list. A concept counts each item once. Open or close it with its triangle or the Left and Right arrow keys. The app remembers the choice.
- **People** also holds photos with people whom Analyze didn't name. Named people stay out.
- **Search for this theme** looks for the same word in saved titles, descriptions and findings.
- To move an item out of a theme or into another one, use **Correct details…** on the item.
- **Select all** covers the items loaded so far. Use **Load more** to include others.
- The list updates by itself, about every 10 seconds at most while a job runs. With a very large library, a read can take up to about 16 seconds.

### Organize labels into concepts

An AI job places each label once in a fixed list of about 55 concepts. Concepts then work in Browse by theme, Basic Search and Traverse. Ask doesn't use them yet.

1. In **Settings → AI Task**, choose a backend and model for **Organize labels**.
2. In **Browse by theme**, select **Organize…**.
3. Choose **Waiting labels** for labels without a concept, or **All labels** to place earlier AI choices again, for example with a better model.
4. Check the call limit and select **Start**. You can stop, resume or cancel the job, and placements saved so far stay.

Each request holds up to 40 labels. Each label goes with at most 160 characters from one saved description, so that the model can tell its meaning. A label that fits no concept stays in the list by itself.

To correct a placement, select the theme, choose **Change concept…**, and pick another concept or **No concept**. Later jobs keep your choice. A theme that is just another name for its concept, such as “trees” in **Trees**, joins the concept's row. To move such a label, select the concept, choose **Change concept…**, and pick the label if there are several.

## Analyze

1. In **Settings → AI Task → Task assignments**, assign a backend to **Build graph triples from descriptions**.
2. Open **Analyze** in the sidebar or select **Go to Analyze** when a completed import or update shows items waiting for analysis. Choose **New analysis** in the narrow Analyze sidebar, then choose an account or **All accounts**, then choose **Waiting items** for unanalyzed or changed descriptions, or **All items** to include items already analyzed.
3. Check the estimates and select **Start analysis**. The job fixes its item list when it first runs. Choose **Analysis history** in the Analyze sidebar to open a run, follow its progress, or check the scrollable **Problems** card for item failures. Select **View details** beside an item to read the explanation.

Analyze uses saved photo and video text and supporting local evidence. For a video it cites the frame observations, so each finding links to the frames that show it. A successful rerun replaces the earlier AI findings. If the backend cannot repair some citations, Analyze may publish the claims it can verify. [AI processing](product-behavior.md#ai-processing)

### Search the web

Analyze can look up things and places that it reads about in a photo or video. It saves what a thing is called, where it is, who made it, or a short note, each with the web page it came from. These findings are provisional, and none of them says where or when a photo was taken.

1. Turn on **Settings → Web search → Search the web during Analyze**. It is off by default, and unavailable while the Analyze backend may read files or run commands.
2. Searches use Wikipedia, which needs no account. To use Tavily first, add its key as `config.backend.tavily.api_key` in the [private global config](../config/global_config.example.yaml) or as `TAVILY_API_KEY` in the app's environment. Wikipedia takes over when Tavily can't be used.
3. Select **Test** to check both services. This uses one Tavily search.

The searches are short texts from saved descriptions, which can include people's names. Tavily may use them to improve its services. Each search counts toward the job's call limit, with at most two lookups for each item. Results are saved and reused.

**Settings → Web search → Cache** shows how much is saved and where. The folder it shows is the whole library database, so don't delete it. To clear only the saved searches, select **Clear cache…** and confirm. Findings already saved with photos and videos stay. Searches that an unfinished Analyze job still needs also stay.

Items that are already analyzed gain web findings only when you analyze them again with **All items**. In **Browse** and **Traverse**, a finding from the web shows the passage, the page's title and address, and the date. The link opens the page in your browser after you confirm.

## Correct photo and video details

Select an item in **Browse** or **Search**, or select a media node or claim in **Traverse**. Choose **Correct details…**. Edit the title, description, capture time or place, or add, replace or reject findings. Enter a date as `YYYY-MM-DD` or a timestamp such as `2026-06-07T12:10:00+09:00`. Save the changes together.

**Rename entity** changes the display name across linked items. **Separate occurrence** creates a distinct identity for the selected finding. Owner corrections take precedence when Analyze runs again. Inspect competing AI findings in the item's details or in the relationship's **Evidence** tab.

If an import stops for conflicting owner edits, select **Resolve corrections…** in **Problems**. Save a choice for each conflict and resume the import.

## Review findings

Review compares the saved findings of analyzed photos and videos with their images and fixes them automatically. Your own corrections are always kept.

1. In **Settings → AI Task → Task assignments**, assign a backend that accepts images to **Review graph triples**. It receives a saved preview of each photo and of each sampled video frame.
2. Open **Review** and choose **Not reviewed** or **All analyzed items**, an account and optional capture dates as `YYYY-MM-DD`. To review particular items, select them in **Browse** or **Search** and choose **Review selected…**, or choose **Review…** in the item's details.
3. Check the matching count and select **Start review**. Items waiting for analysis are left out. Videos imported by an earlier version have no saved frame previews. Import their export again to add them.

**Review history** shows the progress of each run and its **Changes** as they are saved. Each change gives the values before and after and the reason. Select **Show evidence** for the supporting text, or **Show in Browse** for the item. **View change** beside a finding in Browse or Traverse opens the change behind it.

Select **Undo** to reverse one change. After the job stops or finishes, **Undo all changes…** reverses the rest. Newer edits are kept. Later analyses and reviews don't repeat a change that you undid. [Review](product-behavior.md#review)

## Index photos for visual similarity

Provision the approved DINOv2 Core ML package outside the app checkout. Keep the model package intact at `~/Library/Application Support/Agentic Graph RAG/Models/dinov2.mlpackage` or launch the app with `AGR_DINOV2_MODEL` set to its absolute path. The app verifies the qualified artifact before loading it. The upstream DINOv2 weights and license notices are listed in the [encoder research](archive/phase-1/milestone-18-image-encoder-research.md#conversion-and-artifact-provenance).

Open **Index**, select **All accounts** or an individual account, and choose **Start indexing**. The job uses retained thumbnails, runs on this Mac and uses zero metered calls. **Stop** keeps progress and **Resume** continues the same work set. New imports and updated thumbnails become eligible for a later Index job. If indexing fails, select **View progress** in Problems to see the job. Import or update photos to repair missing thumbnails.

Select a photo in Browse or Search and choose **Find similar photos**. The account filter applies to the results and the source photo stays fixed until you choose another anchor. **Back to search** restores the previous text search. Index coverage describes the available thumbnail vectors. Reopen the app to recover a missing or failed app-owned vector index from its saved vectors. Approximate similarity can miss eligible matches and does not establish photo identity.

## Find and explore photos

Open **Search → Basic Search** or press Command–F. Enter words from a photo or video’s saved title, description, caption, capture place, or Analyze findings. Press Return or choose **Search**. Every word must match somewhere on the item. A word that names a concept, such as “plant” or “식물”, also finds items whose labels are under it, such as “oak”, after the direct matches. Search ignores case, recognizes common English plurals, and uses spellings saved with the item. A title match ranks ahead of a match found only in the description or other details.

Choose **All accounts** or one account above the results. Select an item to see its preview and available detail cards, such as **Findings**, **Captured on**, **Shows**, and **Other metadata**. Choose **Load more** for the next page. Command-click toggles a result, and Shift-click selects a range. Command–A selects the loaded results. Use **Clear selection** to return to one item. [Photo Search](archive/phase-1/milestone-17-photo-search-overview.md)

## Ask about your library

In **Settings → AI Task → Task assignments**, choose a supported backend for **Answer questions about the library**. Open **Search → Ask**, choose an account or **All accounts**, and type a question. Press Return to send or Shift–Return for a new line. For a question about a particular photo or video, select it in Basic Search and choose **Ask about this item**.

Open **Reasoning** to see how Ask interpreted your question and checked saved evidence. Select a citation or a supporting item to inspect its saved excerpt and video timestamp when available. **Back to Chat** returns to the conversation. Counts describe matching records in the selected scope. A **Tentative finding** label indicates that the answer relies on a provisional relationship.

**Stop** ends delivery for the current turn. **New Chat** clears the conversation after confirmation. A question uses its own account scope and uses no job allowance. Closing the library clears the chat. Ask reads saved library evidence without making web lookups. [Ask workspace](ux-ask-information-architecture.md)

## Explore the graph

Select a photo or video in **Browse** or **Search**, then choose **Show in Graph** in the toolbar above its preview. The item becomes the root in **Traverse**. If you open Traverse directly, it remembers the current root until you close the app or switch libraries. With no root, choose **Go to Browse** to pick an item.

- Select a node to see its **Relationships**. Double-click it to focus **Graph details**, where cards group the selected node, relationship sets, and evidence. Select a relationship on the canvas or in the list to see its **Evidence**, including saved excerpts, video timestamps, and links to supporting media.
- Use **Expand** or the node’s **+** control to load more neighbors. Use **Collapse** or **−** to release that expansion. **Show more** in Relationships reads more rows independently of the visible canvas.
- Expand a theme to see its concept, and a concept to see its photos and broader or narrower concepts. The line to a photo shows the label, such as “oak”.
- The graph holds 60 nodes and 120 relationships. When an expansion needs room, the app closes the expansions that you used least recently and says how many. It keeps the root, your selection, the way to it and nodes that you moved. **Undo** brings the closed ones back, until the next change to the graph.
- Choose **Focus here** to make the selected node the root. Use **Back** to restore the previous graph. Drag the background to pan, and choose **Fit graph** to bring the visible scene into view.
- Switch between **Radial** and **Force-directed**. In Force-directed, drag a node to place it or choose **Rearrange** to recalculate the layout. Use **Filters** to hide relationship types, concepts or entity categories in both views. The app remembers the layout and saved filters across launches. The **Similarity** filter applies during this session.
- Use **Show in Browse** on a media node or supporting item to open it in capture order. **Observed Next** reports adjacency recorded in a specific Google Photos account. When items are waiting for analysis, **Go to Analyze** opens the job setup.

Traverse reads the saved library. Exploring uses no AI calls. [Graph workspace](ux-graph-information-architecture.md)

## Check library coverage

Open **Status** from the navigation sidebar. **Overall** displays the local item counts for each account and the unique library. Select a column heading to sort and select an account name to open **Per-account**. Photos shared between accounts contribute to each account's total and to the unique library once.

Per-account shows photo and video counts, remaining processing work, import and update source coverage, description and place coverage, analysis, and photo indexing. Waiting counts each unfinished item once, even when it needs several stages. Analyzed includes completed analysis that found zero supported triples. Indexing covers photos.

**Next transitions** counts the verified links the app currently holds from the main Google Photos slideshow, including links through historical records that remain in the library. **Overall** shows the library total and each account’s count. **Per-account** shows the selected account’s count in the **Library** card.

The **Analyze triples** column and Analysis card count currently retained effective tuples from Analyze. **Web triples** shows how many of them cite a web page.

The **Takeout photos** and **Takeout videos** columns show file counts from the account's most recent recorded Takeout inventory. Per-account also shows the scan time and other file count. The import records these counts before adding media, using the selected folder or archive parts. Album copies count as separate files. Unknown older scans display an em dash.

The bitmap task buttons open setup for the selected account. Import Photos fills in the account address. Analyze and Index select eligible waiting work. For Update, switch the embedded Google Photos browser to the requested account and open an eligible photo. Start the operation from its setup. Per-account shows matching jobs, their scope and current status, and why they stopped. Use **View progress** to open a job.

Counts update as local library changes commit. Choose **Refresh** to recheck coverage immediately. If a refresh fails, Status retains the last successful counts and timestamp and disables task setup until coverage is current.

## Manage your library

In **Browse** or **Search**, select an item and choose **Remove from library…** above its preview. The confirmation lists every affected account.

To remove many items at once, select nodes in **Date groups** and choose **Remove selected from library…** from its three-dot menu, or select items in the list and choose **Remove selected from library…** from the **More** menu. In Google Photos order, the trash icon sits above the list. In **Search**, select results and choose **Remove selected from library…** beside the selection count. The confirmation shows how many items will go and how many of them are also in other accounts, which lose them too. **Cancel** is the default. Confirming starts a removal job in **Jobs**, where you can stop, resume or cancel it between items. It removes only the items counted in the confirmation, so items imported later stay. Browse refreshes automatically once a job with saved removals finishes, stops, is canceled or fails. Each removed item appears in **Removed items** on its own. Removal clears the local data for those accounts. The item stays in Google Photos, and older backups may still contain it.

In **Browse**, choose the **Removed items** trash icon in the Browse view bar beside the navigation sidebar. Select **Allow reimport** beside an entry to clear its removal markers for future imports and updates. Takeout jobs can also use **Reimport previously removed photos** for their selected export. The library may miss a new source it has never linked to the item. [Import and timeline order](product-behavior.md#import-and-timeline-order)

## Manage jobs

Use **Jobs** to follow progress and call usage. Import setup and the **Start slideshow** bar of Update library show the default **Call limit**, the calls the job needs and **Use default**. The estimate stays unknown when the eligible photo count is unknown and the job may use a metered backend. **View progress** opens the job's counts and issues. One job runs at a time, and only one copy of the app can run a library's jobs. **Stop** saves your place, and **Resume** puts the job at the front of the queue. **Cancel job…** ends the job and keeps what it already saved. If a job reaches its call limit, raise the limit on that job and select **Resume**. Check **Problems** for items that need attention. A newer finished import for the same account clears the older import's problems.

Quitting the app stops its running and queued jobs. Select **Resume** on each one after reopening. If an export moved or changed, select **Choose Export…** on the stopped job, then **Resume**.

To start the next step automatically, turn on **Analyze new items when done** before you start an import or update, or **Review when done** before you start an analysis. Set its **Follow-up call limit** separately. In the browser bar of Update, the limit opens in a popover when you turn the option on. Select the info button beside the option to open it again. When the run is done, a separate job for only its new results joins the end of the queue. A run that you stop adds nothing until you resume it and it finishes. For Update library, that means the slideshow must reach the end. **View progress** opens the added job from the first run, and the first run from the added job. [Job controls](product-behavior.md#jobs-and-the-job-queue) · [Automatic follow-up jobs](product-behavior.md#starting-the-next-step-automatically)

## Diagnostics

App diagnostics are stored in `~/Library/Logs/Agentic Graph RAG/` with seven-day retention. Set `AGENTIC_GRAPH_RAG_LOG_LEVEL` before launch to change the minimum log level. From the repository root, `make run-trace` enables TRACE. [Application diagnostics](archive/phase-1/milestone-03-scaffolding-architecture.md#application-diagnostics)

Find `component=ai_backend` and match `call_id` to follow a request through its response. Inference traces show input sizes, elapsed time, outcome, and diagnostic codes. Model listing and capability checks report result counts and readiness stages. Logs exclude prompts, model output, image data, profile paths, and credentials.

With TRACE enabled, find `component=analyze` for item failures, job failures, and blocked jobs. Each entry includes the stage and reason code. For item failures, the Problems card explains that same cause. If the failure includes a `call_id`, use it to find the matching `ai_backend` request and response from the same app run.

Find `event=response_rejected` for the specific validation rule, such as `invalid_json` or `unknown_input`. For repairable claim contract errors, find `event=response_validated` with `repair_rule`, `repair_claim`, and, when applicable, `repair_citation`. The trace includes the response source, original and retained byte counts, reply limit, and whether this was a repair. For malformed JSON, it reports the error category and location. For invalid claims, it includes the zero-based claim and citation positions, required-key failures, field types, lengths, controlled predicate/type values, and the referenced input's relative index and field when available.

Find `event=response_validated` for the verified-finding and mismatch counts. Each response event identifies the resulting action (`published`, `repair`, `fallback`, `failed`, or `skipped`). These events contain diagnostic codes and counters only.

## AI exchange history

Describe, Analyze, Review, and Ask record the request and available response content from their AI calls in `~/Library/Application Support/Agentic Graph RAG/ai-exchanges.sqlite3`. Capture runs independently of TRACE logging and uses the actual rendered text and structured output available to the app. Image inputs are described by their format, dimensions, byte count and digest. Each exchange expires 168 hours after capture. The app removes expired private payloads on launch and periodically while running, and excludes them from its supported reader. Removal from the library also clears exchange runs dependent on the removed item.

From the repository root, with the normal library configuration, run the following local commands. The reader uses the bound library and reconciles item-removal receipts before exposing content.

```sh
cargo run --quiet -- --ai-exchanges health
cargo run --quiet -- --ai-exchanges list
cargo run --quiet -- --ai-exchanges list --id JOB_ITEM_TURN_OR_ATTEMPT --payloads
cargo run --quiet -- --ai-exchanges list --stage analyze_repair --payloads
cargo run --quiet -- --ai-exchanges examples --id TURN_OR_JOB
cargo run --quiet -- --ai-exchanges labels --id EXCHANGE_ID
```

The list shows up to 200 ordered records. Use `--after CAPTURED_UTC_MILLISECONDS,ID` from the last row for the next page. The list also accepts `--kind`, `--backend`, `--outcome`, `--since`, and `--until`. Times are UTC milliseconds. Request IDs begin with `exchange:`. A matching response or rejection has the same ID with `:terminal` appended. The capture state distinguishes a recorded terminal, a missing terminal after known settlement, and a pending or interrupted request. Health is available without a library connection and lists storage size, capture gaps and incomplete requests.

For a recent failed Analyze item, inspect by its job or item ID, then read the request, response, validation, repair and publication entries in order. For Ask, use the turn ID and inspect the question, planner calls, graph retrieval results, synthesis evidence, validation and delivery. A cache or local clarification can have a turn without a backend exchange. If storage fails before an AI call is sent, the job stops and preserves its call allowance. After resolving the storage problem, choose **Resume**.

To record explicit human feedback, pass one JSON object on standard input to the feedback command. The chosen exchange is the target for a preference comparison, and the alternative identifies the other completed reply to the same effective input.

```sh
printf '%s
' '{"source":"human","kind":"rating","rating":"positive"}' |
  cargo run --quiet -- --ai-exchanges feedback --id EXCHANGE_ID
printf '%s
' '{"source":"human","kind":"preference","reason":"Better supported answer"}' |
  cargo run --quiet -- --ai-exchanges feedback --id CHOSEN_ID --alternative REJECTED_ID
```

Use `kind: "correction"` with the corrected result and optional rationale. To retract feedback, use `kind: "retract"` and `supersedes: "FEEDBACK_ID"` against its original target. Corrections made in **Correct details** can be recorded automatically when the affected claim identifies its original AI attempt. The examples reader exposes recent labeled responses, comparable preference pairs, validation and workflow context, and image-reconstruction flags for future evaluation and learning.

Full-payload inspection and example output contains unredacted private data. Keep it on your Mac and within the exchange retention window. The regular Neo4j backup does not include this database. OS backups and snapshots may independently retain older app files.

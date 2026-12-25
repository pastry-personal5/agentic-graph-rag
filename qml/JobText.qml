import QtQuick
import "google-accounts.js" as GoogleAccounts

/// Words for job states, reasons and issues.
QtObject {
    function placeRetry(job: var, usage: var): string {
        if (job?.reason !== "place_credits" && job?.reason !== "place_limited")
            return ""
        return [usage?.next ? qsTr("Next lookup at %1").arg(when(usage.next)) : "",
            job.reason === "place_limited" && (usage?.providerRetryUnknown ?? true)
            ? qsTr("Geoapify retry time unavailable.") : ""].filter(part => part !== "").join("\n")
    }

    readonly property var reviewKinds: ["corrected", "merged", "removed", "added", "confirmed", "uncertain"]

    function reviewKind(kind: string): string {
        switch (kind) {
        case "corrected": return qsTr("Corrected")
        case "merged": return qsTr("Merged")
        case "removed": return qsTr("Removed")
        case "added": return qsTr("Added")
        case "confirmed": return qsTr("Identity confirmed")
        case "uncertain": return qsTr("Marked uncertain")
        default: return qsTr("Changed")
        }
    }

    function reviewChange(change: var): string {
        const from = change.from ?? change.to ?? ""
        const to = change.to ?? change.from ?? ""
        // Removing an item also deletes the values that only it had.
        if (to === "")
            return reviewKind(change.kind)
        switch (change.kind) {
        case "corrected": return qsTr("Corrected “%1” to “%2”").arg(from).arg(to)
        case "merged": return qsTr("Merged “%1” into “%2”").arg(from).arg(to)
        case "removed": return qsTr("Removed “%1”").arg(from)
        case "added": return qsTr("Added “%1”").arg(to)
        case "confirmed": return qsTr("Confirmed the identity of “%1”").arg(to)
        case "uncertain": return qsTr("Marked “%1” as uncertain").arg(to)
        default: return qsTr("Changed “%1”").arg(to)
        }
    }

    function reviewScope(scope: var): string {
        if (scope?.selected)
            return qsTr("Selected items")
        const items = scope?.all ? qsTr("All analyzed items") : qsTr("Items not reviewed")
        if (scope?.from && scope?.to)
            return qsTr("%1, captured %2 to %3").arg(items).arg(scope.from).arg(scope.to)
        if (scope?.from)
            return qsTr("%1, captured from %2").arg(items).arg(scope.from)
        return scope?.to ? qsTr("%1, captured until %2").arg(items).arg(scope.to) : items
    }

    /// The account, or what a job covers instead.
    function subject(job: var): string {
        return job?.reviewScope?.selected && !job.origin ? qsTr("Selected items")
            : GoogleAccounts.display(job?.account) || qsTr("All accounts")
    }

    /// Which labels a run that organizes them covers.
    function scope(job: var): string {
        return job.conceptsAll ? qsTr("All labels") : qsTr("Waiting labels")
    }

    /// The run that added a job.
    function origin(job: var): string {
        switch (job?.origin?.kind) {
        case "import": return qsTr("Added by an import")
        case "update": return qsTr("Added by an update")
        case "analyze": return qsTr("Added by an analysis")
        default: return ""
        }
    }

    /// The job that a run adds when it is done, or why it added none.
    function followUp(job: var): string {
        const next = job?.followUp
        if (!next || ["canceled", "failed"].includes(job.state))
            return ""
        const review = next.kind === "review"
        if (job.state !== "done")
            return (review ? qsTr("When this is done, a review job is added with a call limit of %L1.")
                : qsTr("When this is done, an analysis job is added with a call limit of %L1.")).arg(next.limit)
        if (!next.id)
            return review ? qsTr("There was nothing to review, so no job was added.")
                : qsTr("There was nothing to analyze, so no job was added.")
        if (next.items === 1)
            return review ? qsTr("A review job was added for 1 item.") : qsTr("An analysis job was added for 1 item.")
        return (review ? qsTr("A review job was added for %L1 items.")
            : qsTr("An analysis job was added for %L1 items.")).arg(next.items)
    }

    function webSearch(on: bool): string {
        return on ? qsTr("Web search: On. Adds up to 2 lookups and 1 more AI call per item.") : qsTr("Web search: Off")
    }

    function title(job: var): string {
        const name = ownTitle(job)
        switch (job.origin?.kind) {
        case "import": return qsTr("%1 · after import").arg(name)
        case "update": return qsTr("%1 · after update").arg(name)
        case "analyze": return qsTr("%1 · after analysis").arg(name)
        default: return name
        }
    }

    function ownTitle(job: var): string {
        if (job.kind === "review")
            return qsTr("Review · %1").arg(subject(job))
        if (job.kind === "remove")
            // A job that was just queued has no counts yet.
            return job.removeSummary ? qsTr("Remove from library · %1").arg(job.removeSummary)
                : job.analysisProgress?.total ? qsTr("Remove from library · %L1 items").arg(job.analysisProgress.total)
                : qsTr("Remove from library")
        if (job.kind === "index")
            return qsTr("Index · %1").arg(GoogleAccounts.display(job.account) || qsTr("All accounts"))
        if (job.kind === "concepts")
            return qsTr("Organize labels · %1").arg(scope(job))
        if (job.kind === "analyze")
            return qsTr("Analyze · %1").arg(GoogleAccounts.display(job.account) || qsTr("All accounts"))
        return job.kind === "update" ? qsTr("Update library · %1").arg(GoogleAccounts.display(job.account))
            : qsTr("Import · %1").arg(GoogleAccounts.display(job.account))
    }

    function ordinal(position: int): string {
        const tens = position % 100
        if (tens < 11 || tens > 13) {
            switch (position % 10) {
            case 1: return qsTr("%1st").arg(position)
            case 2: return qsTr("%1nd").arg(position)
            case 3: return qsTr("%1rd").arg(position)
            }
        }
        return qsTr("%1th").arg(position)
    }

    function measuresImportEntries(job: var): bool {
        return job?.kind === "import" && job.state === "running" && job.phase !== "checking"
            && (job.progress?.total ?? 0) > 0
    }

    function playbackPhase(state: string): string {
        switch (state) {
        case "playing": return qsTr("Playing")
        case "pausing": return qsTr("Pausing…")
        case "paused": return qsTr("Paused")
        case "stopping": return qsTr("Stopping…")
        case "downloading": return qsTr("Downloading photo…")
        case "saving": return qsTr("Saving slide…")
        case "describing": return qsTr("Writing title and description…")
        default: return ""
        }
    }

    function percent(job: var): string {
        const removal = job.kind === "remove" ? job.analysisProgress : null
        if (removal)
            return qsTr("%L1 of %L2 done").arg(removal.succeeded + removal.skipped).arg(removal.total)
        const progress = job.progress
        return measuresImportEntries(job)
            ? qsTr("%1%").arg(Math.floor(100 * progress.cursor / progress.total)) : ""
    }

    function phase(job: var): string {
        switch (job.phase) {
        case "checking": return qsTr("Checking export")
        case "importing": return qsTr("Importing")
        case "describing": return qsTr("Writing titles and descriptions")
        case "verifying": return qsTr("Verifying export")
        case "indexing": return qsTr("Indexing photos")
        case "analyzing": return qsTr("Analyzing items")
        case "reviewing": return qsTr("Reviewing items")
        case "organizing": return qsTr("Organizing labels")
        case "removing": return qsTr("Removing from library")
        case "updating": return qsTr("Updating library")
        default: return ""
        }
    }

    function state(job: var): string {
        switch (job.state) {
        case "queued":
            return job.position ? qsTr("Queued · %1").arg(ordinal(job.position)) : qsTr("Queued")
        case "running":
            return qsTr("Running")
        case "stopped":
            return qsTr("Stopped")
        case "done":
            return qsTr("Done")
        case "failed":
            return qsTr("Failed")
        default:
            return qsTr("Canceled")
        }
    }

    function status(job: var): string {
        return [state(job), phase(job), percent(job)].filter(part => part !== "").join(" · ")
    }

    /// What is wrong with an export.
    function exportProblem(code: string): string {
        switch (code) {
        case "source_unavailable":
            return qsTr("The export cannot be opened. Put it back where it was or choose it again.")
        case "source_changed":
            return qsTr("The export differs from the one this import started with. Choose the original export.")
        case "missing_part":
            return qsTr("A part of the export is missing. Choose every archive part that Google Takeout created.")
        case "repeated_part":
            return qsTr("The same archive part was chosen more than once. Choose each part once.")
        case "mixed_export":
            return qsTr("These items are not one export. Choose one extracted folder, or all archive parts of a single export.")
        case "unsupported_source":
            return qsTr("No Google Photos export was found. Choose the extracted Takeout folder, or its ZIP or TGZ parts.")
        case "source_damaged":
            return qsTr("The export is damaged. Download it again and start a new import.")
        case "limit_exceeded":
            return qsTr("The export is larger than this version of the app supports.")
        case "account_conflict":
            return qsTr("The export names a different Google account. Start a new import with that account.")
        case "invalid_account":
            return qsTr("The account address is not valid. Start a new import with a Gmail name or email address.")
        case "unsupported_inventory":
            return qsTr("A different version of the app started this import. Start a new import.")
        default:
            return qsTr("The app could not continue this import. Start a new import.")
        }
    }

    /// Why an AI task cannot run yet.
    function waitReason(code: string): string {
        switch (code) {
        case "choose_backend": return qsTr("Choose a backend.")
        case "backend_removed": return qsTr("The assigned backend was removed. Choose another backend.")
        case "choose_model": return qsTr("Choose a model.")
        case "choose_effort": return qsTr("Choose a reasoning effort.")
        case "model_not_listed": return qsTr("The backend no longer lists this model. Choose another model.")
        case "effort_not_listed": return qsTr("This model no longer offers this effort. Choose another effort.")
        case "list_unavailable": return qsTr("The backend did not list its models, so the saved choices can't be checked.")
        case "list_invalid_profile": return qsTr("The backend could not start. Check that its command is installed and the profile folder is readable.")
        case "video_frames": return qsTr("The selected backend does not support video frame requests.")
        case "needs_grants": return qsTr("Turn on Read files and Run commands for this backend in Backend permissions.")
        case "no_connector_path": return qsTr("Not supported: this backend has no way to send this kind of request.")
        case "profile_policy": return qsTr("Not supported: the backend's settings do not allow this request.")
        case "provider_version": return qsTr("Not supported by the installed version of this backend.")
        case "model_unavailable": return qsTr("Not supported: the backend does not offer this model.")
        case "incompatible": return qsTr("Not supported: this combination is known not to work.")
        case "observation_failed": return qsTr("Support unknown: the backend could not be checked. Check that it is running and signed in.")
        case "expired": return qsTr("Support unknown: the check expired. Reopen Settings.")
        case "unqualified": return qsTr("Support unknown: this backend version, model, and effort are not qualified for this task.")
        case "ambiguous": return qsTr("Support unknown: more than one qualification applies.")
        case "local_photo_endpoint": return qsTr("Set the Ollama host to a loopback IP address such as 127.0.0.1.")
        case "invalid_profile": return qsTr("Support unknown: the backend's command or profile is unavailable.")
        case "invalid_request": return qsTr("Support unknown: the backend can't select this model or represent this request.")
        case "connector_unavailable": return qsTr("Support unknown: this app has no connector for the backend.")
        case "capture_unavailable": return qsTr("AI request storage is unavailable. Check free space and folder access.")
        case "not_enabled": return qsTr("This task's workflow is not available yet.")
        default: return qsTr("Support unknown.")
        }
    }

    /// Why an analysis searches Wikipedia instead of Tavily.
    function webReason(code: string): string {
        switch (code) {
        case "no_key": return qsTr("Searching Wikipedia, because there is no Tavily key.")
        case "refused": return qsTr("Searching Wikipedia, because Tavily refused the key.")
        case "exhausted": return qsTr("Searching Wikipedia, because the Tavily plan has no searches left.")
        case "busy": return qsTr("Searching Wikipedia while Tavily is busy.")
        default: return ""
        }
    }

    /// Calls used against the job's limit.
    function calls(job: var): string {
        const calls = job?.calls ?? {}
        const used = calls.limit === null || calls.limit === undefined
            ? qsTr("%L1 calls used").arg(calls.used ?? 0)
            : qsTr("%L1 of %L2 calls used").arg(calls.used ?? 0).arg(calls.limit)
        return (calls.reserved ?? 0) > 0 ? qsTr("%1 · %L2 in progress").arg(used).arg(calls.reserved) : used
    }

    function reason(job: var): string {
        switch (job.reason) {
        case null: case undefined: case "":
            return ""
        case "owner":
            return qsTr("You stopped this job. Resume it to continue from its checkpoint.")
        case "app_closed":
            return qsTr("The app closed before this job finished. Resume it to continue from its checkpoint.")
        case "library_unavailable":
            return qsTr("The library was unavailable while this job ran. Resume it to continue from its checkpoint.")
        case "index_model":
            return qsTr("The verified DINOv2 model is unavailable. Check the local installation and resume.")
        case "storage":
            return qsTr("The app could not save files. Free some disk space and check folder access, then resume.")
        case "correction_conflict":
            return qsTr("Choose which owner corrections to keep before merging these records.")
        case "library_changed":
            return qsTr("Other changes to the library kept interrupting the removal. Resume when they finish.")
        case "account_conflict":
            // Details accompany only the account.yaml check. Without them the
            // export's stated account conflicts, and a new import must match it.
            if (!job.reasonDetail)
                return exportProblem(job.reason)
            let conflict = {}
            try {
                conflict = JSON.parse(job.reasonDetail)
            } catch (error) {
                conflict = {}
            }
            const summary = qsTr("The account in this export does not match the Google account selected for the import. No photos or videos were imported. Check account.yaml files in this folder or its child folders, then choose the matching account or correct the file. Export folder: %1")
                .arg(job.sourcePath || qsTr("unavailable"))
            if (conflict.guiInput === undefined || conflict.accountYamlInput === undefined)
                return summary
            return summary + "\n" + qsTr("Textbox input: “%1” (matched as “%2”). account.yaml input: “%3” (matched as “%4”).")
                .arg(conflict.guiInput)
                .arg(conflict.guiMatch)
                .arg(conflict.accountYamlInput)
                .arg(conflict.accountYamlMatch)
        case "account_file_missing":
            return qsTr("No account.yaml file was found in this selected export folder or its child folders. The import did not start. Add the account.yaml file for this export or choose the folder that contains it. Export folder checked: %1")
                .arg(job.sourcePath || qsTr("unavailable"))
        case "import_incomplete":
            return qsTr("Finish the account’s initial import, then start a new update.")
        case "viewer_account":
            return qsTr("Open %1 in Google Photos, then resume.").arg(GoogleAccounts.display(job.account))
        case "signed_out":
            return qsTr("Sign in to Google Photos, then resume.")
        case "account_unclear":
            return qsTr("Confirm the Google Photos account for the saved item, then resume.")
        case "viewer_moved":
            return qsTr("The Google Photos page changed. Resume to continue from the saved item.")
        case "viewer_unavailable":
            return qsTr("The app could not verify the Google Photos page. Check the page, then resume.")
        case "item_unavailable":
            return qsTr("The saved item could not be opened in the main Photos timeline.")
        case "library_busy":
            return qsTr("The library was busy. Reopen the saved item and resume.")
        case "photo_download_unavailable":
            return qsTr("The stored photo could not be downloaded. Reopen the saved item and resume to retry.")
        case "place_credentials":
            return qsTr("Capture place is pending. Configure a Geoapify Free API key, then resume. Saved titles and descriptions are available in Browse.")
        case "place_rejected":
            return qsTr("Geoapify rejected the API key. Correct the key, then resume. Saved titles and descriptions are available in Browse.")
        case "place_credits":
            return qsTr("The app has used its available Geoapify credits. The capture place is pending and saved texts are available in Browse.")
        case "place_limited":
            return qsTr("Geoapify limited requests. The capture place is pending and saved texts are available in Browse.")
        case "place_unavailable":
            return qsTr("Geoapify could not complete the capture place lookup. Resume to retry. Saved texts are available in Browse.")
        case "place_accounting":
            return qsTr("The app could not read Geoapify usage. Resume to retry. Saved texts are available in Browse.")
        case "call_limit":
            return qsTr("This job reached its call limit. Raise the limit above the calls used and reserved, then resume.")
        case "wait:web_search_unavailable":
            return qsTr("Web search unavailable. Tavily and Wikipedia didn't answer. Resume to try again, or turn off web search in Settings and resume to finish without it.")
        case "repeated_item":
            return qsTr("Google Photos returned to an item this update already visited. Start a new update.")
        default:
            if (job.reason.startsWith("wait:"))
                return qsTr("An AI task can't run yet. %1 Then resume.").arg(waitReason(job.reason.slice(5)))
            if (job.kind === "review")
                return qsTr("The app could not continue this review. Saved changes are listed below and can be undone.")
            if (job.kind === "concepts")
                return qsTr("The app could not continue organizing labels. The concepts found so far are saved.")
            if (job.kind === "analyze")
                return qsTr("The app could not continue this analysis. Saved findings are available in the library.")
            return exportProblem(job.reason)
        }
    }

    function outcome(job: var): string {
        if (job.kind === "update" && job.state === "done")
            return (job.updateProgress?.failed ?? 0) > 0 ? qsTr("Some Google Photos items could not be read completely.") : ""
        const progress = job.progress
        if (job.state !== "done" || !progress)
            return reason(job)
        if (progress.added + progress.reused === 0 && (progress.suppressed ?? 0) > 0 && progress.skipped === 0)
            return qsTr("The library skipped previously removed items.")
        if (progress.added + progress.reused === 0)
            return qsTr("Nothing in this export could be imported.")
        return progress.failed > 0 ? qsTr("Some files could not be imported.") : ""
    }

    function analysisFailure(cause: var, detailed: bool): string {
        switch (cause) {
        case "input_unavailable":
            return detailed ? qsTr("The saved input needed to analyze this item was unavailable. Check that the item has a current title and description before starting another analysis.")
                : qsTr("Analysis input unavailable")
        case "invalid_response":
            return detailed ? qsTr("The AI returned a response the app could not read as an analysis result. No new findings were saved for this item.")
                : qsTr("Invalid AI response")
        case "evidence_rejected":
            return detailed ? qsTr("The app could not verify the proposed findings against the saved evidence. No new findings were saved for this item.")
                : qsTr("Evidence could not be verified")
        case "request_failed":
            return detailed ? qsTr("The AI request did not complete successfully. Check Graph extraction in Settings before starting another analysis.")
                : qsTr("AI request failed")
        default:
            return detailed ? qsTr("This item could not be analyzed. This run did not record a specific cause.")
                : qsTr("Specific cause unavailable")
        }
    }

    /// Why a batch of labels has no concepts.
    function conceptsFailure(cause: var): string {
        switch (cause) {
        case "invalid_response": return qsTr("The AI returned a response that did not give each label one listed concept.")
        case "request_failed": return qsTr("The AI request did not complete successfully. Check Organize labels in Settings.")
        default: return qsTr("This run did not record a specific cause.")
        }
    }

    function reviewFailure(cause: var, detailed: bool): string {
        switch (cause) {
        case "image_unavailable":
            return detailed ? qsTr("This item has no usable saved preview, so its triples were not checked. Import its export again to restore the preview.")
                : qsTr("Saved preview unavailable")
        case "input_unavailable":
            return detailed ? qsTr("The saved text or triples of this item were unavailable. No changes were made to it.")
                : qsTr("Review input unavailable")
        case "input_changed":
            return detailed ? qsTr("This item kept changing while it was reviewed. No changes were made to it. Start another review to check it.")
                : qsTr("Item changed during the review")
        case "invalid_response":
            return detailed ? qsTr("The AI returned a response the app could not read as a review result. No changes were made to this item.")
                : qsTr("Invalid AI response")
        case "evidence_rejected":
            return detailed ? qsTr("The app could not verify the proposed changes against the image. No changes were made to this item.")
                : qsTr("Evidence could not be verified")
        case "request_failed":
            return detailed ? qsTr("The AI request did not complete successfully. Check Review graph triples in Settings before starting another review.")
                : qsTr("AI request failed")
        case "review_merge_limit":
            return detailed ? qsTr("Two names describe the same thing, but too many triples use them to merge in one step. Both names were kept. You can merge them with Correct details.")
                : qsTr("Too many triples to merge")
        default:
            return detailed ? qsTr("This item could not be reviewed. This run did not record a specific cause.")
                : qsTr("Specific cause unavailable")
        }
    }

    function issue(code: string): string {
        switch (code) {
        case "review_failed": return qsTr("Could not review this item")
        case "review_merge_limit": return qsTr("Too many triples to merge")
        case "concepts_failed": return qsTr("Could not place a batch of labels")
        case "item_unreadable": return qsTr("Could not read Google Photos details")
        case "analysis_failed": return qsTr("Could not analyze this item")
        case "photo_description_failed": return qsTr("Could not write a title and description for this photo")
        case "video_description_failed": return qsTr("Could not write a title and description for this video")
        case "image_unavailable": return qsTr("Google Photos image unavailable")
        case "damaged_entry": return qsTr("Damaged in the export")
        case "media_too_large": return qsTr("Too large to import")
        case "unsafe_entry": return qsTr("Unsafe path or link")
        case "unsupported_media": return qsTr("Unsupported photo or video format")
        case "ambiguous_media": return qsTr("Matches more than one library item, so it was added separately")
        case "sidecar_ambiguous": return qsTr("More than one metadata file matches")
        case "completeness_unknown": return qsTr("Google Takeout does not list its files, so missing ones cannot be detected")
        case "duplicate_path": return qsTr("The archive holds more than one file at this path")
        case "locked_folder_skipped": return qsTr("Locked Folder was skipped")
        case "observation_conflict": return qsTr("The date, location or caption differs from another copy of this file. All values were kept")
        case "sidecar_malformed": return qsTr("The metadata file cannot be read")
        case "sidecar_missing": return qsTr("No metadata file")
        case "sidecar_unmatched": return qsTr("Metadata without a matching file")
        case "thumbnail_failed": return qsTr("No thumbnail could be made")
        case "trash_skipped": return qsTr("Trash was skipped")
        default: return qsTr("Other notice (%1)").arg(code)
        }
    }

    function problem(row: var): string {
        switch (row.kind) {
        case "index_failures": return qsTr("%L1 photos could not be indexed.").arg(row.count)
        case "entries": {
            if (row.job.kind === "review")
                return qsTr("Could not review %L1 items.").arg(row.job.calls?.failed ?? 0)
            if (row.job.kind === "concepts")
                return row.job.calls?.failed === 1 ? qsTr("Could not place 1 label.")
                    : qsTr("Could not place %L1 labels.").arg(row.job.calls?.failed ?? 0)
            if (row.job.kind === "analyze")
                return qsTr("Could not analyze %L1 items.").arg(row.job.calls?.failed ?? 0)
            const files = row.job.progress?.failed ?? 0
            const tasks = row.job.calls?.failed ?? 0
            const parts = [row.job.kind === "update" ? outcome(row.job)
                : files === 0 ? ""
                : files === 1 ? qsTr("1 file could not be imported.")
                : qsTr("%L1 files could not be imported.").arg(files)]
            if (tasks > 0)
                parts.push(tasks === 1 ? qsTr("Could not describe 1 item.")
                    : qsTr("Could not describe %L1 items.").arg(tasks))
            return parts.filter(part => part !== "").join(" ")
        }
        case "thumbnails":
            return row.count === 1
                ? qsTr("1 thumbnail is missing. Import an export that contains this item to restore it.")
                : qsTr("%L1 thumbnails are missing. Import an export that contains these items to restore them.").arg(row.count)
        default:
            return reason(row.job)
        }
    }

    function refused(code: string): string {
        if (code === "busy")
            return qsTr("The library is busy. Try again after the current write finishes.")
        if (code === "import_incomplete")
            return reason({reason: code})
        return code === "rejected"
            ? qsTr("The job changed before the command arrived. Check its current state.")
            : qsTr("The library did not confirm the command. Check the job before trying again.")
    }

    function effortName(code: string): string {
        switch (code) {
        case "off": return qsTr("Off")
        case "on": return qsTr("On")
        case "default": return qsTr("Use backend default")
        case "minimal": return qsTr("Minimal")
        case "max": return qsTr("Maximum")
        case "low": return qsTr("Low")
        case "medium": return qsTr("Medium")
        case "high": return qsTr("High")
        case "xhigh": return qsTr("Extra High")
        default: return code.startsWith("level:") ? code.slice(6) : code
        }
    }

    function duration(milliseconds: real): string {
        const seconds = Math.max(0, Math.round(milliseconds / 1000))
        const minutes = Math.floor(seconds / 60)
        if (minutes === 0)
            return qsTr("%1 s").arg(seconds)
        return minutes < 60 ? qsTr("%1 min %2 s").arg(minutes).arg(seconds % 60)
            : qsTr("%L1 h %2 min").arg(Math.floor(minutes / 60)).arg(minutes % 60)
    }

    function when(milliseconds: var): string {
        return milliseconds ? new Date(milliseconds).toLocaleString(Qt.locale(), Locale.ShortFormat) : ""
    }
}

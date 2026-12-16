import QtQuick

/// Words for job states, reasons and issues.
QtObject {
    function title(job: var): string {
        return job.kind === "update" ? qsTr("Update library · %1").arg(job.account)
            : qsTr("Import · %1").arg(job.account)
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

    function percent(job: var): string {
        const progress = job.progress
        return job.phase === "importing" && progress && progress.total > 0
            ? qsTr("%1%").arg(Math.floor(100 * progress.cursor / progress.total)) : ""
    }

    function phase(job: var): string {
        switch (job.phase) {
        case "checking": return qsTr("Checking export")
        case "importing": return qsTr("Importing")
        case "verifying": return qsTr("Verifying export")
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
            return qsTr("The account address is not valid. Start a new import with a full email address.")
        case "unsupported_inventory":
            return qsTr("A different version of the app started this import. Start a new import.")
        default:
            return qsTr("The app could not continue this import. Start a new import.")
        }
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
        case "storage":
            return qsTr("The app could not save files. Free some disk space and check folder access, then resume.")
        case "import_incomplete":
            return qsTr("Finish the account’s initial import, then start a new update.")
        case "viewer_account":
            return qsTr("Open %1 in Google Photos, then resume.").arg(job.account)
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
        case "repeated_item":
            return qsTr("Google Photos returned to an item this update already visited. Start a new update.")
        default:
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

    function issue(code: string): string {
        switch (code) {
        case "item_unreadable": return qsTr("Could not read Google Photos details")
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
        case "entries":
            if (row.job.kind === "update")
                return outcome(row.job)
            return row.job.progress.failed === 1 ? qsTr("1 file could not be imported.")
                : qsTr("%L1 files could not be imported.").arg(row.job.progress.failed)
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

    function when(milliseconds: var): string {
        return milliseconds ? new Date(milliseconds).toLocaleString(Qt.locale(), Locale.ShortFormat) : ""
    }
}

pragma ComponentBehavior: Bound

import QtQuick
import QtTest
import "../qml" as App

Item {
    id: host
    width: 850
    height: 760

    Component {
        id: sheet
        App.CorrectionSheet { response: ({status: "loading"}) }
    }

    Component {
        id: picker
        App.CorrectionMergeSheet { response: ({status: "loading"}) }
    }

    SignalSpy { id: saves; signalName: "saveRequested" }
    SignalSpy { id: resolves; signalName: "resolveRequested" }

    TestCase {
        name: "CorrectionSheet"
        when: windowShown

        function editor() {
            const dialog = createTemporaryObject(sheet, host)
            verify(!!dialog, "Component exists")
            dialog.open()
            dialog.response = {status: "ready", snapshot: {media: "photo", revision: 1,
                title: "Harbor", description: "", capture: null, place: "Town", claims: []}}
            return dialog
        }

        function test_save_and_retry() {
            const dialog = editor()
            const title = findChild(dialog, "correctionTitle")
            const save = findChild(dialog, "saveCorrection")
            verify(!!title, "Object exists")
            verify(!!save, "Object exists")
            compare(save.enabled, false)
            title.text = "Corrected harbor"
            tryCompare(save, "enabled", true)
            saves.target = dialog
            saves.clear()
            mouseClick(save)
            tryCompare(saves, "count", 1)
            compare(saves.signalArguments[0][0][0].Title, "Corrected harbor")
            dialog.response = {status: "saving"}
            compare(save.enabled, false)
            dialog.response = {status: "unavailable"}
            compare(title.enabled, false)
            mouseClick(save)
            tryCompare(saves, "count", 2)
            compare(saves.signalArguments[1][0][0].Title, "Corrected harbor")
            dialog.response = {status: "saved"}
            tryCompare(dialog, "visible", false)
        }

        function test_cancel_and_stale_draft() {
            const dialog = editor()
            const save = findChild(dialog, "saveCorrection")
            const cancel = findChild(dialog, "cancelCorrection")
            verify(!!save, "Object exists")
            verify(!!cancel, "Object exists")
            dialog.response = {status: "stale"}
            compare(save.enabled, false)
            saves.target = dialog
            saves.clear()
            mouseClick(cancel)
            tryCompare(dialog, "visible", false)
            tryCompare(saves, "count", 0)
        }

        function test_reload_clears_the_new_finding_editor() {
            const dialog = editor()
            const predicate = findChild(dialog, "correctionNewPredicate")
            const value = findChild(dialog, "correctionNewValue")
            verify(!!predicate, "Object exists")
            verify(!!value, "Object exists")
            predicate.currentIndex = 1
            value.text = qsTr("Draft finding")
            value.textEdited()
            compare(dialog.allChanges.length, 1)

            dialog.response = {status: "stale"}
            dialog.response = {status: "loading"}
            dialog.response = {status: "ready", snapshot: {media: "photo", revision: 2,
                title: "Current harbor", description: "", capture: null, place: "Town", claims: []}}
            compare(dialog.allChanges.length, 0)
            compare(predicate.currentValue, null)
            compare(value.text, "")
        }

        function test_linksNeedAThingOrPlaceThatTheItemShows() {
            const dialog = editor()
            const claim = (id, predicate, kind, value, rejected) => ({id, predicate, kind, value, rejected: Boolean(rejected),
                entity: "entity-" + id, subject: null, owner: false, restored: false, entity_revision: 0, shared: false, links: 1})
            dialog.response = {status: "loading"}
            dialog.response = {status: "ready", snapshot: {media: "photo", revision: 1,
                title: "Harbor", description: "", capture: null, place: "Town", claims: [
                    claim("party", "taken_during", "event", "Party"), claim("lamp", "depicts", "thing", "Lamp", true),
                    claim("orsay", "depicts", "thing", "Orsay"), claim("cafe", "taken_at", "place", "Harbor Cafe"),
                    Object.assign(claim("paris", "located_in", "place", "Paris"), {subject: "Orsay"})]}}
            const predicate = findChild(dialog, "correctionNewPredicate")
            const subject = findChild(dialog, "correctionNewSubject")
            const value = findChild(dialog, "correctionNewValue")
            verify(!!subject, "Object exists")
            const choose = kind => {
                predicate.currentIndex = predicate.model.findIndex(entry => entry.type?.predicate === kind)
                predicate.activated(predicate.currentIndex)
            }
            const options = () => subject.model.map(entry => entry.value)
            choose("depicts")
            compare(subject.visible, false)
            choose("took_place_at")
            compare(options(), ["Party"])
            choose("made_by")
            compare(subject.visible, true)
            compare(options(), ["Orsay"])
            value.text = "Gae Aulenti"
            value.textEdited()
            compare(dialog.allChanges[0].Add, {predicate: "made_by", kind: "thing", value: "Gae Aulenti", subject: "entity-orsay"})
            compare(dialog.validDraft, true)
            choose("located_in")
            compare(options(), ["Orsay", "Harbor Cafe"])
            subject.currentIndex = 1
            subject.activated(1)
            compare(dialog.allChanges[0].Add.subject, "entity-cafe")
            compare(findChild(dialog.contentItem, "correctionClaim-paris").text, "Orsay · Located in · Paris")

            // Without anything to link, there is nothing to save.
            dialog.response = {status: "loading"}
            dialog.response = {status: "ready", snapshot: {media: "photo", revision: 1,
                title: "Harbor", description: "", capture: null, place: "Town", claims: []}}
            choose("made_by")
            value.text = "Nintendo"
            value.textEdited()
            compare(dialog.validDraft, false)
        }

        function test_merge_requires_choice() {
            const dialog = createTemporaryObject(picker, host)
            verify(!!dialog, "Component exists")
            dialog.open()
            dialog.response = {status: "merge_ready", merge: {conflicts: [{id: "title", field: "title",
                from: "Viewer title", keep: "Library title"}]}}
            let choice
            tryVerify(() => {
                choice = findChild(dialog.contentItem, "sourceCorrectionChoice")
                return Boolean(choice)
            })
            const save = findChild(dialog, "saveMergeChoices")
            verify(!!choice, "Object exists")
            verify(!!save, "Object exists")
            compare(save.enabled, false)
            mouseClick(choice)
            tryCompare(save, "enabled", true)
            resolves.target = dialog
            resolves.clear()
            mouseClick(save)
            tryCompare(resolves, "count", 1)
            compare(resolves.signalArguments[0][0].title, "from")
        }
    }
}

import QtQuick

QtObject {
    required property var photo

    readonly property string kindText: photo?.kind === "video" ? qsTr("Video") : qsTr("Photo")
    readonly property string instantText: instantOf(photo)
    readonly property string localText: localOf(photo)
    readonly property string title: photo?.title || instantText || localText || kindText
    readonly property string detailText: describe(photo)

    function instantOf(value: var): string {
        return typeof value?.instant !== "number" ? ""
            : qsTr("%1 UTC").arg(new Date(value.instant).toISOString()
                .replace("T", " ").replace(/(\.000)?Z$/, ""))
    }

    function localOf(value: var): string {
        return value?.localTime?.replace("T", " ") ?? ""
    }

    function describe(value: var): string {
        const instant = instantOf(value)
        if (instant)
            return instant
        const local = localOf(value)
        if (local)
            return local.length === 10 ? qsTr("%1 (date only)").arg(local)
                : qsTr("%1 (timezone unknown)").arg(local)
        return qsTr("No capture time recorded")
    }
}

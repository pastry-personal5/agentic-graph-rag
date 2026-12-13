import QtQuick

QtObject {
    required property var photo

    readonly property string kindText: photo?.kind === "video" ? qsTr("Video") : qsTr("Photo")
    readonly property string instantText: photo?.instant === null || !photo ? ""
        : qsTr("%1 UTC").arg(new Date(photo.instant).toISOString()
            .replace("T", " ").replace(/(\.000)?Z$/, ""))
    readonly property string localText: photo?.localTime?.replace("T", " ") ?? ""
    readonly property string detailText: {
        if (instantText)
            return instantText
        if (localText)
            return localText.length === 10 ? qsTr("%1 (date only)").arg(localText)
                : qsTr("%1 (timezone unknown)").arg(localText)
        return qsTr("No capture time recorded")
    }
}

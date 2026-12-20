import QtQuick

Window {
    id: preview

    readonly property bool smoke: Qt.application.arguments.includes("--smoke")

    width: 560
    height: 420
    title: "OmaSky M2A isolated preview"
    color: "#141820"
    visible: true

    PanelFixture {
        id: card
        anchors.centerIn: parent
        width: Math.min(480, preview.width - 32)
        showing: preview.visible
        onDismissRequested: preview.close()
    }

    onFrameSwapped: {
        if (preview.smoke && card.height > 0 && card.height < preview.height) {
            console.info("OmaSky preview rendered an offscreen frame");
            Qt.callLater(Qt.quit);
        }
    }
}

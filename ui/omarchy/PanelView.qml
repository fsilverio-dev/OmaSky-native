pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Basic as Controls
import QtQuick.Layouts

FocusScope {
    id: view

    required property bool showing
    required property color panelColor
    required property color textColor
    required property color borderColor
    required property color accentColor
    required property color fieldColor
    required property color deniedColor
    required property string fontFamily
    required property int bodySize
    required property int headingSize
    required property int padding
    required property int gap
    required property int controlHeight
    required property real cornerRadius

    readonly property bool reviewing: session.phase === Simulation.Preview
    readonly property bool planning: session.phase === Simulation.Planning
    readonly property bool busy: session.phase === Simulation.Busy

    signal dismissRequested()

    height: implicitHeight
    implicitHeight: content.implicitHeight + 2 * view.padding
    enabled: view.showing

    function focusCommand(): void {
        if (view.showing && !view.busy)
            commandInput.forceActiveFocus();
    }

    function focusStop(): void {
        if (view.showing && view.busy)
            stopButton.forceActiveFocus();
    }

    onShowingChanged: {
        if (!view.showing) {
            session.reset();
            commandInput.text = "";
        } else {
            view.focusCommand();
        }
    }

    Keys.onEscapePressed: view.dismissRequested()

    Simulation {
        id: session
        onPhaseChanged: {
            if (session.phase === Simulation.Busy)
                Qt.callLater(view.focusStop);
            else if (session.phase === Simulation.Stopped || session.phase === Simulation.Complete)
                Qt.callLater(view.focusCommand);
        }
    }

    Rectangle {
        anchors.fill: parent
        color: view.panelColor
        border.color: view.borderColor
        radius: view.cornerRadius
    }

    component ActionButton: Controls.Button {
        id: button
        font.family: view.fontFamily
        font.pixelSize: view.bodySize
        implicitHeight: Math.max(view.controlHeight, implicitContentHeight + topPadding + bottomPadding)
        palette.button: view.fieldColor
        palette.buttonText: view.textColor
        palette.highlight: view.accentColor
        background: Rectangle {
            color: button.down || button.hovered ? view.panelColor : view.fieldColor
            border.color: button.visualFocus ? view.accentColor : view.borderColor
            border.width: button.visualFocus ? 2 : 1
            radius: view.cornerRadius
            opacity: button.enabled ? 1 : 0.45
        }
        Keys.onReturnPressed: event => {
            if (!event.isAutoRepeat)
                button.clicked();
        }
        Keys.onEnterPressed: event => {
            if (!event.isAutoRepeat)
                button.clicked();
        }
    }

    ColumnLayout {
        id: content
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.margins: view.padding
        spacing: view.gap

        Text {
            Layout.fillWidth: true
            text: "OmaSky"
            color: view.textColor
            font.family: view.fontFamily
            font.pixelSize: view.headingSize
            font.bold: true
        }

        Text {
            Layout.fillWidth: true
            text: "Simulation only. No desktop actions."
            color: view.textColor
            font.family: view.fontFamily
            font.pixelSize: view.bodySize
            wrapMode: Text.Wrap
        }

        CommandInput {
            id: commandInput
            objectName: "commandInput"
            Layout.fillWidth: true
            enabled: !view.busy
            fieldColor: view.fieldColor
            textColor: view.textColor
            borderColor: view.borderColor
            focusColor: view.accentColor
            fontFamily: view.fontFamily
            fontSize: view.bodySize
            padding: view.gap
            controlHeight: view.controlHeight
            cornerRadius: view.cornerRadius

            onTextChanged: session.reset()
            onAccepted: session.preview(commandInput.text)
        }

        Text {
            objectName: "simulationStatus"
            Layout.fillWidth: true
            color: session.phase === Simulation.Denied ? view.deniedColor : view.textColor
            font.family: view.fontFamily
            font.pixelSize: view.bodySize
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: {
                switch (session.phase) {
                case Simulation.Planning: return "Preparing simulated plan…";
                case Simulation.Preview: return "Simulated plan to focus workspace 4.";
                case Simulation.Denied: return "Command unavailable. Try workspace 4.";
                case Simulation.Busy: return "Simulation running…";
                case Simulation.Stopped: return "Simulation stopped.";
                case Simulation.Complete: return "Simulation complete.";
                default: return "Type workspace 4 and press Enter to preview.";
                }
            }
        }

        Flow {
            Layout.fillWidth: true
            spacing: view.gap

            ActionButton {
                objectName: "previewButton"
                text: "Preview"
                visible: !view.planning && !view.reviewing && !view.busy
                onClicked: {
                    session.preview(commandInput.text);
                    view.focusCommand();
                }
            }

            ActionButton {
                objectName: "cancelButton"
                text: "Cancel"
                visible: view.planning || view.reviewing
                onClicked: {
                    session.cancel();
                    view.focusCommand();
                }
            }

            ActionButton {
                objectName: "confirmButton"
                text: "Confirm simulation"
                visible: view.reviewing
                onClicked: session.confirm()
            }

            ActionButton {
                id: stopButton
                objectName: "stopButton"
                text: "Stop"
                visible: view.busy
                onClicked: session.stop()
            }

            ActionButton {
                objectName: "closeButton"
                text: "Close"
                onClicked: view.dismissRequested()
            }
        }
    }
}

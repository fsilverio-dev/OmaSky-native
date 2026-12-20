pragma ComponentBehavior: Bound

import QtQuick

FocusScope {
    id: field

    required property color fieldColor
    required property color textColor
    required property color borderColor
    required property color focusColor
    required property string fontFamily
    required property int fontSize
    required property int padding
    required property int controlHeight
    required property real cornerRadius

    property string text: ""
    property int cursor: 0
    signal accepted()

    activeFocusOnTab: true
    implicitHeight: Math.max(field.controlHeight, drawnText.implicitHeight + 2 * field.padding)
    Accessible.role: Accessible.EditableText
    Accessible.name: "Workspace command"
    Accessible.description: "Type a command and press Enter to preview."

    onTextChanged: field.cursor = Math.min(field.cursor, field.text.length)

    Keys.onPressed: event => {
        // Scope the editor to direct keystrokes. Qt Quick TextInput subscribes
        // to clipboard changes and can copy the primary selection on release.
        if (event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier))
            return;

        event.accepted = true;
        switch (event.key) {
        case Qt.Key_Return:
        case Qt.Key_Enter:
            if (!event.isAutoRepeat)
                field.accepted();
            break;
        case Qt.Key_Left:
            field.cursor = Math.max(0, field.cursor - 1);
            break;
        case Qt.Key_Right:
            field.cursor = Math.min(field.text.length, field.cursor + 1);
            break;
        case Qt.Key_Home:
            field.cursor = 0;
            break;
        case Qt.Key_End:
            field.cursor = field.text.length;
            break;
        case Qt.Key_Backspace:
            if (field.cursor > 0) {
                field.cursor--;
                field.text = field.text.slice(0, field.cursor) + field.text.slice(field.cursor + 1);
            }
            break;
        case Qt.Key_Delete:
            field.text = field.text.slice(0, field.cursor) + field.text.slice(field.cursor + 1);
            break;
        default:
            if (field.text.length < 64 && /^[ -~]$/.test(event.text)) {
                field.text = field.text.slice(0, field.cursor) + event.text + field.text.slice(field.cursor);
                field.cursor++;
            } else {
                event.accepted = false;
            }
        }
    }

    Rectangle {
        anchors.fill: parent
        color: field.fieldColor
        border.color: field.activeFocus ? field.focusColor : field.borderColor
        border.width: field.activeFocus ? 2 : 1
        radius: field.cornerRadius
    }

    Item {
        id: viewport
        anchors.fill: parent
        anchors.leftMargin: field.padding
        anchors.rightMargin: field.padding
        clip: true

        TextMetrics {
            id: prefix
            text: field.text.slice(0, field.cursor)
            font: drawnText.font
        }

        Text {
            id: drawnText
            anchors.verticalCenter: parent.verticalCenter
            x: -Math.max(0, prefix.advanceWidth + 2 - viewport.width)
            color: field.textColor
            opacity: field.text.length === 0 ? 0.72 : 1
            text: field.text.length === 0 ? "workspace 4" : field.text
            textFormat: Text.PlainText
            font.family: field.fontFamily
            font.pixelSize: field.fontSize
            renderType: Text.NativeRendering
        }

        Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            x: drawnText.x + prefix.advanceWidth
            width: 1
            height: drawnText.implicitHeight
            color: field.focusColor
            visible: field.activeFocus
        }
    }

    TapHandler {
        onTapped: field.forceActiveFocus()
    }
}

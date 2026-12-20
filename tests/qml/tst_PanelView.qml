import QtQuick
import QtTest

Item {
    id: scene
    width: 580
    height: 420

    TestCase {
        id: suite
        name: "OmaSkyPanel"
        when: windowShown

        property var panel
        property var command
        property var status
        property var preview
        property var cancel
        property var confirm
        property var stop
        property var closeButton

        Component {
            id: fixture
            PanelFixture { }
        }

        function init() {
            suite.panel = createTemporaryObject(fixture, scene);
            verify(suite.panel);
            suite.command = findChild(suite.panel, "commandInput");
            suite.status = findChild(suite.panel, "simulationStatus");
            suite.preview = findChild(suite.panel, "previewButton");
            suite.cancel = findChild(suite.panel, "cancelButton");
            suite.confirm = findChild(suite.panel, "confirmButton");
            suite.stop = findChild(suite.panel, "stopButton");
            suite.closeButton = findChild(suite.panel, "closeButton");
            suite.panel.dismissRequested.connect(function() { suite.panel.showing = false; });
            suite.panel.showing = true;
            tryCompare(suite.command, "activeFocus", true);
        }

        function enterWorkspace() {
            for (const key of [Qt.Key_W, Qt.Key_O, Qt.Key_R, Qt.Key_K, Qt.Key_S,
                               Qt.Key_P, Qt.Key_A, Qt.Key_C, Qt.Key_E, Qt.Key_Space, Qt.Key_4])
                keyClick(key);
            compare(suite.command.text, "workspace 4");
            keyClick(Qt.Key_Return);
            compare(suite.status.text, "Preparing simulated plan…");
        }

        function confirmPreview() {
            tryCompare(suite.confirm, "visible", true);
            mouseClick(suite.confirm);
            tryCompare(suite.stop, "activeFocus", true);
            compare(suite.status.text, "Simulation running…");
        }

        function test_keyboardPreviewCancelAndDismiss() {
            enterWorkspace();
            tryCompare(suite.confirm, "visible", true);
            compare(suite.stop.visible, false);
            // Return on the command field is always preview, including a repeat.
            keyClick(Qt.Key_Return);
            compare(suite.confirm.visible, true);
            keyClick(Qt.Key_Tab);
            compare(suite.cancel.activeFocus, true);
            keyClick(Qt.Key_Tab);
            compare(suite.confirm.activeFocus, true);
            keyClick(Qt.Key_Tab, Qt.ShiftModifier);
            compare(suite.cancel.activeFocus, true);
            keyClick(Qt.Key_Return);
            compare(suite.confirm.visible, false);
            compare(suite.command.text, "workspace 4");
            tryCompare(suite.command, "activeFocus", true);
            keyClick(Qt.Key_Escape);
            compare(suite.panel.showing, false);
            compare(suite.command.text, "");
            suite.panel.showing = true;
            tryCompare(suite.command, "activeFocus", true);
            compare(suite.confirm.visible, false);
        }

        function test_editInvalidatesPreviewAndRejectsUnknown() {
            enterWorkspace();
            tryCompare(suite.confirm, "visible", true);
            keyClick(Qt.Key_Backspace);
            compare(suite.confirm.visible, false);
            keyClick(Qt.Key_3);
            keyClick(Qt.Key_Return);
            compare(suite.status.text, "Command unavailable. Try workspace 4.");
            compare(suite.confirm.visible, false);
            keyClick(Qt.Key_Home);
            keyClick(Qt.Key_Delete);
            keyClick(Qt.Key_W);
            keyClick(Qt.Key_End);
            keyClick(Qt.Key_Backspace);
            keyClick(Qt.Key_4);
            compare(suite.command.text, "workspace 4");
            keyClick(Qt.Key_V, Qt.ControlModifier);
            mouseClick(suite.command, 5, 5, Qt.MiddleButton);
            compare(suite.command.text, "workspace 4");
        }

        function test_cancelPlanning() {
            enterWorkspace();
            mouseClick(suite.cancel);
            wait(250);
            compare(suite.confirm.visible, false);
            compare(suite.preview.visible, true);
        }

        function test_stopAndReopenDuringBusy() {
            enterWorkspace();
            confirmPreview();
            keyClick(Qt.Key_Return);
            compare(suite.status.text, "Simulation stopped.");
            // Restart, close while busy, then wait through either timer deadline.
            tryCompare(suite.command, "activeFocus", true);
            keyClick(Qt.Key_Return);
            confirmPreview();
            mouseClick(suite.closeButton);
            compare(suite.panel.showing, false);
            suite.panel.showing = true;
            tryCompare(suite.command, "activeFocus", true);
            wait(2150);
            compare(suite.command.text, "");
            compare(suite.status.text, "Type workspace 4 and press Enter to preview.");
        }

        function test_completion() {
            enterWorkspace();
            confirmPreview();
            tryCompare(suite.status, "text", "Simulation complete.", 2500);
            compare(suite.stop.visible, false);
            tryCompare(suite.command, "activeFocus", true);
        }

        function test_scaledLayout() {
            suite.panel.width = 340;
            suite.panel.fontFamily = "monospace";
            suite.panel.bodySize = 21;
            suite.panel.headingSize = 28;
            suite.panel.panelColor = "#ece8db";
            suite.panel.textColor = "#151927";
            suite.panel.padding = 22;
            suite.panel.gap = 12;
            verify(suite.panel.height < scene.height);
            enterWorkspace();
            tryCompare(suite.confirm, "visible", true);
            verify(suite.panel.height < scene.height, "Panel height " + suite.panel.height);
        }
    }
}

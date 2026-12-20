import QtQuick
import QtTest
import "../qml" as Fixtures

Item {
    id: scene
    width: 560
    height: 420

    Rectangle {
        anchors.fill: parent
        color: panel.light ? "#dfdacf" : "#141820"
    }

    Fixtures.PanelFixture {
        id: panel
        anchors.centerIn: parent
    }

    TestCase {
        id: review
        name: "FixtureReviewFrames"
        when: windowShown

        function test_render_data() {
            const rows = [];
            for (const palette of ["dark", "light"]) {
                for (const phase of ["idle", "command-preview", "confirmation", "running", "stopped", "denied"])
                    rows.push({ tag: palette + "-" + phase, palette: palette, phase: phase });
            }
            return rows;
        }

        function test_render(data) {
            panel.showing = false;
            panel.light = data.palette === "light";
            panel.showing = true;
            const command = findChild(panel, "commandInput");
            const status = findChild(panel, "simulationStatus");
            const confirm = findChild(panel, "confirmButton");
            const stop = findChild(panel, "stopButton");
            tryCompare(command, "activeFocus", true);

            if (data.phase !== "idle") {
                command.text = data.phase === "denied" ? "workspace 9" : "workspace 4";
                keyClick(Qt.Key_Return);
                if (data.phase === "denied") {
                    compare(status.text, "Command unavailable. Try workspace 4.");
                } else {
                    tryCompare(confirm, "visible", true);
                    if (data.phase !== "command-preview")
                        confirm.forceActiveFocus(Qt.TabFocusReason);
                    if (data.phase === "running" || data.phase === "stopped") {
                        keyClick(Qt.Key_Return);
                        tryCompare(stop, "activeFocus", true);
                        compare(status.text, "Simulation running…");
                        if (data.phase === "stopped") {
                            keyClick(Qt.Key_Return);
                            compare(status.text, "Simulation stopped.");
                        }
                    }
                }
            }

            // Capture the Qt fixture scene only. No compositor or desktop surface is read.
            const frame = grabImage(scene);
            compare(frame.width, scene.width);
            compare(frame.height, scene.height);
            frame.save(data.tag + ".png");
        }
    }
}

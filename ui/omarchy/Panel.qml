pragma ComponentBehavior: Bound

import QtQuick
import Quickshell
import Quickshell.Wayland
import qs.Commons as Commons
import qs.Ui

Item {
    id: root

    // Injected by the loader. Third-party panels receive a scoped shell facade.
    property var shell: null
    property bool opened: false

    function open(_payloadJson: string): void {
        // A summon only requests visibility. Preserve the session on repeat summons.
        if (root.opened || !root.shell || typeof root.shell.hide !== "function")
            return;

        root.opened = true;
        Qt.callLater(view.focusCommand);
    }

    function close(): void {
        root.opened = false;
    }

    function state(): string {
        return root.opened ? "open" : "closed";
    }

    OverlayWindow {
        id: surface
        shown: root.opened
        WlrLayershell.namespace: "omasky-panel"

        // The shell provides the output-sized overlay. Reserve input only for the card.
        mask: Region { item: view }

        PanelView {
            id: view
            anchors.centerIn: parent
            width: Math.max(1, Math.min(Commons.Style.space(480),
                                        surface.width - 2 * Commons.Style.spacing.panelPadding))
            showing: root.opened
            panelColor: Commons.Color.popups.background
            textColor: Commons.Color.popups.text
            borderColor: Commons.Color.popups.border
            accentColor: Commons.Color.accent
            fieldColor: Commons.Color.background
            deniedColor: Commons.Color.urgent
            fontFamily: Commons.Style.font.resolvedFamily
            bodySize: Commons.Style.font.body
            headingSize: Commons.Style.font.heading
            padding: Commons.Style.spacing.panelPadding
            gap: Commons.Style.spacing.rowGap
            controlHeight: Commons.Style.spacing.controlHeight
            cornerRadius: Commons.Style.cornerRadius

            onDismissRequested: {
                // hide() calls close() and releases the host loader. If the facade
                // was revoked, release our surface and the local session anyway.
                if (!root.shell || root.shell.hide("io.github.fsilverio-dev.omasky") !== true)
                    root.close();
            }
        }
    }
}

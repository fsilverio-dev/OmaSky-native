import QtQuick

QtObject {
    id: session

    enum Phase { Idle, Planning, Preview, Denied, Busy, Stopped, Complete }

    property int phase: Simulation.Idle

    function reset(): void {
        transition.stop();
        session.phase = Simulation.Idle;
    }

    function preview(command: string): void {
        if (session.phase === Simulation.Busy || session.phase === Simulation.Planning
                || session.phase === Simulation.Preview)
            return;

        if (command.trim() !== "workspace 4") {
            session.phase = Simulation.Denied;
            return;
        }

        session.phase = Simulation.Planning;
        transition.start();
    }

    function confirm(): void {
        if (session.phase !== Simulation.Preview)
            return;

        session.phase = Simulation.Busy;
        transition.start();
    }

    function cancel(): void {
        if (session.phase === Simulation.Planning || session.phase === Simulation.Preview)
            session.reset();
    }

    function stop(): void {
        if (session.phase !== Simulation.Busy)
            return;

        transition.stop();
        session.phase = Simulation.Stopped;
    }

    // The only asynchronous work in the panel is this scoped, synthetic timer.
    readonly property Timer transition: Timer {
        id: transition
        interval: session.phase === Simulation.Planning ? 160 : 2000
        onTriggered: {
            if (session.phase === Simulation.Planning)
                session.phase = Simulation.Preview;
            else if (session.phase === Simulation.Busy)
                session.phase = Simulation.Complete;
        }
    }
}

import "../../ui/omarchy" as OmaSky

OmaSky.PanelView {
    property bool light: false

    width: 480
    showing: false
    panelColor: light ? "#f5f2eb" : "#20242c"
    textColor: light ? "#222633" : "#f1f3f7"
    borderColor: light ? "#687285" : "#65728a"
    accentColor: light ? "#375bb5" : "#a6baff"
    fieldColor: light ? "#e9e5dc" : "#141820"
    deniedColor: light ? "#a21832" : "#fea2aa"
    fontFamily: "sans-serif"
    bodySize: 14
    headingSize: 19
    padding: 18
    gap: 8
    controlHeight: 32
    cornerRadius: 8
}

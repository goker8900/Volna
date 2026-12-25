import QtQuick
import QtQuick.Controls as Controls
import org.kde.plasma.workspace.dbus as DBus

Controls.ToolButton {
    id: button
    required property bool positive
    required property string song
    required property bool isVolna
    required property var feedback
    readonly property string busyValue: String(feedback.properties.Busy)
    readonly property string currentTitle: String(feedback.properties.Title)
    readonly property string trackKey: String(feedback.properties.Track ?? "")
    readonly property bool marked: Number(feedback.properties.Rating) === (positive ? 1 : -1)
    property string pressedTrack: ""
    visible: isVolna && trackKey !== "" && song === currentTitle
    enabled: visible && busyValue === "false" && !cooldown.running
    Accessible.name: positive ? (marked ? "Снять лайк" : "Нравится") : (marked ? "Снять дизлайк" : "Не нравится")
    Controls.ToolTip.text: Accessible.name
    Controls.ToolTip.visible: hovered
    implicitWidth: 40
    implicitHeight: 36
    contentItem: Text {
        text: button.positive ? (button.marked ? "♥" : "♡") : "⊘"
        color: button.marked ? (button.positive ? "#ff8db7" : "#b9b1ff") : "#f1f0fa"
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        font.pixelSize: button.positive ? 24 : 21
        opacity: button.enabled ? 1 : 0.55
    }
    background: Rectangle {
        border.color: button.hovered ? "#80ffffff" : "#35ffffff"
        Behavior on color { ColorAnimation { duration: 160 } }
        radius: 12
        color: button.down ? "#48ffffff" : button.hovered ? "#28ffffff" : button.marked ? (button.positive ? "#30ff759d" : "#308a7aff") : "transparent"
    }
    Timer { id: cooldown; interval: 450 }
    onPressed: pressedTrack = trackKey
    onClicked: {
        if (!enabled || pressedTrack !== trackKey || !trackKey) return
        cooldown.restart()
        DBus.SessionBus.asyncCall({
            service: feedback.service, path: feedback.path, iface: feedback.iface,
            member: positive ? "Like" : "Dislike", arguments: [trackKey]
        }, () => {}, () => feedback.updateAll())
    }
}

import QtQuick
import QtQuick.Controls as Controls
import org.kde.plasma.workspace.dbus as DBus
Controls.ToolButton {
    id: button
    required property bool water
    required property var feedback
    readonly property string stateValue: String(water ? feedback.properties.Water : feedback.properties.Listening)
    readonly property bool onNow: stateValue === "true"
    enabled: !delay.running && (stateValue === "true" || stateValue === "false")
    implicitHeight: 32
    Accessible.name: (water ? "Под водой" : "Голосовое управление") + (onNow ? " · включено" : " · выключено")
    Controls.ToolTip.text: Accessible.name
    Controls.ToolTip.visible: hovered
    contentItem: Text {
        text: button.water ? "≈   Под водой" : button.onNow ? "●   Слушаю" : "○   Голос"
        color: button.onNow ? "#0d2430" : "#f1f0fa"
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        font.pixelSize: 13
        font.weight: Font.DemiBold
    }
    background: Rectangle {
        border.color: button.hovered ? "#80ffffff" : "#35ffffff"
        Behavior on color { ColorAnimation { duration: 160 } }
        radius: height / 2
        color: button.onNow ? (button.water ? "#74dfdf" : "#92efbd") : button.hovered ? "#3affffff" : "#1affffff"
        opacity: button.down ? 0.6 : 1
    }
    Timer {id: delay; interval: button.water ? 250 : 1000}
    onClicked: {
        if (!enabled) return
        delay.restart()
        DBus.SessionBus.asyncCall({service:feedback.service,path:feedback.path,iface:feedback.iface,
            member: water ? "ToggleWater" : "ToggleVoice",arguments:[]},()=>{},()=>feedback.updateAll())
    }
}

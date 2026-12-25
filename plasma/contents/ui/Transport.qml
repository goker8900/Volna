import QtQuick
import QtQuick.Controls as Controls

Controls.ToolButton {
    id: control
    required property bool playing
    property bool compact: false
    padding: 0
    Accessible.name: playing ? qsTr("Пауза") : qsTr("Продолжить")
    background: Rectangle {
        radius: height / 2
        color: control.compact ? (control.hovered ? "#44ffffff" : "#1affffff")
                               : (control.hovered ? "#e4fff9" : "#b4f7e6")
        border.color: control.compact ? "#36ffffff" : "#90ffffff"
    }
    contentItem: Canvas {
        id: glyph
        property bool pauseIcon: control.playing
        onPauseIconChanged: requestPaint()
        onPaint: {
            const c = getContext("2d")
            c.reset()
            c.translate(width / 2, height / 2)
            const s = Math.min(width,height) / 38
            c.scale(s,s)
            c.fillStyle = control.compact ? "#ffffff" : "#101526"
            if (pauseIcon) {
                c.fillRect(-7,-8,5,16)
                c.fillRect(2,-8,5,16)
            } else {
                c.beginPath()
                c.moveTo(-5.5,-8.5)
                c.lineTo(9,0)
                c.lineTo(-5.5,8.5)
                c.closePath()
                c.fill()
            }
        }
    }
}

import QtQuick

Rectangle {
    id: glass
    property bool raised: false
    property bool focused: false
    property bool compact: false
    property color accent: "#877cf5"
    radius: compact ? height / 2 : 21
    antialiasing: true
    color: raised ? "#df24263b" : compact ? "#b8121421" : "#dc10121d"
    Behavior on color { ColorAnimation { duration: 180 } }
    Rectangle {
        anchors.fill: parent
        radius: glass.radius
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0; color: Qt.alpha(glass.accent, glass.raised ? 0.42 : 0.25) }
            GradientStop { position: 0.65; color: "#0582befc" }
            GradientStop { position: 1; color: "#2268e7dd" }
        }
    }
    Rectangle {
        anchors.fill: parent
        radius: glass.radius
        border.color: glass.focused ? "#aaffee" : glass.raised ? "#77ffffff" : "#42ffffff"
        gradient: Gradient {
            GradientStop { position: 0; color: "#38ffffff" }
            GradientStop { position: 0.17; color: "#18ffffff" }
            GradientStop { position: 0.6; color: "#00ffffff" }
            GradientStop { position: 1; color: "#1305081c" }
        }
    }
    Rectangle {
        anchors.top: parent.top
        anchors.horizontalCenter: parent.horizontalCenter
        width: parent.width - 2 * glass.radius
        height: 1
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0; color: "transparent" }
            GradientStop { position: 0.25; color: "#abffffff" }
            GradientStop { position: 1; color: "transparent" }
        }
    }
}

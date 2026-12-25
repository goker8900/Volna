pragma ComponentBehavior: Bound
import QtQuick
import org.kde.plasma.workspace.dbus as DBus
import org.kde.plasma.core as PlasmaCore
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.plasma.plasmoid
import org.kde.plasma.private.mpris as Mpris

PlasmoidItem {
    id: root

    // Plasma may keep a paused browser selected even with music playing.
    component SourceEntry: QtObject {
        required property var container
        required property bool isMultiplexer
    }
    Instantiator {
        id: sources
        model: media
        delegate: SourceEntry {}
        onObjectAdded: root.revisionCount++
        onObjectRemoved: root.revisionCount++
    }
    property int revisionCount: 0
    readonly property var player: {
        const revision = revisionCount
        const selected = media.currentPlayer
        if (selected?.playbackStatus === Mpris.PlaybackStatus.Playing) return selected
        let fallback = selected
        for (let i = 0; i < sources.count; ++i) {
            const entry = sources.objectAt(i) as SourceEntry
            if (!entry || entry.isMultiplexer || !entry.container) continue
            const candidate = entry.container
            if (candidate.playbackStatus === Mpris.PlaybackStatus.Playing) return candidate
            if (!fallback || candidate === lastPlaying) fallback = candidate
        }
        return fallback
    }
    property var lastPlaying: null
    onPlayerChanged: {
        Qt.callLater(rememberPlaying)
        if (opened && player?.identity === "Volna") feedbackSource.updateAll()
    }
    function rememberPlaying() { if (playing) lastPlaying = player }
    onPlayingChanged: Qt.callLater(rememberPlaying)
    DBus.Properties {
        id: feedbackSource
        busType: DBus.BusType.Session
        service: "org.mpris.MediaPlayer2.volna"
        path: "/org/mpris/MediaPlayer2"
        iface: "local.volna.Reactions"
    }
    readonly property string track: player?.track || ""
    readonly property string artist: player?.artist || ""
    readonly property bool playing: player?.playbackStatus === Mpris.PlaybackStatus.Playing


    readonly property real duration: Math.max(0, player?.length || 0)
    readonly property real position: Math.min(duration, Math.max(0, player?.position || 0))
    readonly property real playerVolume: player?.volume ?? -1
    readonly property bool canToggle: playing ? (player?.canPause ?? false) : (player?.canPlay ?? false)

    function timeLabel(microseconds) {
        const seconds = Math.floor(microseconds / 1000000);
        const hours = Math.floor(seconds / 3600);
        const minutes = Math.floor(seconds / 60) % 60;
        const remainder = String(seconds % 60).padStart(2, "0");
        return hours > 0 ? hours + ":" + String(minutes).padStart(2, "0") + ":" + remainder
                         : minutes + ":" + remainder;
    }

    readonly property string originalUrl: String(player?.artUrl || "")
    property string coverUrl: ""
    function refreshCover() {
        coverUrl = ""
        coverUrl = /^file:\/\/\/tmp\/\.com\.google\.Chrome\.[a-zA-Z0-9]+$/.test(originalUrl) ? originalUrl.replace("/tmp/", "/run/user/1000/media-capsule/") : originalUrl
    }
    onOriginalUrlChanged: { refreshCover(); retryCover.restart() }
    Component.onCompleted: refreshCover()
    Timer { id: retryCover; interval: 750; onTriggered: root.refreshCover() }
    property bool automatic: false
    property bool inside: false
    property bool overPill: false
    Timer {
        interval: 550
        running: root.automatic && root.opened && !root.inside && !root.overPill
        onTriggered: root.opened = false
    }
    property bool opened: false
    onOpenedChanged: {
        if (!opened) automatic = false; else
            player?.updatePosition();
        if (opened && player?.identity === "Volna") feedbackSource.updateAll();
    }

    Timer {
        interval: 1000
        running: root.playing && root.duration > 0
        repeat: true
        onTriggered: root.player?.updatePosition()
    }

    component CommitSlider: Controls.Slider {
        Kirigami.StyleHints.tickMarkStepSize: -1
        id: slider
        property real currentValue: 0
        property real pendingValue: -1
        property var dragPlayer: null
        signal committed(real newValue)

        Binding on value {
            value: slider.currentValue
            when: !slider.pressed
            restoreMode: Binding.RestoreNone
        }
        onMoved: {
            if (pressed)
                pendingValue = value;
            else
                committed(value);
        }
        onPressedChanged: {
            if (pressed) {
                dragPlayer = root.player;
                pendingValue = -1;
            } else {
                if (pendingValue >= 0 && dragPlayer === root.player)
                    committed(pendingValue);
                pendingValue = -1;
                dragPlayer = null;
            }
        }
    }

    preferredRepresentation: compactRepresentation
    toolTipMainText: root.opened ? "" : track || qsTr("Медиа-остров")
    toolTipSubText: {
        if (root.opened) return ""
        const description = artist || player?.identity || qsTr("Нет активного проигрывателя");
        return canToggle ? description + "\n" + qsTr("Средняя кнопка мыши — пауза или воспроизведение") : description;
    }

    Mpris.Mpris2Model { id: media }

    compactRepresentation: Controls.Button {
        id: pill
        Layout.minimumWidth: root.player ? 98 : 0
        Layout.preferredWidth: root.player ? (hovered || root.opened ? 255 : 196) : 0
        Layout.maximumWidth: Layout.preferredWidth
        Layout.fillHeight: true
        leftPadding: 10
        rightPadding: 10
        topPadding: 0
        bottomPadding: 0
        Accessible.name: root.track ? qsTr("Управление воспроизведением: %1").arg(root.track) : qsTr("Медиа-остров")
        visible: !!root.player
        hoverEnabled: true
        onHoveredChanged: root.overPill = hovered
        Timer {
            interval: 360
            running: pill.hovered && !root.opened && !!root.player
            onTriggered: { root.automatic = true; root.opened = true }
        }
        onClicked: {
            if (root.automatic) root.automatic = false
            else root.opened = !root.opened
        }
        TapHandler {
            acceptedButtons: Qt.MiddleButton
            enabled: root.canToggle
            onTapped: root.player?.PlayPause()
        }

        background: Glass {
            anchors.fill: parent
            compact: true
            raised: pill.down || pill.hovered || root.opened
            focused: pill.activeFocus
            Kirigami.ImageColors { id: smallTint; source: smallCover }
            accent: smallCover.status === Image.Ready ? smallTint.dominant : "#877cf5"
            Behavior on accent { ColorAnimation { duration: 420 } }
            Rectangle {
                visible: root.duration > 0
                x: 11
                y: parent.height - 2
                height: 1
                width: Math.max(0, parent.width - 22) * (root.duration > 0 ? root.position / root.duration : 0)
                color: "#c5a6fff1"
            }
        }
        contentItem: RowLayout {
            spacing: 7
            Image {
                id: smallCover
                source: root.coverUrl
                asynchronous: true
                visible: status === Image.Ready
                Layout.preferredWidth: 16
                Layout.preferredHeight: 16
                fillMode: Image.PreserveAspectCrop
                clip: true
            }
            Controls.Label {
                Layout.fillWidth: true
                text: root.track || root.player?.identity || ""
                color: "#f4f1ff"
                elide: Text.ElideRight
                font.pixelSize: 12
                verticalAlignment: Text.AlignVCenter
            }
            Transport {
                compact: true
                playing: root.playing
                Layout.preferredWidth: 20
                Layout.preferredHeight: 20
                Layout.alignment: Qt.AlignVCenter
                enabled: root.canToggle
                Accessible.name: root.playing ? "Пауза" : "Продолжить"
                onClicked: root.player?.PlayPause()
            }
        }
    }

    fullRepresentation: Item {}
    PlasmaCore.Dialog {
        id: popup
        visualParent: root
        location: PlasmaCore.Types.TopEdge
        backgroundHints: PlasmaCore.Dialog.NoBackground
        hideOnWindowDeactivate: true
        visible: root.opened
        onVisibleChanged: if (!visible) root.opened = false
        mainItem: Item {
        width: 326
        height: popupLayout.implicitHeight + 2 * (Kirigami.Units.largeSpacing + 5)
        Shortcut { sequence: "Escape"; enabled: popup.visible; onActivated: root.opened = false }
        Glass {
            anchors.fill: parent
            Kirigami.ImageColors { id: tint; source: art }
            accent: art.status === Image.Ready ? tint.dominant : "#877cf5"
            Behavior on accent { ColorAnimation { duration: 420 } }
        }
        Layout.minimumWidth: 290
        Layout.preferredWidth: 326
        Layout.minimumHeight: popupLayout.implicitHeight + 2 * (Kirigami.Units.largeSpacing + 5)
        Layout.preferredHeight: Layout.minimumHeight

        HoverHandler { onHoveredChanged: root.inside = hovered }
        ColumnLayout {
            id: popupLayout
            anchors.fill: parent
            anchors.margins: Kirigami.Units.largeSpacing + 5
            spacing: Kirigami.Units.smallSpacing
            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.largeSpacing
                Rectangle {
                    Layout.preferredWidth: 58
                    Layout.preferredHeight: 58
                    radius: 9
                    color: Kirigami.Theme.alternateBackgroundColor
                    Image {
                        id: art
                        anchors.fill: parent
                        source: root.coverUrl
                        fillMode: Image.PreserveAspectFit
                        asynchronous: true
                    }
                    Kirigami.Icon {
                    isMask: true
                    color: "#f7f6ff"
                        anchors.centerIn: parent
                        width: 23
                        height: 23
                        source: "multimedia-player"
                        visible: art.status !== Image.Ready
                    }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    Controls.Label {
                        color: "#f7f6ff"
                        Layout.fillWidth: true
                        text: root.track || qsTr("Нет активного воспроизведения")
                        elide: Text.ElideRight
                        font.bold: true
                    }
                    Controls.Label {
                        color: "#f7f6ff"
                        Layout.fillWidth: true
                        text: root.artist || root.player?.identity || qsTr("Запусти музыку или видео")
                        opacity: 0.72
                        elide: Text.ElideRight
                    }
                }
                Controls.ToolButton {
                    icon.color: "#f7f6ff"
                    visible: root.player?.canRaise ?? false
                    icon.name: "window-new-symbolic"
                    Accessible.name: qsTr("Открыть проигрыватель")
                    Controls.ToolTip.text: Accessible.name
                    Controls.ToolTip.visible: hovered
                    onClicked: {
                        root.opened = false;
                        root.player?.Raise();
                    }
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: root.duration > 0
                spacing: 2
                CommitSlider {
                    id: progress
                    Layout.fillWidth: true
                    Accessible.name: qsTr("Позиция в треке")
                    enabled: root.player?.canSeek ?? false
                    to: Math.max(1, root.duration)
                    stepSize: Math.min(to, 5000000)
                    snapMode: Controls.Slider.NoSnap
                    currentValue: root.position
                    onCommitted: requested => {
                        if (enabled)
                            root.player?.Seek(Math.round(requested - root.position));
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    Controls.Label {
                        color: "#f7f6ff"
                        Layout.fillWidth: true
                        text: root.timeLabel(progress.pressed ? progress.value : root.position)
                        opacity: 0.72
                    }
                    Controls.Label {
                        color: "#f7f6ff"
                        text: root.timeLabel(root.duration)
                        opacity: 0.72
                    }
                }
            }

            RowLayout {
                Layout.alignment: Qt.AlignHCenter
                ReactionButton {
                    positive: false
                    isVolna: root.player?.identity === "Volna"
                    song: root.track
                    feedback: feedbackSource
                }
                Controls.ToolButton {
                    icon.color: "#f7f6ff"
                    icon.name: "media-skip-backward-symbolic"
                    Accessible.name: qsTr("Предыдущий трек")
                    enabled: root.player?.canGoPrevious ?? false
                    onClicked: root.player?.Previous()
                }
                Transport {
                    playing: root.playing
                    Layout.preferredWidth: 38
                    Layout.preferredHeight: 38
                    Layout.alignment: Qt.AlignVCenter
                    enabled: root.canToggle
                    onClicked: root.player?.PlayPause()
                }
                Controls.ToolButton {
                    icon.color: "#f7f6ff"
                    icon.name: "media-skip-forward-symbolic"
                    Accessible.name: qsTr("Следующий трек")
                    enabled: root.player?.canGoNext ?? false
                    onClicked: root.player?.Next()
                }
                ReactionButton {
                    positive: true
                    isVolna: root.player?.identity === "Volna"
                    song: root.track
                    feedback: feedbackSource
                }
            }
            RowLayout {
                Layout.fillWidth: true
                visible: root.player?.identity === "Volna"
                ModeButton { water: true; feedback: feedbackSource; Layout.fillWidth: true }
                ModeButton { water: false; feedback: feedbackSource; Layout.fillWidth: true }
            }
            RowLayout {
                Layout.fillWidth: true
                visible: (root.player?.canControl ?? false) && root.playerVolume >= 0
                Kirigami.Icon {
                    isMask: true
                    color: "#f7f6ff"
                    source: root.playerVolume > 0 ? "audio-volume-medium-symbolic" : "audio-volume-muted-symbolic"
                    Layout.preferredWidth: 16
                    Layout.preferredHeight: 16
                }
                CommitSlider {
                    id: volume
                    Layout.fillWidth: true
                    Accessible.name: qsTr("Громкость проигрывателя")
                    stepSize: 0.05
                    snapMode: Controls.Slider.NoSnap
                    currentValue: Math.max(0, Math.min(1, root.playerVolume))
                    onCommitted: requested => root.player?.changeVolume(requested - root.playerVolume, false)
                }
                Controls.Label {
                        color: "#f7f6ff"
                    Layout.minimumWidth: 36
                    horizontalAlignment: Text.AlignRight
                    text: Math.round(volume.value * 100) + "%"
                }
            }
        }
    }
}
}

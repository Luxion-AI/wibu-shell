import QtQuick
import QtQuick.Layouts
import QtQuick.Effects

RowLayout {
    id: posterRoot

    required property var theme
    required property string clockDigits   // 4 digits e.g. "1845"
    required property string wallpaperSource
    property string fontFamily: "Google Sans Flex"
    property real uiScale: 1.0

    spacing: 42 * uiScale
    property var calInfo: computeCalendar()

    function computeCalendar() {
        var now = new Date()
        var year = now.getFullYear()
        var month = now.getMonth()
        var today = now.getDate()
        var months = [
            "JANUARY", "FEBRUARY", "MARCH", "APRIL", "MAY", "JUNE",
            "JULY", "AUGUST", "SEPTEMBER", "OCTOBER", "NOVEMBER", "DECEMBER"
        ]
        var daysInMonth = new Date(year, month + 1, 0).getDate()
        var firstSun0 = new Date(year, month, 1).getDay()
        var firstMon0 = (firstSun0 + 6) % 7
        var cells = []
        for (var i = 0; i < firstMon0; i++) cells.push(0)
        for (var d = 1; d <= daysInMonth; d++) cells.push(d)
        while (cells.length % 7 !== 0) cells.push(0)
        return {
            title: months[month] + " " + year,
            today: today,
            cells: cells
        }
    }

    // Left Poster Column: 4 Keycap Clock Digits + 3 Triptych Wallpaper Strips
    ColumnLayout {
        spacing: 20 * uiScale
        Layout.alignment: Qt.AlignVCenter

        RowLayout {
            spacing: 12 * uiScale
            Layout.alignment: Qt.AlignHCenter

            Repeater {
                model: [
                    { idx: 0, isColon: false, isCyan: false },
                    { idx: 1, isColon: false, isCyan: false },
                    { idx: -1, isColon: true, isCyan: false },
                    { idx: 2, isColon: false, isCyan: true },
                    { idx: 3, isColon: false, isCyan: true }
                ]

                delegate: Item {
                    width: modelData.isColon ? 24 * uiScale : 96 * uiScale
                    height: 116 * uiScale

                    // Diamond colon
                    Column {
                        visible: modelData.isColon
                        anchors.centerIn: parent
                        spacing: 18 * uiScale
                        Repeater {
                            model: [theme.accentMint, theme.accentCyan]
                            delegate: Rectangle {
                                width: 13 * uiScale
                                height: 13 * uiScale
                                rotation: 45
                                radius: 2
                                color: modelData
                                border.color: theme.line
                                border.width: 2
                            }
                        }
                    }

                    // Keycap digit
                    SekaiPlate {
                        visible: !modelData.isColon
                        anchors.fill: parent
                        theme: posterRoot.theme
                        plateRadius: 22 * uiScale
                        shadowOffsetY: 6 * uiScale
                        topColor: theme.mixColor(modelData.isCyan ? theme.accentCyan : theme.accentMint, theme.ringWhite, 0.26)
                        bottomColor: modelData.isCyan ? theme.accentCyan : theme.accentMint

                        Text {
                            anchors.centerIn: parent
                            text: (modelData.idx >= 0 && modelData.idx < posterRoot.clockDigits.length)
                                ? posterRoot.clockDigits.charAt(modelData.idx)
                                : "0"
                            font.family: posterRoot.fontFamily
                            font.weight: Font.ExtraBold
                            font.pixelSize: Math.round(64 * uiScale)
                            color: theme.onAccent
                        }
                    }
                }
            }
        }

        // 3 Staggered Editorial Triptych Wallpaper Strips
        RowLayout {
            spacing: 16 * uiScale
            Layout.alignment: Qt.AlignHCenter

            Repeater {
                model: [
                    { h: 170, tintAlpha: 0.16, colKey: "mint" },
                    { h: 212, tintAlpha: 0.05, colKey: "cyan" },
                    { h: 170, tintAlpha: 0.16, colKey: "alt" }
                ]

                delegate: Item {
                    width: 132 * uiScale
                    height: modelData.h * uiScale
                    Layout.alignment: Qt.AlignVCenter

                    readonly property color stripCol: modelData.colKey === "mint" ? theme.accentMint
                        : (modelData.colKey === "cyan" ? theme.accentCyan : theme.accentAlt)

                    Rectangle {
                        x: 0
                        y: 5 * uiScale
                        width: parent.width
                        height: parent.height
                        radius: 18 * uiScale
                        color: theme.lineShadow
                    }

                    Rectangle {
                        anchors.fill: parent
                        radius: 18 * uiScale
                        color: theme.line
                        border.color: theme.line
                        border.width: 1.8

                        Rectangle {
                            anchors.fill: parent
                            anchors.margins: 2.4
                            radius: 16 * uiScale
                            color: theme.surface
                            border.color: modelData.colKey === "cyan" ? theme.ringWhite : theme.mixColor(theme.ringWhite, stripCol, 0.42)
                            border.width: 2.2

                            Item {
                                id: stripInner
                                anchors.fill: parent
                                anchors.margins: 2.2

                                Item {
                                    id: stripMedia
                                    anchors.fill: parent
                                    visible: false

                                    Image {
                                        anchors.fill: parent
                                        source: posterRoot.wallpaperSource
                                        fillMode: Image.PreserveAspectCrop
                                        asynchronous: true
                                    }

                                    Rectangle {
                                        anchors.fill: parent
                                        color: theme.withAlpha(stripCol, modelData.tintAlpha)
                                    }

                                    Rectangle {
                                        anchors.top: parent.top
                                        anchors.left: parent.left
                                        anchors.right: parent.right
                                        height: 3
                                        color: theme.withAlpha(theme.ringWhite, 0.42)
                                    }
                                }

                                Item {
                                    id: stripMask
                                    anchors.fill: parent
                                    layer.enabled: true
                                    visible: false
                                    Rectangle {
                                        anchors.fill: parent
                                        radius: 13.5 * uiScale
                                        color: "black"
                                    }
                                }

                                MultiEffect {
                                    anchors.fill: parent
                                    source: stripMedia
                                    maskEnabled: true
                                    maskSource: stripMask
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Right Poster Card: Mini Month Calendar Grid (matches wibu-lock Poster Mode!)
    SekaiCard {
        theme: posterRoot.theme
        cardRadius: 22 * uiScale
        shadowOffsetY: 6 * uiScale
        Layout.preferredWidth: 296 * uiScale
        Layout.preferredHeight: (116 + Math.ceil(posterRoot.calInfo.cells.length / 7) * 34) * uiScale
        Layout.alignment: Qt.AlignVCenter

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 18 * uiScale
            spacing: 8 * uiScale

            // Month header gradient pill
            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 34 * uiScale
                radius: 11 * uiScale
                border.color: theme.line
                border.width: 1.6
                gradient: Gradient {
                    GradientStop { position: 0.0; color: theme.accentMint }
                    GradientStop { position: 1.0; color: theme.accentCyan }
                }

                Row {
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.left: parent.left
                    anchors.leftMargin: 12 * uiScale
                    spacing: 8 * uiScale

                    Rectangle {
                        width: 8 * uiScale
                        height: 8 * uiScale
                        rotation: 45
                        anchors.verticalCenter: parent.verticalCenter
                        color: theme.onAccent
                    }

                    Text {
                        text: posterRoot.calInfo.title
                        font.family: posterRoot.fontFamily
                        font.weight: Font.ExtraBold
                        font.pixelSize: Math.round(13 * uiScale)
                        color: theme.onAccent
                    }
                }
            }

            // Weekday row
            GridLayout {
                columns: 7
                columnSpacing: 4 * uiScale
                Layout.fillWidth: true

                Repeater {
                    model: ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
                    delegate: Text {
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        text: modelData
                        font.family: posterRoot.fontFamily
                        font.weight: Font.Bold
                        font.pixelSize: Math.round(11 * uiScale)
                        color: index === 5 ? theme.accentAlt : (index === 6 ? theme.coral : theme.inkSub)
                    }
                }
            }

            // Dotted divider
            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 1.5
                color: theme.withAlpha(theme.surfaceDivider, 0.55)
            }

            // Calendar days grid
            GridLayout {
                columns: 7
                columnSpacing: 4 * uiScale
                rowSpacing: 4 * uiScale
                Layout.fillWidth: true

                Repeater {
                    model: posterRoot.calInfo.cells
                    delegate: Item {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 30 * uiScale
                        readonly property bool isToday: modelData === posterRoot.calInfo.today && modelData > 0

                        // Today sticker stamp (hard offset shadow + outer ink + white ring + mint fill)
                        Rectangle {
                            visible: isToday
                            x: 0
                            y: 2.5
                            width: parent.width
                            height: parent.height
                            radius: 9 * uiScale
                            color: theme.lineShadow
                        }

                        Rectangle {
                            visible: isToday
                            anchors.fill: parent
                            radius: 9 * uiScale
                            color: theme.line
                            border.color: theme.line
                            border.width: 1.4

                            Rectangle {
                                anchors.fill: parent
                                anchors.margins: 1.6
                                radius: 7.5 * uiScale
                                color: theme.accentMint
                                border.color: theme.ringWhite
                                border.width: 1.5
                            }
                        }

                        Text {
                            anchors.centerIn: parent
                            text: modelData > 0 ? String(modelData) : ""
                            font.family: posterRoot.fontFamily
                            font.weight: Font.ExtraBold
                            font.pixelSize: Math.round(12 * uiScale)
                            color: isToday ? theme.onAccent : theme.ink
                        }
                    }
                }
            }
        }
    }
}

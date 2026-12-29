import QtQuick
import QtQuick.Layouts
import QtQuick.Effects

RowLayout {
    id: posterRoot

    required property var theme
    required property string clockDigits   // 4 digits e.g. "1845"
    required property string wallpaperSource
    property string userName: "luxion"
    property string avatarSource: ""
    property string fontFamily: "Google Sans Flex"
    property real uiScale: 1.0

    // Flush architectural grid metrics (Left column = 416px, Right card = 320px, Height = 344px)
    readonly property real digitW: 88 * uiScale
    readonly property real digitH: 104 * uiScale
    readonly property real colonW: 24 * uiScale
    readonly property real digitGap: 10 * uiScale
    readonly property real colGap: 18 * uiScale
    readonly property real stripW: 128 * uiScale
    readonly property real stripGap: 16 * uiScale
    readonly property real stripOuterH: 186 * uiScale
    readonly property real stripCenterH: 224 * uiScale
    readonly property real totalSpanW: stripW * 3 + stripGap * 2   // 416 * uiScale (matches digits row!)
    readonly property real spreadH: digitH + colGap + stripCenterH // 344 * uiScale (matches calendar card!)

    spacing: 28 * uiScale
    property var calInfo: computeCalendar()

    function computeCalendar() {
        var now = new Date()
        var year = now.getFullYear()
        var month = now.getMonth()
        var today = now.getDate()
        var weekdays = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"]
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
            weekday: weekdays[now.getDay()],
            today: today,
            cells: cells,
            rows: Math.ceil(cells.length / 7)
        }
    }

    // Left Poster Column: 4 Keycap Clock Digits + Continuous 3-Panel Editorial Triptych
    ColumnLayout {
        spacing: posterRoot.colGap
        Layout.preferredWidth: posterRoot.totalSpanW
        Layout.preferredHeight: posterRoot.spreadH
        Layout.alignment: Qt.AlignVCenter

        // Flush-width 4-digit enamel keycap clock row (416px)
        RowLayout {
            spacing: posterRoot.digitGap
            Layout.preferredWidth: posterRoot.totalSpanW
            Layout.preferredHeight: posterRoot.digitH

            Repeater {
                model: [
                    { idx: 0, isColon: false, isCyan: false },
                    { idx: 1, isColon: false, isCyan: false },
                    { idx: -1, isColon: true, isCyan: false },
                    { idx: 2, isColon: false, isCyan: true },
                    { idx: 3, isColon: false, isCyan: true }
                ]

                delegate: Item {
                    Layout.preferredWidth: modelData.isColon ? posterRoot.colonW : posterRoot.digitW
                    Layout.preferredHeight: posterRoot.digitH

                    // Vertical diamond colon
                    Column {
                        visible: modelData.isColon
                        anchors.centerIn: parent
                        spacing: 18 * uiScale
                        Repeater {
                            model: [theme.accentMint, theme.accentCyan]
                            delegate: Rectangle {
                                width: 12 * uiScale
                                height: 12 * uiScale
                                rotation: 45
                                radius: 2
                                color: modelData
                                border.color: theme.line
                                border.width: 2
                            }
                        }
                    }

                    // Keycap digit with crisp glossy top highlight
                    SekaiPlate {
                        visible: !modelData.isColon
                        anchors.fill: parent
                        theme: posterRoot.theme
                        plateRadius: 20 * uiScale
                        shadowOffsetY: 5.5 * uiScale
                        topColor: theme.mixColor(modelData.isCyan ? theme.accentCyan : theme.accentMint, theme.ringWhite, 0.34)
                        bottomColor: modelData.isCyan ? theme.accentCyan : theme.accentMint

                        // Subtle horizontal enamel specular pill at top
                        Rectangle {
                            anchors.top: parent.top
                            anchors.topMargin: 8 * uiScale
                            anchors.horizontalCenter: parent.horizontalCenter
                            width: parent.width * 0.56
                            height: 4 * uiScale
                            radius: 2 * uiScale
                            color: theme.withAlpha(theme.ringWhite, 0.45)
                        }

                        Text {
                            anchors.centerIn: parent
                            anchors.verticalCenterOffset: 2 * uiScale
                            text: (modelData.idx >= 0 && modelData.idx < posterRoot.clockDigits.length)
                                ? posterRoot.clockDigits.charAt(modelData.idx)
                                : "0"
                            font.family: posterRoot.fontFamily
                            font.weight: Font.ExtraBold
                            font.pixelSize: Math.round(58 * uiScale)
                            color: theme.onAccent
                        }
                    }
                }
            }
        }

        // True Continuous 3-Panel Staggered Editorial Triptych (416px × 224px)
        RowLayout {
            spacing: posterRoot.stripGap
            Layout.preferredWidth: posterRoot.totalSpanW
            Layout.preferredHeight: posterRoot.stripCenterH

            Repeater {
                model: [
                    { idx: 0, tag: "01", h: 186, tintAlpha: 0.14, colKey: "mint" },
                    { idx: 1, tag: "02", h: 224, tintAlpha: 0.03, colKey: "cyan" },
                    { idx: 2, tag: "03", h: 186, tintAlpha: 0.14, colKey: "alt"  }
                ]

                delegate: Item {
                    id: stripFrame
                    readonly property real frameH: modelData.h * uiScale
                    readonly property color stripCol: modelData.colKey === "mint" ? theme.accentMint
                        : (modelData.colKey === "cyan" ? theme.accentCyan : theme.accentAlt)

                    Layout.preferredWidth: posterRoot.stripW
                    Layout.preferredHeight: frameH
                    Layout.alignment: Qt.AlignVCenter

                    // Hard diagonal drop shadow
                    Rectangle {
                        x: 0
                        y: 5.5 * uiScale
                        width: parent.width
                        height: parent.height
                        radius: 18 * uiScale
                        color: theme.lineShadow
                    }

                    // Outer dark enamel rim
                    Rectangle {
                        anchors.fill: parent
                        radius: 18 * uiScale
                        color: theme.line
                        border.color: theme.line
                        border.width: 1.8

                        // Inner crisp white/accent sticker ring
                        Rectangle {
                            anchors.fill: parent
                            anchors.margins: 2.4
                            radius: 16 * uiScale
                            color: theme.surface
                            border.color: modelData.colKey === "cyan"
                                ? theme.ringWhite
                                : theme.mixColor(theme.ringWhite, stripCol, 0.48)
                            border.width: 2.1

                            Item {
                                id: stripInner
                                anchors.fill: parent
                                anchors.margins: 2.2

                                // Single panoramic canvas sliced continuously across panes 01, 02, 03
                                Item {
                                    id: stripMedia
                                    anchors.fill: parent
                                    clip: true
                                    layer.enabled: true
                                    visible: false

                                    Image {
                                        x: -modelData.idx * (posterRoot.stripW + posterRoot.stripGap)
                                        y: -(posterRoot.stripCenterH - stripInner.height) * 0.5
                                        width: posterRoot.totalSpanW
                                        height: posterRoot.stripCenterH
                                        source: posterRoot.wallpaperSource
                                        fillMode: Image.PreserveAspectCrop
                                        asynchronous: true
                                    }

                                    // Gentle color wash (stronger on outer panels for gallery depth)
                                    Rectangle {
                                        anchors.fill: parent
                                        gradient: Gradient {
                                            GradientStop { position: 0.0; color: theme.withAlpha(stripCol, modelData.tintAlpha * 0.65) }
                                            GradientStop { position: 0.7; color: theme.withAlpha(theme.bg, 0.04) }
                                            GradientStop { position: 1.0; color: theme.withAlpha(theme.lineShadow, 0.48) }
                                        }
                                    }

                                    // Crisp glass edge sheen along top of each pane
                                    Rectangle {
                                        anchors.top: parent.top
                                        anchors.left: parent.left
                                        anchors.right: parent.right
                                        height: 3 * uiScale
                                        color: theme.withAlpha(theme.ringWhite, 0.36)
                                    }

                                    // Editorial plate index tag (01 / 02 / 03)
                                    Rectangle {
                                        anchors.left: parent.left
                                        anchors.bottom: parent.bottom
                                        anchors.margins: 8 * uiScale
                                        width: tagTxt.implicitWidth + 12 * uiScale
                                        height: 18 * uiScale
                                        radius: 6 * uiScale
                                        color: theme.withAlpha(theme.bg, 0.72)
                                        border.color: theme.withAlpha(theme.ringWhite, 0.5)
                                        border.width: 1

                                        Text {
                                            id: tagTxt
                                            anchors.centerIn: parent
                                            text: modelData.tag
                                            font.family: posterRoot.fontFamily
                                            font.weight: Font.ExtraBold
                                            font.pixelSize: Math.round(9.5 * uiScale)
                                            color: modelData.colKey === "cyan" ? theme.accentCyan : stripCol
                                        }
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

    // Right Poster Card: Full-height Balanced Calendar + Integrated Profile Footer (320px × 344px)
    SekaiCard {
        theme: posterRoot.theme
        cardRadius: 22 * uiScale
        shadowOffsetY: 5.5 * uiScale
        Layout.preferredWidth: 320 * uiScale
        Layout.preferredHeight: posterRoot.spreadH
        Layout.alignment: Qt.AlignVCenter

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 18 * uiScale
            spacing: 7 * uiScale

            // Horizontal gradient month header pill + weekday chip
            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 36 * uiScale
                radius: 11 * uiScale
                border.color: theme.line
                border.width: 1.6
                gradient: Gradient {
                    orientation: Gradient.Horizontal
                    GradientStop { position: 0.0; color: theme.accentMint }
                    GradientStop { position: 1.0; color: theme.accentCyan }
                }

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 12 * uiScale
                    anchors.rightMargin: 8 * uiScale
                    spacing: 8 * uiScale

                    Rectangle {
                        width: 8 * uiScale
                        height: 8 * uiScale
                        rotation: 45
                        color: theme.onAccent
                        Layout.alignment: Qt.AlignVCenter
                    }

                    Text {
                        text: posterRoot.calInfo.title
                        font.family: posterRoot.fontFamily
                        font.weight: Font.ExtraBold
                        font.pixelSize: Math.round(13 * uiScale)
                        color: theme.onAccent
                        Layout.fillWidth: true
                    }

                    Rectangle {
                        Layout.preferredWidth: wdBadgeTxt.implicitWidth + 14 * uiScale
                        Layout.preferredHeight: 22 * uiScale
                        radius: 7 * uiScale
                        color: theme.withAlpha(theme.onAccent, 0.16)
                        border.color: theme.withAlpha(theme.onAccent, 0.28)
                        border.width: 1

                        Text {
                            id: wdBadgeTxt
                            anchors.centerIn: parent
                            text: posterRoot.calInfo.weekday
                            font.family: posterRoot.fontFamily
                            font.weight: Font.ExtraBold
                            font.pixelSize: Math.round(10 * uiScale)
                            color: theme.onAccent
                        }
                    }
                }
            }

            // Weekday row
            GridLayout {
                columns: 7
                columnSpacing: 4 * uiScale
                Layout.fillWidth: true
                Layout.preferredHeight: 18 * uiScale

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

            // Hairline divider
            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 1.5
                color: theme.withAlpha(theme.surfaceDivider, 0.55)
            }

            // Calendar days grid (stretches evenly for 4-, 5-, or 6-row months!)
            GridLayout {
                columns: 7
                columnSpacing: 4 * uiScale
                rowSpacing: 3 * uiScale
                Layout.fillWidth: true
                Layout.fillHeight: true

                Repeater {
                    model: posterRoot.calInfo.cells
                    delegate: Item {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        readonly property bool isToday: modelData === posterRoot.calInfo.today && modelData > 0

                        Item {
                            anchors.centerIn: parent
                            width: Math.min(parent.width, 34 * uiScale)
                            height: Math.min(parent.height, 29 * uiScale)

                            // Today sticker stamp
                            Rectangle {
                                visible: isToday
                                x: 0
                                y: 2.2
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
                                font.weight: isToday ? Font.ExtraBold : Font.DemiBold
                                font.pixelSize: Math.round(12 * uiScale)
                                color: isToday ? theme.onAccent : theme.ink
                            }
                        }
                    }
                }
            }

            // Compact integrated user profile footer strip
            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 42 * uiScale
                radius: 12 * uiScale
                color: theme.surfaceTile
                border.color: theme.surfaceDivider
                border.width: 1.2

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 8 * uiScale
                    anchors.rightMargin: 10 * uiScale
                    spacing: 9 * uiScale

                    // Circular avatar with double enamel ring
                    Item {
                        Layout.preferredWidth: 30 * uiScale
                        Layout.preferredHeight: 30 * uiScale

                        Rectangle {
                            anchors.fill: parent
                            radius: width * 0.5
                            color: theme.accentMint
                            border.color: theme.ringWhite
                            border.width: 1.4
                        }

                        Item {
                            id: posterAvWrap
                            anchors.fill: parent
                            anchors.margins: 2

                            Image {
                                id: posterAvImg
                                anchors.fill: parent
                                source: posterRoot.avatarSource
                                fillMode: Image.PreserveAspectCrop
                                asynchronous: true
                                visible: false
                            }

                            Item {
                                id: posterAvMask
                                anchors.fill: parent
                                layer.enabled: true
                                visible: false
                                Rectangle {
                                    anchors.fill: parent
                                    radius: width * 0.5
                                    color: "black"
                                }
                            }

                            MultiEffect {
                                anchors.fill: parent
                                source: posterAvImg
                                maskEnabled: true
                                maskSource: posterAvMask
                                visible: posterAvImg.status === Image.Ready
                            }
                        }
                    }

                    Text {
                        text: posterRoot.userName
                        font.family: posterRoot.fontFamily
                        font.weight: Font.ExtraBold
                        font.pixelSize: Math.round(13.5 * uiScale)
                        color: theme.ink
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }

                    // Active preset micro-pill
                    Rectangle {
                        Layout.preferredWidth: pChipTxt.implicitWidth + 14 * uiScale
                        Layout.preferredHeight: 22 * uiScale
                        radius: 8 * uiScale
                        color: theme.chipFill
                        border.color: theme.withAlpha(theme.accentMint, 0.55)
                        border.width: 1.1

                        Row {
                            id: pChipTxt
                            anchors.centerIn: parent
                            spacing: 5 * uiScale

                            Rectangle {
                                width: 6 * uiScale
                                height: 6 * uiScale
                                radius: 3 * uiScale
                                color: theme.green
                                anchors.verticalCenter: parent.verticalCenter
                            }

                            Text {
                                text: theme.themePreset.toUpperCase()
                                font.family: posterRoot.fontFamily
                                font.weight: Font.ExtraBold
                                font.pixelSize: Math.round(9.5 * uiScale)
                                color: theme.accentMint
                            }
                        }
                    }
                }
            }
        }
    }
}

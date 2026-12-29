import QtQuick

Item {
    id: plate

    required property var theme
    property real plateRadius: 18
    property real shadowOffsetY: 4.5
    property color topColor: theme.accentMint
    property color bottomColor: theme.accentCyan
    property bool hovered: false
    property real shimmerPhase: 0.0
    default property alias contentData: contentLayer.data

    // Hard offset shadow
    Rectangle {
        x: 0
        y: plate.shadowOffsetY
        width: parent.width
        height: parent.height
        radius: plate.plateRadius + 2.2
        color: plate.theme.lineShadow
    }

    // Outer dark ink frame
    Rectangle {
        anchors.fill: parent
        radius: plate.plateRadius + 2.2
        color: plate.theme.line
        border.color: plate.theme.line
        border.width: 1.6

        // Inner white sticker ring + pastel/mint vertical gradient
        Rectangle {
            id: body
            anchors.fill: parent
            anchors.margins: 2.2
            radius: plate.plateRadius
            border.color: plate.theme.ringWhite
            border.width: 2.2
            clip: true

            gradient: Gradient {
                GradientStop {
                    position: 0.0
                    color: plate.hovered
                        ? plate.theme.mixColor(plate.topColor, "#ffffff", 0.14)
                        : plate.topColor
                }
                GradientStop {
                    position: 1.0
                    color: plate.hovered
                        ? plate.theme.mixColor(plate.bottomColor, "#ffffff", 0.10)
                        : plate.bottomColor
                }
            }

            // Hexagonal halftone DotField + 2 slanted glossy bands (SekaiPop signature)
            Canvas {
                id: dotCanvas
                anchors.fill: parent
                anchors.margins: 2
                onWidthChanged: requestPaint()
                onHeightChanged: requestPaint()
                onPaint: {
                    var ctx = getContext("2d")
                    ctx.clearRect(0, 0, width, height)

                    // Hexagonal halftone dot field
                    var spacing = 11
                    var rowH = spacing * 0.866
                    ctx.fillStyle = "rgba(255, 255, 255, 0.22)"
                    var rIdx = 0
                    for (var y = 6; y < height - 4; y += rowH) {
                        var xOff = (rIdx % 2 === 0) ? 6 : (6 + spacing * 0.5)
                        for (var x = xOff; x < width - 4; x += spacing) {
                            ctx.beginPath()
                            ctx.arc(x, y, 1.35, 0, Math.PI * 2)
                            ctx.fill()
                        }
                        rIdx++
                    }

                    // Two slanted glossy diagonal highlight bands
                    ctx.fillStyle = "rgba(255, 255, 255, 0.22)"
                    ctx.beginPath()
                    ctx.moveTo(width * 0.14, 0)
                    ctx.lineTo(width * 0.28, 0)
                    ctx.lineTo(width * 0.16, height)
                    ctx.lineTo(width * 0.02, height)
                    ctx.closePath()
                    ctx.fill()

                    ctx.fillStyle = "rgba(255, 255, 255, 0.13)"
                    ctx.beginPath()
                    ctx.moveTo(width * 0.34, 0)
                    ctx.lineTo(width * 0.41, 0)
                    ctx.lineTo(width * 0.29, height)
                    ctx.lineTo(width * 0.22, height)
                    ctx.closePath()
                    ctx.fill()
                }
            }

            // Top gloss hairline
            Rectangle {
                anchors.top: parent.top
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.topMargin: 3
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                height: 2.5
                radius: 1.5
                color: Qt.rgba(1, 1, 1, 0.42)
            }

            Item {
                id: contentLayer
                anchors.fill: parent
            }
        }
    }
}

import QtQuick

Item {
    id: card

    required property var theme
    property real cardRadius: 24
    property real shadowOffsetY: 6
    property real bodyOpacity: 0.94
    property color ringColor: theme.ringWhite
    property real ringWidth: 2.2
    property color fillColor: theme.surface
    default property alias contentData: innerSlot.data

    // Layer 0: Hard-offset SekaiPop shadow (zero blur!)
    Rectangle {
        x: 0
        y: card.shadowOffsetY
        width: parent.width
        height: parent.height
        radius: card.cardRadius + 2.5
        color: card.theme.lineShadow
    }

    // Layer 1: Outer dark ink rim
    Rectangle {
        anchors.fill: parent
        radius: card.cardRadius + 2.5
        color: card.theme.line
        border.color: card.theme.line
        border.width: 1.8

        // Layer 2: Crisp inner sticker ring + dark enamel body
        Rectangle {
            anchors.fill: parent
            anchors.margins: 2.4
            radius: card.cardRadius
            color: card.theme.withAlpha(card.fillColor, card.bodyOpacity)
            border.color: card.ringColor
            border.width: card.ringWidth
            clip: true

            // Subtle top specular hairline
            Rectangle {
                anchors.top: parent.top
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.topMargin: 3
                anchors.leftMargin: card.cardRadius * 0.7
                anchors.rightMargin: card.cardRadius * 0.7
                height: 2
                radius: 1
                color: card.theme.withAlpha(card.theme.ringWhite, 0.20)
            }

            Item {
                id: innerSlot
                anchors.fill: parent
            }
        }
    }
}

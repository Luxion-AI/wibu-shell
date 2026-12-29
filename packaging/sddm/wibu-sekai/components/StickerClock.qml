import QtQuick

Canvas {
    id: clockCanvas

    required property var theme
    property string clockText: "00:00"
    property string fontFamily: "Google Sans Flex"
    property real fontPixelSize: 152

    implicitWidth: Math.round(fontPixelSize * 3.65)
    implicitHeight: Math.round(fontPixelSize * 1.26)

    onClockTextChanged: requestPaint()
    onFontPixelSizeChanged: requestPaint()
    onFontFamilyChanged: requestPaint()
    onWidthChanged: requestPaint()
    onHeightChanged: requestPaint()

    Connections {
        target: clockCanvas.theme
        function onLineChanged() { clockCanvas.requestPaint() }
        function onRingWhiteChanged() { clockCanvas.requestPaint() }
        function onNumberFillChanged() { clockCanvas.requestPaint() }
    }

    onPaint: {
        var ctx = getContext("2d")
        ctx.clearRect(0, 0, width, height)
        if (!clockText || clockText.length === 0) return

        var s = fontPixelSize / 156.0
        var baseX = 16 * s
        var baseY = height * 0.52
        var ringR = 4.6 * s
        var outlineR = 9.4 * s

        ctx.font = "800 " + Math.round(fontPixelSize) + "px \"" + fontFamily + "\""
        ctx.textAlign = "left"
        ctx.textBaseline = "middle"

        function stamp(cx, cy, rad, steps, col) {
            ctx.fillStyle = col
            for (var i = 0; i < steps; i++) {
                var a = (i * Math.PI * 2) / steps
                ctx.fillText(clockText, cx + Math.cos(a) * rad, cy + Math.sin(a) * rad)
            }
        }

        // 1. Hard diagonal SekaiPop offset drop shadow
        stamp(baseX + 5.5 * s, baseY + 8.5 * s, outlineR, 14, theme.lineShadow.toString())
        // 2. Thick outer dark enamel rim
        stamp(baseX, baseY, outlineR, 24, theme.line.toString())
        // 3. Crisp white inner sticker ring (solid filled ring via 2 concentric passes)
        stamp(baseX, baseY, ringR, 20, theme.ringWhite.toString())
        stamp(baseX, baseY, ringR * 0.55, 12, theme.ringWhite.toString())
        // 4. Bold dark enamel sticker face
        ctx.fillStyle = theme.numberFill.toString()
        ctx.fillText(clockText, baseX, baseY)
    }
}

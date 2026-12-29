import QtQuick

Canvas {
    id: atmo

    required property var theme
    property real phase: 0.0
    property real parallaxX: 0.0
    property real parallaxY: 0.0
    property bool active: true

    readonly property var sparkleSpecs: [
        [0.19, 0.11, 13.0, 0.0],
        [0.47, 0.08,  9.5, 1.2],
        [0.64, 0.21, 16.5, 2.1],
        [0.80, 0.14, 11.5, 3.0],
        [0.91, 0.42, 14.5, 0.8],
        [0.57, 0.63, 10.5, 4.1],
        [0.32, 0.47, 11.0, 2.7],
        [0.73, 0.56,  8.5, 5.0]
    ]

    readonly property var moteSpecs: [
        [0.08, 0.24, 2.2, 0.18, 0.0],
        [0.16, 0.72, 1.8, 0.25, 1.1],
        [0.29, 0.18, 2.5, 0.15, 2.3],
        [0.41, 0.84, 1.9, 0.21, 0.7],
        [0.52, 0.36, 2.1, 0.19, 3.4],
        [0.63, 0.79, 2.4, 0.16, 4.8],
        [0.76, 0.28, 1.8, 0.23, 1.9],
        [0.88, 0.66, 2.6, 0.17, 5.2],
        [0.94, 0.19, 2.0, 0.22, 2.8],
        [0.36, 0.59, 1.7, 0.20, 4.0]
    ]

    Timer {
        interval: 33
        running: atmo.active && atmo.visible
        repeat: true
        onTriggered: {
            atmo.phase = (atmo.phase + 0.042) % (Math.PI * 200)
            atmo.requestPaint()
        }
    }

    Connections {
        target: atmo.theme
        function onThemePresetChanged() { atmo.requestPaint() }
        function onThemeModeChanged() { atmo.requestPaint() }
    }

    onWidthChanged: requestPaint()
    onHeightChanged: requestPaint()

    onPaint: {
        var ctx = getContext("2d")
        ctx.clearRect(0, 0, width, height)

        // Vertical readability scrim adapted cleanly to dark / darker / light mode
        var grad = ctx.createLinearGradient(0, 0, 0, height)
        if (theme.isDark) {
            grad.addColorStop(0.0, "rgba(10, 13, 22, 0.50)")
            grad.addColorStop(0.45, "rgba(10, 13, 22, 0.16)")
            grad.addColorStop(1.0, "rgba(8, 10, 18, 0.70)")
        } else {
            var sf = theme.surface
            var sr = Math.round(sf.r * 255)
            var sg = Math.round(sf.g * 255)
            var sb = Math.round(sf.b * 255)
            grad.addColorStop(0.0, "rgba(" + sr + "," + sg + "," + sb + ",0.38)")
            grad.addColorStop(0.45, "rgba(" + sr + "," + sg + "," + sb + ",0.10)")
            grad.addColorStop(1.0, "rgba(" + sr + "," + sg + "," + sb + ",0.46)")
        }
        ctx.fillStyle = grad
        ctx.fillRect(0, 0, width, height)

        var mint = theme.accentMint
        var alt = theme.accentAlt
        var rw = theme.ringWhite

        // Subtle atmospheric motes
        for (var m = 0; m < moteSpecs.length; m++) {
            var ms = moteSpecs[m]
            var driftY = ((ms[1] + phase * ms[3] * 0.03) % 1.0)
            var driftX = ms[0] + Math.sin(phase * 0.4 + ms[4]) * 0.012
            var mx = driftX * width + parallaxX * 0.45
            var my = driftY * height + parallaxY * 0.45
            var ma = 0.22 + 0.22 * (Math.sin(phase * 0.8 + ms[4]) * 0.5 + 0.5)
            var mc = theme.isMono ? rw : mint
            ctx.fillStyle = "rgba(" + Math.round(mc.r * 255) + "," + Math.round(mc.g * 255) + "," + Math.round(mc.b * 255) + "," + ma.toFixed(3) + ")"
            ctx.beginPath()
            ctx.arc(mx, my, ms[2], 0, Math.PI * 2)
            ctx.fill()
        }

        // 8 softly breathing 4-pointed Sekai sparkles
        for (var i = 0; i < sparkleSpecs.length; i++) {
            var sp = sparkleSpecs[i]
            var pulse = 0.35 + 0.65 * (Math.sin(phase * 1.15 + sp[3]) * 0.5 + 0.5)
            var r = sp[2] * (0.65 + 0.35 * pulse) * (height / 1080.0)
            var cx = width * sp[0] + parallaxX * (0.6 + (i % 3) * 0.22)
            var cy = height * sp[1] + parallaxY * (0.6 + (i % 3) * 0.22)

            var cBase = theme.isMono ? rw
                      : (i % 3 === 0) ? theme.mixColor(mint, rw, 0.45)
                      : (i % 3 === 1) ? theme.mixColor(alt, rw, 0.55)
                      : rw
            var alpha = (0.74 * pulse).toFixed(3)
            ctx.fillStyle = "rgba(" + Math.round(cBase.r * 255) + "," + Math.round(cBase.g * 255) + "," + Math.round(cBase.b * 255) + "," + alpha + ")"
            ctx.beginPath()
            ctx.moveTo(cx, cy - r)
            ctx.quadraticCurveTo(cx, cy, cx + r, cy)
            ctx.quadraticCurveTo(cx, cy, cx, cy + r)
            ctx.quadraticCurveTo(cx, cy, cx - r, cy)
            ctx.quadraticCurveTo(cx, cy, cx, cy - r)
            ctx.closePath()
            ctx.fill()

            ctx.strokeStyle = "rgba(255,255,255," + (0.35 * pulse).toFixed(3) + ")"
            ctx.lineWidth = 0.8
            ctx.stroke()
        }
    }
}

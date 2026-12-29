import QtQuick

Item {
    id: overlay

    required property var theme
    property string fontFamily: "Google Sans Flex"

    // Boot-in state: starts on exact Plymouth dark-enamel + diamond crest frame, then opens via SekaiPop Iris!
    property real bootProgress: 0.0
    property bool bootFinished: false

    // Power-out state (Sleep / Reboot / Poweroff from SDDM)
    property bool powerOutActive: false
    property string powerOutLabel: ""
    property real powerOutProgress: 0.0
    property real crestSpin: 0.0

    visible: !bootFinished || powerOutActive

    function startBootReveal() {
        bootFinished = false
        bootProgress = 0.0
        bootAnim.restart()
    }

    function startPowerOut(label, callback) {
        powerOutLabel = label
        powerOutActive = true
        powerOutProgress = 0.0
        powerOutCallback = callback
        powerOutAnim.restart()
    }

    property var powerOutCallback: null

    Timer {
        interval: 24
        running: overlay.visible
        repeat: true
        onTriggered: {
            overlay.crestSpin = (overlay.crestSpin + 0.08) % (Math.PI * 200)
            irisCanvas.requestPaint()
        }
    }

    SequentialAnimation {
        id: bootAnim
        PauseAnimation { duration: 140 }
        NumberAnimation {
            target: overlay
            property: "bootProgress"
            from: 0.0
            to: 1.0
            duration: 680
            easing.type: Easing.OutCubic
        }
        ScriptAction {
            script: {
                overlay.bootFinished = true
            }
        }
    }

    SequentialAnimation {
        id: powerOutAnim
        NumberAnimation {
            target: overlay
            property: "powerOutProgress"
            from: 0.0
            to: 1.0
            duration: 360
            easing.type: Easing.InOutCubic
        }
        ScriptAction {
            script: {
                if (overlay.powerOutCallback) {
                    overlay.powerOutCallback()
                }
            }
        }
    }

    Canvas {
        id: irisCanvas
        anchors.fill: parent
        onWidthChanged: requestPaint()
        onHeightChanged: requestPaint()

        function drawDiamond(ctx, cx, cy, r, fillStyle) {
            ctx.fillStyle = fillStyle
            ctx.beginPath()
            ctx.moveTo(cx, cy - r)
            ctx.lineTo(cx + r, cy)
            ctx.lineTo(cx, cy + r)
            ctx.lineTo(cx - r, cy)
            ctx.closePath()
            ctx.fill()
        }

        function drawCrest(ctx, cx, cy, sc, alpha) {
            if (alpha <= 0.01) return
            ctx.save()
            ctx.globalAlpha = alpha

            // Outer clockwise segmented gyro dial ring (matches Plymouth v2 halo_outer.png!)
            var outerR = 94 * sc
            ctx.lineWidth = 2.2 * sc
            ctx.lineCap = "round"
            for (var j = 0; j < 8; j++) {
                var b0 = overlay.crestSpin * 0.48 + j * (Math.PI / 4) + 0.14
                ctx.strokeStyle = (j % 2 === 0)
                    ? theme.withAlpha(theme.accentMint, 0.56).toString()
                    : theme.withAlpha(theme.line, 0.78).toString()
                ctx.beginPath()
                ctx.arc(cx, cy, outerR, b0, b0 + 0.42)
                ctx.stroke()
            }
            for (var k = 0; k < 4; k++) {
                var ka = overlay.crestSpin * 0.48 + k * (Math.PI * 0.5)
                var dx = cx + Math.cos(ka) * outerR
                var dy = cy + Math.sin(ka) * outerR
                drawDiamond(ctx, dx, dy, 4.4 * sc, (k % 2 === 0 ? theme.accentCyan : theme.accentMint).toString())
                drawDiamond(ctx, dx, dy, 2.0 * sc, theme.ringWhite.toString())
            }

            // Inner counter-rotating dual accent halo arcs (matches Plymouth v2 halo.png!)
            var haloR = 66 * sc
            ctx.lineWidth = 3.4 * sc
            ctx.lineCap = "round"
            for (var i = 0; i < 2; i++) {
                var a0 = -overlay.crestSpin * 1.1 + i * Math.PI
                ctx.strokeStyle = i === 0 ? theme.accentMint.toString() : theme.accentCyan.toString()
                ctx.beginPath()
                ctx.arc(cx, cy, haloR, a0, a0 + 1.48)
                ctx.stroke()
            }

            // Hard offset shadow + 3-layer SekaiPop Diamond Crest
            drawDiamond(ctx, cx + 3.2 * sc, cy + 5.8 * sc, 48 * sc, theme.lineShadow.toString())
            drawDiamond(ctx, cx, cy, 48 * sc, theme.line.toString())
            drawDiamond(ctx, cx, cy, 42 * sc, theme.ringWhite.toString())
            var g = ctx.createLinearGradient(cx, cy - 34 * sc, cx, cy + 34 * sc)
            g.addColorStop(0.0, theme.accentMint.toString())
            g.addColorStop(1.0, theme.accentCyan.toString())
            drawDiamond(ctx, cx, cy, 34 * sc, g)
            drawDiamond(ctx, cx, cy, 14.5 * sc, theme.line.toString())
            drawDiamond(ctx, cx, cy, 11.5 * sc, theme.chipFill.toString())
            drawDiamond(ctx, cx, cy, 5.2 * sc, theme.ringWhite.toString())

            ctx.restore()
        }

        onPaint: {
            var ctx = getContext("2d")
            ctx.clearRect(0, 0, width, height)
            var cx = width * 0.5
            var cy = height * 0.5
            var diag = Math.sqrt(width * width + height * height) * 0.58
            var sc = height / 1080.0

            // 1. Boot reveal from Plymouth dark-enamel + crest
            if (!overlay.bootFinished) {
                var t = overlay.bootProgress
                var veilAlpha = Math.max(0.0, 1.0 - Math.min(1.0, t * 1.45))
                if (veilAlpha > 0.005) {
                    var bg = theme.bg
                    ctx.fillStyle = "rgba(" + Math.round(bg.r * 255) + "," + Math.round(bg.g * 255) + "," + Math.round(bg.b * 255) + "," + veilAlpha.toFixed(3) + ")"
                    ctx.fillRect(0, 0, width, height)
                }

                // Expanding double-ring SekaiPop Iris
                if (t > 0.01 && t < 0.99) {
                    var r = Math.max(12, t * diag * 1.18)
                    var env = Math.max(0.0, 1.0 - t)
                    ctx.strokeStyle = theme.withAlpha(theme.ringWhite, env * 0.92).toString()
                    ctx.lineWidth = (12 * env + 2) * sc
                    ctx.beginPath()
                    ctx.arc(cx, cy, r, 0, Math.PI * 2)
                    ctx.stroke()

                    if (r > 30 * sc) {
                        ctx.strokeStyle = theme.withAlpha(theme.accentCyan, env * 0.85).toString()
                        ctx.lineWidth = (5.5 * env + 1.5) * sc
                        ctx.beginPath()
                        ctx.arc(cx, cy, r - 22 * sc, 0, Math.PI * 2)
                        ctx.stroke()
                    }
                }

                var crestAlpha = Math.max(0.0, 1.0 - Math.min(1.0, t * 2.2))
                drawCrest(ctx, cx, cy, (1.0 + t * 0.16) * sc, crestAlpha)
            }

            // 2. Power-out dark-enamel curtain (hands off cleanly into Plymouth Shutdown/Reboot!)
            if (overlay.powerOutActive) {
                var p = overlay.powerOutProgress
                var bg2 = theme.bg
                ctx.fillStyle = "rgba(" + Math.round(bg2.r * 255) + "," + Math.round(bg2.g * 255) + "," + Math.round(bg2.b * 255) + "," + p.toFixed(3) + ")"
                ctx.fillRect(0, 0, width, height)

                var ca = Math.max(0.0, (p - 0.18) / 0.82)
                drawCrest(ctx, cx, cy - 30 * sc, (0.78 + 0.22 * ca) * sc, ca)

                if (ca > 0.05 && overlay.powerOutLabel !== "") {
                    ctx.save()
                    ctx.globalAlpha = ca
                    ctx.font = "800 " + Math.round(20 * sc) + "px \"" + overlay.fontFamily + "\""
                    ctx.textAlign = "center"
                    ctx.textBaseline = "middle"
                    ctx.fillStyle = theme.ink.toString()
                    ctx.fillText(overlay.powerOutLabel, cx, cy + 72 * sc)
                    ctx.restore()
                }
            }
        }
    }
}

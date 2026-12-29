import QtQuick

// SekaiPop Radial Quick-Access Theme Selector Wheel (12 Presets + Center Mode Switcher)
// Mirrors Wibu-Shell's `crates/ui/src/radial_wheel.rs` geometry & Dark Enamel arcade sticker craft.
Item {
    id: wheelRoot

    required property var theme
    property string uiFont: "Google Sans Flex"
    property string iconFont: "Material Symbols Rounded"
    property real uiScale: 1.0

    property bool wheelOpen: false
    property real openProgress: 0.0
    property int selectedIndex: 0
    property int appliedIndex: 0
    property int themePage: 0
    property bool hubHovered: false

    // Saved snapshot for clean cancel/revert on Esc or outside click
    property string origPreset: "titanium"
    property string origMode: "dark"
    property bool origWasSyncedCustom: false

    // Spring-animated visual state (per-wedge radial pop + shortest-arc needle)
    property var slicePops: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    property var sliceVels: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    property real needleAngle: -Math.PI * 0.5 + (Math.PI / 12.0)
    property real needleVel: 0.0

    signal closed()

    readonly property var pagePresets: themePage === 1
        ? theme.presetCatalog.slice(12)
        : theme.presetCatalog.slice(0, 12)
    readonly property int sectorCount: pagePresets.length
    readonly property real anglePer: (Math.PI * 2.0) / Math.max(1, sectorCount)
    readonly property real wheelPx: Math.round(620 * uiScale)
    readonly property real wedgeInner: 96 * uiScale
    readonly property real wedgeOuter: 240 * uiScale
    readonly property real hubRadius: 84 * uiScale
    readonly property real deadOuter: 288 * uiScale
    readonly property real popOffset: 15 * uiScale
    readonly property real wedgeGap: 0.036

    visible: wheelOpen || openProgress > 0.01
    anchors.fill: parent

    function indexForPreset(presetId) {
        var cat = theme.presetCatalog
        for (var i = 0; i < cat.length; i++) {
            if (cat[i].id === presetId) return i
        }
        return 0
    }

    function toggleThemePage() {
        themePage = (themePage === 0) ? 1 : 0
        var n = pagePresets.length
        selectedIndex = 0
        var pops = []
        var vels = []
        for (var i = 0; i < n; i++) {
            pops.push(0.0)
            vels.push(0.0)
        }
        slicePops = pops
        sliceVels = vels
        needleAngle = sectorMidAngle(0)
        needleVel = 0.0
        var item = pagePresets[0]
        if (item) {
            theme.applyBuiltinPreset(item.id, theme.themeMode)
        }
        wheelCanvas.requestPaint()
    }

    function sectorMidAngle(idx) {
        return -Math.PI * 0.5 + anglePer * (idx + 0.5)
    }

    function shortestAngleTarget(current, target) {
        var tau = Math.PI * 2.0
        var diff = ((target - current + Math.PI) % tau + tau) % tau - Math.PI
        return current + diff
    }

    function previewIndex(idx) {
        if (idx < 0 || idx >= sectorCount) return
        selectedIndex = idx
        var item = pagePresets[idx]
        if (item) {
            theme.applyBuiltinPreset(item.id, theme.themeMode)
        }
        wheelCanvas.requestPaint()
    }

    function open() {
        origPreset = theme.themePreset
        origMode = theme.themeMode
        origWasSyncedCustom = (origPreset === "matugen" || origPreset === "custom")
        var fullIdx = indexForPreset(origPreset)
        if (fullIdx >= 12) {
            themePage = 1
            appliedIndex = fullIdx - 12
        } else {
            themePage = 0
            appliedIndex = fullIdx
        }
        selectedIndex = appliedIndex
        hubHovered = false
        needleAngle = sectorMidAngle(selectedIndex)
        needleVel = 0.0
        var pops = []
        var vels = []
        for (var i = 0; i < sectorCount; i++) {
            pops.push(0.0)
            vels.push(0.0)
        }
        slicePops = pops
        sliceVels = vels
        wheelOpen = true
        closeAnim.stop()
        openAnim.restart()
        wheelRoot.forceActiveFocus()
        wheelCanvas.requestPaint()
    }

    function commitAndClose() {
        if (!wheelOpen) return
        var item = pagePresets[selectedIndex]
        if (item) {
            theme.applyBuiltinPreset(item.id, theme.themeMode)
            appliedIndex = selectedIndex
        }
        wheelOpen = false
        openAnim.stop()
        closeAnim.restart()
    }

    function cancelAndClose() {
        if (!wheelOpen) return
        if (origWasSyncedCustom && theme.syncedSnapshot) {
            theme.applyJson(theme.syncedSnapshot)
        } else {
            theme.applyBuiltinPreset(origPreset, origMode)
        }
        wheelOpen = false
        openAnim.stop()
        closeAnim.restart()
    }

    function stepSelection(delta) {
        var n = sectorCount
        var next = ((selectedIndex + delta) % n + n) % n
        hubHovered = false
        previewIndex(next)
    }

    function cycleModeLive() {
        theme.cycleMode()
        wheelCanvas.requestPaint()
    }

    function rgbaCss(col, alpha) {
        var c = (typeof col === "string") ? Qt.color(col) : col
        var r = Math.round(c.r * 255)
        var g = Math.round(c.g * 255)
        var b = Math.round(c.b * 255)
        var a = (alpha !== undefined) ? alpha : c.a
        return "rgba(" + r + "," + g + "," + b + "," + a.toFixed(3) + ")"
    }

    function hitSector(mx, my) {
        var cx = wheelPx * 0.5
        var cy = wheelPx * 0.5
        var dx = mx - cx
        var dy = my - cy
        var dist = Math.sqrt(dx * dx + dy * dy)
        if (dist <= hubRadius) return -2 // center medallion hub
        if (dist > deadOuter) return -1  // outside bumper
        if (dist < wedgeInner - 6 * uiScale) return -2
        var tau = Math.PI * 2.0
        var theta = Math.atan2(dy, dx) + Math.PI * 0.5
        var norm = ((theta % tau) + tau) % tau
        return Math.floor(norm / anglePer) % sectorCount
    }

    NumberAnimation {
        id: openAnim
        target: wheelRoot
        property: "openProgress"
        from: 0.0
        to: 1.0
        duration: 280
        easing.type: Easing.OutBack
        easing.overshoot: 1.08
    }

    NumberAnimation {
        id: closeAnim
        target: wheelRoot
        property: "openProgress"
        to: 0.0
        duration: 180
        easing.type: Easing.InCubic
        onFinished: wheelRoot.closed()
    }

    // 60 FPS spring physics loop while wheel is visible
    Timer {
        id: springTimer
        interval: 16
        repeat: true
        running: wheelRoot.visible
        onTriggered: {
            var dt = 0.016
            var changed = false

            // Per-wedge pop springs (matches radial_wheel.rs stiffness=420, damping=27)
            var pops = wheelRoot.slicePops
            var vels = wheelRoot.sliceVels
            for (var i = 0; i < wheelRoot.sectorCount; i++) {
                var target = (i === wheelRoot.selectedIndex && !wheelRoot.hubHovered) ? 1.0 : 0.0
                var force = (target - pops[i]) * 420.0 - vels[i] * 27.0
                vels[i] += force * dt
                pops[i] += vels[i] * dt
                if (Math.abs(target - pops[i]) > 0.002 || Math.abs(vels[i]) > 0.002) {
                    changed = true
                } else {
                    pops[i] = target
                    vels[i] = 0.0
                }
            }
            wheelRoot.slicePops = pops
            wheelRoot.sliceVels = vels

            // Compass reticle needle spring (shortest arc, stiffness=440, damping=28)
            var tgtAng = wheelRoot.shortestAngleTarget(wheelRoot.needleAngle, wheelRoot.sectorMidAngle(wheelRoot.selectedIndex))
            var nForce = (tgtAng - wheelRoot.needleAngle) * 440.0 - wheelRoot.needleVel * 28.0
            wheelRoot.needleVel += nForce * dt
            wheelRoot.needleAngle += wheelRoot.needleVel * dt
            if (Math.abs(tgtAng - wheelRoot.needleAngle) > 0.001 || Math.abs(wheelRoot.needleVel) > 0.001) {
                changed = true
            } else {
                wheelRoot.needleAngle = tgtAng
                wheelRoot.needleVel = 0.0
            }

            if (changed || openAnim.running || closeAnim.running) {
                wheelCanvas.requestPaint()
            }
        }
    }

    onOpenProgressChanged: wheelCanvas.requestPaint()

    // Repaint when live theme tokens mutate
    Connections {
        target: wheelRoot.theme
        function onThemePresetChanged() { if (wheelRoot.visible) wheelCanvas.requestPaint() }
        function onThemeModeChanged() { if (wheelRoot.visible) wheelCanvas.requestPaint() }
    }

    // Keyboard navigation when wheel is open
    Keys.onPressed: function(event) {
        if (!wheelRoot.wheelOpen) return
        if (event.key === Qt.Key_Escape) {
            wheelRoot.cancelAndClose()
            event.accepted = true
        } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
            wheelRoot.commitAndClose()
            event.accepted = true
        } else if (event.key === Qt.Key_Right || event.key === Qt.Key_Down) {
            wheelRoot.stepSelection(1)
            event.accepted = true
        } else if (event.key === Qt.Key_Left || event.key === Qt.Key_Up) {
            wheelRoot.stepSelection(-1)
            event.accepted = true
        } else if (event.key === Qt.Key_M) {
            wheelRoot.cycleModeLive()
            event.accepted = true
        } else if (event.key === Qt.Key_Tab || event.key === Qt.Key_P) {
            wheelRoot.toggleThemePage()
            event.accepted = true
        } else if (event.key === Qt.Key_T && (event.modifiers & Qt.AltModifier)) {
            wheelRoot.cancelAndClose()
            event.accepted = true
        }
    }

    // 1. Enamel backdrop scrim (click outside cancels cleanly)
    Rectangle {
        anchors.fill: parent
        color: theme.withAlpha(theme.line, Math.min(0.58, 0.54 * Math.min(1.0, Math.max(0.0, wheelRoot.openProgress))))

        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.LeftButton | Qt.RightButton
            onClicked: wheelRoot.cancelAndClose()
        }
    }

    // 2. Centered Column: Header Tag + 620x620 Arcade Radial Wheel + Keycap Hint Bar
    Column {
        anchors.centerIn: parent
        spacing: Math.round(10 * uiScale)
        opacity: Math.min(1.0, Math.max(0.0, wheelRoot.openProgress * 1.15))

        // Top Floating Arcade Title Pill
        SekaiCard {
            anchors.horizontalCenter: parent.horizontalCenter
            theme: wheelRoot.theme
            width: titleRow.implicitWidth + Math.round(30 * uiScale)
            height: Math.round(38 * uiScale)
            cardRadius: 14 * uiScale
            shadowOffsetY: 3.5 * uiScale
            fillColor: theme.chipFill

            Row {
                id: titleRow
                anchors.centerIn: parent
                spacing: Math.round(8 * uiScale)
                Rectangle {
                    width: 8 * uiScale; height: 8 * uiScale; rotation: 45
                    color: theme.accentMint
                    border.color: theme.line; border.width: 1.2
                    anchors.verticalCenter: parent.verticalCenter
                }
                Text {
                    text: wheelRoot.themePage === 1 ? "2/2 · ATELIER" : "1/2 · CLASSICS"
                    font.family: wheelRoot.uiFont
                    font.weight: Font.ExtraBold
                    font.pixelSize: Math.round(11.0 * uiScale)
                    font.letterSpacing: 0.8
                    color: theme.chipInk
                    anchors.verticalCenter: parent.verticalCenter
                    MouseArea {
                        anchors.fill: parent
                        cursorShape: Qt.PointingHandCursor
                        onClicked: wheelRoot.toggleThemePage()
                    }
                }
                Rectangle {
                    width: modeBadgeTxt.implicitWidth + 14 * uiScale
                    height: 20 * uiScale
                    radius: 8 * uiScale
                    color: theme.accentMint
                    border.color: theme.line
                    border.width: 1.2
                    anchors.verticalCenter: parent.verticalCenter
                    Text {
                        id: modeBadgeTxt
                        anchors.centerIn: parent
                        text: theme.themeMode.toUpperCase()
                        font.family: wheelRoot.uiFont
                        font.weight: Font.ExtraBold
                        font.pixelSize: Math.round(9.5 * uiScale)
                        color: theme.onAccent
                    }
                }
            }
        }

        // Main 12-Wedge SekaiPop Radial Canvas
        Item {
            width: wheelRoot.wheelPx
            height: wheelRoot.wheelPx
            anchors.horizontalCenter: parent.horizontalCenter

            Canvas {
                id: wheelCanvas
                anchors.fill: parent
                antialiasing: true
                renderStrategy: Canvas.Cooperative

                onPaint: {
                    var ctx = getContext("2d")
                    var w = width
                    var h = height
                    ctx.clearRect(0, 0, w, h)

                    var s = wheelRoot.uiScale
                    var p = Math.max(0.0, Math.min(1.15, wheelRoot.openProgress))
                    var scale = Math.max(0.1, 0.72 + 0.28 * p)
                    var cx = w * 0.5
                    var cy = h * 0.5
                    var inner = wheelRoot.wedgeInner * scale
                    var outer = wheelRoot.wedgeOuter * scale
                    var hubR = wheelRoot.hubRadius * scale
                    var bumperR = (wheelRoot.wedgeOuter + 30 * s) * scale
                    var ringR = (wheelRoot.wedgeOuter + 23 * s) * scale
                    var dialR = (wheelRoot.wedgeOuter + 15 * s) * scale
                    var cat = wheelRoot.pagePresets
                    var count = cat.length
                    var tau = Math.PI * 2.0
                    var halfPi = Math.PI * 0.5
                    var anglePer = tau / count
                    var gap = wheelRoot.wedgeGap

                    function strokeCircle(x, y, r, col, lw) {
                        ctx.beginPath()
                        ctx.arc(x, y, r, 0, tau)
                        ctx.strokeStyle = col
                        ctx.lineWidth = lw
                        ctx.stroke()
                    }
                    function fillCircle(x, y, r, col) {
                        ctx.beginPath()
                        ctx.arc(x, y, r, 0, tau)
                        ctx.fillStyle = col
                        ctx.fill()
                    }
                    function traceWedge(ox, oy, idx, rIn, rOut) {
                        var a0 = -halfPi + anglePer * idx + gap * 0.5
                        var a1 = a0 + anglePer - gap
                        ctx.beginPath()
                        ctx.arc(ox, oy, rOut, a0, a1, false)
                        ctx.arc(ox, oy, rIn, a1, a0, true)
                        ctx.closePath()
                    }
                    function drawDiamond(x, y, r, fillCol, strokeCol, lw) {
                        ctx.beginPath()
                        ctx.moveTo(x, y - r)
                        ctx.lineTo(x + r, y)
                        ctx.lineTo(x, y + r)
                        ctx.lineTo(x - r, y)
                        ctx.closePath()
                        ctx.fillStyle = fillCol
                        ctx.fill()
                        if (strokeCol && lw > 0) {
                            ctx.strokeStyle = strokeCol
                            ctx.lineWidth = lw
                            ctx.stroke()
                        }
                    }
                    function drawRoundRect(x, y, rw, rh, rad) {
                        var rr = Math.min(rad, rw * 0.5, rh * 0.5)
                        ctx.beginPath()
                        ctx.moveTo(x + rr, y)
                        ctx.lineTo(x + rw - rr, y)
                        ctx.quadraticCurveTo(x + rw, y, x + rw, y + rr)
                        ctx.lineTo(x + rw, y + rh - rr)
                        ctx.quadraticCurveTo(x + rw, y + rh, x + rw - rr, y + rh)
                        ctx.lineTo(x + rr, y + rh)
                        ctx.quadraticCurveTo(x, y + rh, x, y + rh - rr)
                        ctx.lineTo(x, y + rr)
                        ctx.quadraticCurveTo(x, y, x + rr, y)
                        ctx.closePath()
                    }

                    // 1. Double-ring outer arcade bumper + recessed enamel dial track
                    fillCircle(cx + 4 * s, cy + 8 * s, bumperR, wheelRoot.rgbaCss(theme.lineShadow, 0.85))
                    fillCircle(cx, cy, bumperR, wheelRoot.rgbaCss(theme.surfaceHover, 0.98))
                    strokeCircle(cx, cy, bumperR, wheelRoot.rgbaCss(theme.line, 1.0), 3.6 * s)
                    strokeCircle(cx, cy, bumperR - 3.6 * s, wheelRoot.rgbaCss(theme.ringWhite, 1.0), 2.0 * s)
                    fillCircle(cx, cy, dialR, wheelRoot.rgbaCss(theme.surface, 0.98))
                    strokeCircle(cx, cy, dialR, wheelRoot.rgbaCss(theme.surfaceDivider, 0.45), 1.4 * s)

                    // 2. Radial halftone DotField across the backing track (Dark & Light parity)
                    var dotRings = [110, 136, 162, 188, 214, 246]
                    var dotColBase = theme.isDark ? theme.ringWhite : theme.line
                    for (var ri = 0; ri < dotRings.length; ri++) {
                        var dr = dotRings[ri] * s * scale
                        var dCount = 24 + ri * 8
                        var dAlpha = Math.max(0.06, (theme.isDark ? 0.14 : 0.16) - ri * 0.015)
                        var phase = (ri % 2 === 1) ? (tau / (dCount * 2.0)) : 0.0
                        ctx.fillStyle = wheelRoot.rgbaCss(dotColBase, dAlpha)
                        for (var k = 0; k < dCount; k++) {
                            var da = phase + tau * (k / dCount)
                            ctx.beginPath()
                            ctx.arc(cx + Math.cos(da) * dr, cy + Math.sin(da) * dr, 1.45 * s * scale, 0, tau)
                            ctx.fill()
                        }
                    }

                    // 3. 48 radial micro-tick dial marks + 12 sector boundary diamonds
                    for (var ti = 0; ti < 48; ti++) {
                        var ta = -halfPi + tau * (ti / 48.0)
                        var isBoundary = (ti % 4 === 0)
                        if (isBoundary) {
                            var bx = cx + Math.cos(ta) * (ringR + 0.5 * s * scale)
                            var by = cy + Math.sin(ta) * (ringR + 0.5 * s * scale)
                            drawDiamond(bx, by, 3.5 * s * scale, wheelRoot.rgbaCss(theme.ringWhite, 0.95), wheelRoot.rgbaCss(theme.line, 0.7), 1.0 * s)
                        } else {
                            var r0 = ringR - 1.0 * s * scale
                            var r1 = bumperR - 6.8 * s * scale
                            ctx.beginPath()
                            ctx.moveTo(cx + Math.cos(ta) * r0, cy + Math.sin(ta) * r0)
                            ctx.lineTo(cx + Math.cos(ta) * r1, cy + Math.sin(ta) * r1)
                            ctx.strokeStyle = wheelRoot.rgbaCss(theme.surfaceDivider, 0.48)
                            ctx.lineWidth = 1.2 * s * scale
                            ctx.stroke()
                        }
                    }

                    // 4. 12 tactile double-outlined enamel theme wedges
                    for (var i = 0; i < count; i++) {
                        var preset = cat[i]
                        var isSel = (i === wheelRoot.selectedIndex && !wheelRoot.hubHovered)
                        var isApplied = (i === wheelRoot.appliedIndex)
                        var pop = Math.max(0.0, wheelRoot.slicePops[i] || 0.0)
                        var mid = -halfPi + anglePer * (i + 0.5)
                        var a0 = -halfPi + anglePer * i + gap * 0.5
                        var a1 = a0 + anglePer - gap
                        var off = wheelRoot.popOffset * pop * scale
                        var px = cx + Math.cos(mid) * off
                        var py = cy + Math.sin(mid) * off

                        // Hard offset shadow
                        var shY = (pop > 0.04 ? 5.5 : 3.0) * s
                        traceWedge(px + 2.0 * s, py + shY, i, inner, outer)
                        ctx.fillStyle = wheelRoot.rgbaCss(theme.lineShadow, 0.85)
                        ctx.fill()

                        // Wedge body gradient
                        traceWedge(px, py, i, inner, outer)
                        var topX = px + Math.cos(mid) * outer
                        var topY = py + Math.sin(mid) * outer
                        var botX = px + Math.cos(mid) * inner
                        var botY = py + Math.sin(mid) * inner
                        var grad = ctx.createLinearGradient(topX, topY, botX, botY)
                        if (isSel) {
                            var hiCol = theme.mixColor(preset.a, "#ffffff", 0.24)
                            grad.addColorStop(0.0, wheelRoot.rgbaCss(hiCol, 1.0))
                            grad.addColorStop(0.55, wheelRoot.rgbaCss(preset.a, 1.0))
                            grad.addColorStop(1.0, wheelRoot.rgbaCss(preset.b, 1.0))
                        } else {
                            var baseTop = theme.mixColor(theme.surfaceHover, preset.deep, 0.18)
                            grad.addColorStop(0.0, wheelRoot.rgbaCss(baseTop, 0.98))
                            grad.addColorStop(1.0, wheelRoot.rgbaCss(theme.surface, 0.98))
                        }
                        ctx.fillStyle = grad
                        ctx.fill()

                        // Clipped glossy highlight band on active slice / accent outer arc on inactive slice
                        if (isSel) {
                            ctx.save()
                            traceWedge(px, py, i, inner, outer)
                            ctx.clip()
                            var ba = a0 + (a1 - a0) * 0.18
                            var bb = a0 + (a1 - a0) * 0.44
                            ctx.beginPath()
                            ctx.moveTo(px + Math.cos(ba) * (inner + 3 * s), py + Math.sin(ba) * (inner + 3 * s))
                            ctx.lineTo(px + Math.cos(bb) * (outer - 3 * s), py + Math.sin(bb) * (outer - 3 * s))
                            ctx.lineTo(px + Math.cos(bb + 0.08) * (outer - 3 * s), py + Math.sin(bb + 0.08) * (outer - 3 * s))
                            ctx.lineTo(px + Math.cos(ba + 0.08) * (inner + 3 * s), py + Math.sin(ba + 0.08) * (inner + 3 * s))
                            ctx.closePath()
                            ctx.fillStyle = "rgba(255,255,255,0.28)"
                            ctx.fill()
                            ctx.restore()
                        } else {
                            // Crisp dual-color outer arc indicator for instant palette recognition
                            var midArc = (a0 + a1) * 0.5
                            ctx.beginPath()
                            ctx.arc(px, py, outer - 5.2 * s * scale, a0 + 0.035, midArc, false)
                            ctx.strokeStyle = wheelRoot.rgbaCss(preset.a, 0.85)
                            ctx.lineWidth = 3.6 * s * scale
                            ctx.stroke()

                            ctx.beginPath()
                            ctx.arc(px, py, outer - 5.2 * s * scale, midArc, a1 - 0.035, false)
                            ctx.strokeStyle = wheelRoot.rgbaCss(preset.b, 0.85)
                            ctx.lineWidth = 3.6 * s * scale
                            ctx.stroke()
                        }

                        // Double-ring enamel borders
                        traceWedge(px, py, i, inner, outer)
                        ctx.strokeStyle = wheelRoot.rgbaCss(theme.line, 1.0)
                        ctx.lineWidth = (isSel ? 3.0 : 2.0) * s
                        ctx.stroke()

                        traceWedge(px, py, i, inner + 2.4 * s, outer - 2.4 * s)
                        ctx.strokeStyle = isSel ? wheelRoot.rgbaCss(theme.ringWhite, 0.98) : wheelRoot.rgbaCss(theme.ringWhite, 0.30)
                        ctx.lineWidth = (isSel ? 1.8 : 1.0) * s
                        ctx.stroke()

                        // Dual-tone color-gem swatch badge (inner-mid bisector)
                        var gemR = (isSel ? 13.5 : 11.8) * s * scale
                        var gemDist = inner + (outer - inner) * 0.36
                        var gx = px + Math.cos(mid) * gemDist
                        var gy = py + Math.sin(mid) * gemDist

                        // Gem shadow
                        fillCircle(gx, gy + 2.0 * s * scale, gemR + 1.5 * s * scale, wheelRoot.rgbaCss(theme.lineShadow, 0.72))
                        // Split circle: top-left accent A, bottom-right accent B
                        ctx.save()
                        ctx.beginPath()
                        ctx.arc(gx, gy, gemR, 0, tau)
                        ctx.clip()
                        ctx.fillStyle = preset.a
                        ctx.fillRect(gx - gemR, gy - gemR, gemR * 2, gemR * 2)
                        ctx.beginPath()
                        ctx.moveTo(gx + gemR, gy - gemR)
                        ctx.lineTo(gx + gemR, gy + gemR)
                        ctx.lineTo(gx - gemR, gy + gemR)
                        ctx.closePath()
                        ctx.fillStyle = preset.b
                        ctx.fill()
                        // Tiny glossy corner glint
                        ctx.beginPath()
                        ctx.arc(gx - gemR * 0.35, gy - gemR * 0.35, gemR * 0.24, 0, tau)
                        ctx.fillStyle = "rgba(255,255,255,0.55)"
                        ctx.fill()
                        ctx.restore()

                        strokeCircle(gx, gy, gemR, wheelRoot.rgbaCss(theme.line, 0.95), 2.0 * s * scale)
                        strokeCircle(gx, gy, gemR - 1.5 * s * scale, isSel ? "#ffffff" : wheelRoot.rgbaCss(theme.ringWhite, 0.80), 1.3 * s * scale)

                        // Short label (outer-mid bisector, crisp anti-clipped)
                        var lblDist = inner + (outer - inner) * 0.72
                        var lx = px + Math.cos(mid) * lblDist
                        var ly = py + Math.sin(mid) * lblDist
                        var fontPx = Math.max(8, Math.round((isSel ? 11.0 : 9.8) * s * scale))
                        ctx.font = "800 " + fontPx + "px \"" + wheelRoot.uiFont + "\", sans-serif"
                        ctx.textAlign = "center"
                        ctx.textBaseline = "middle"

                        if (isSel) {
                            // Sticker outline halo for crisp legibility on bright active wedge
                            ctx.fillStyle = wheelRoot.rgbaCss(theme.line, 0.96)
                            var offsets = [[-1.3, 0], [1.3, 0], [0, -1.3], [0, 1.3], [0, 1.9]]
                            for (var oi = 0; oi < offsets.length; oi++) {
                                ctx.fillText(preset.shortName, lx + offsets[oi][0] * s, ly + offsets[oi][1] * s)
                            }
                            ctx.fillStyle = "#ffffff"
                            ctx.fillText(preset.shortName, lx, ly)
                        } else {
                            ctx.fillStyle = wheelRoot.rgbaCss(theme.ink, 0.92)
                            ctx.fillText(preset.shortName, lx, ly)
                        }

                        // Tiny diamond marker near outer rim if this is the originally active theme
                        if (isApplied) {
                            var mkDist = outer - 12.5 * s * scale
                            var mx = px + Math.cos(mid) * mkDist
                            var my = py + Math.sin(mid) * mkDist
                            drawDiamond(mx, my, 3.6 * s * scale, isSel ? "#ffffff" : preset.a, wheelRoot.rgbaCss(theme.line, 0.95), 1.2 * s)
                        }
                    }

                    // 5. Rotating compass reticle needle pointing at hovered sector
                    var activePreset = cat[wheelRoot.selectedIndex] || cat[0]
                    var na = wheelRoot.needleAngle
                    var perp = na + halfPi
                    var tipX = cx + Math.cos(na) * (hubR + 14 * s * scale)
                    var tipY = cy + Math.sin(na) * (hubR + 14 * s * scale)
                    var blX = cx + Math.cos(na) * (hubR - 2 * s * scale) + Math.cos(perp) * (9.5 * s * scale)
                    var blY = cy + Math.sin(na) * (hubR - 2 * s * scale) + Math.sin(perp) * (9.5 * s * scale)
                    var brX = cx + Math.cos(na) * (hubR - 2 * s * scale) - Math.cos(perp) * (9.5 * s * scale)
                    var brY = cy + Math.sin(na) * (hubR - 2 * s * scale) - Math.sin(perp) * (9.5 * s * scale)

                    ctx.beginPath()
                    ctx.moveTo(tipX, tipY)
                    ctx.lineTo(blX, blY)
                    ctx.lineTo(brX, brY)
                    ctx.closePath()
                    ctx.fillStyle = activePreset.a
                    ctx.fill()
                    ctx.strokeStyle = wheelRoot.rgbaCss(theme.line, 1.0)
                    ctx.lineWidth = 2.0 * s
                    ctx.stroke()

                    // 6. Center Double-Ring Enamel Medallion Hub (interactive Mode switcher!)
                    fillCircle(cx + 2.5 * s, cy + 5.5 * s, hubR, wheelRoot.rgbaCss(theme.lineShadow, 0.85))
                    fillCircle(cx, cy, hubR, wheelRoot.rgbaCss(theme.surface, 0.99))
                    strokeCircle(cx, cy, hubR, wheelRoot.rgbaCss(theme.line, 1.0), 3.2 * s)
                    strokeCircle(cx, cy, hubR - 3.6 * s, wheelRoot.hubHovered ? activePreset.a : wheelRoot.rgbaCss(theme.ringWhite, 1.0), 2.1 * s)

                    // Top of Hub: 3-dot palette swatch badge
                    var swW = 64 * s * scale
                    var swH = 24 * s * scale
                    var swX = cx - swW * 0.5
                    var swY = cy - 48 * s * scale
                    drawRoundRect(swX, swY + 2 * s, swW, swH, 12 * s * scale)
                    ctx.fillStyle = wheelRoot.rgbaCss(theme.lineShadow, 0.65)
                    ctx.fill()
                    drawRoundRect(swX, swY, swW, swH, 12 * s * scale)
                    ctx.fillStyle = wheelRoot.rgbaCss(theme.chipFill, 1.0)
                    ctx.fill()
                    ctx.strokeStyle = wheelRoot.rgbaCss(theme.ringWhite, 0.90)
                    ctx.lineWidth = 1.4 * s
                    ctx.stroke()

                    var swatchCols = [activePreset.a, activePreset.b, activePreset.deep]
                    for (var si = 0; si < 3; si++) {
                        var sx = cx + (si - 1) * (17.5 * s * scale)
                        var sy = swY + swH * 0.5
                        fillCircle(sx, sy, 6.2 * s * scale, swatchCols[si])
                        strokeCircle(sx, sy, 6.2 * s * scale, "#ffffff", 1.2 * s * scale)
                    }

                    // Hub Title (full preset name)
                    var titlePx = Math.max(10, Math.round(14.0 * s * scale))
                    ctx.font = "800 " + titlePx + "px \"" + wheelRoot.uiFont + "\", sans-serif"
                    ctx.textAlign = "center"
                    ctx.textBaseline = "middle"
                    ctx.fillStyle = wheelRoot.rgbaCss(theme.ink, 1.0)
                    ctx.fillText(activePreset.label, cx, cy - 4 * s * scale)

                    // Hub Subtitle (tagline)
                    var subPx = Math.max(8, Math.round(10.0 * s * scale))
                    ctx.font = "600 " + subPx + "px \"" + wheelRoot.uiFont + "\", sans-serif"
                    ctx.fillStyle = wheelRoot.rgbaCss(theme.inkSub, 0.95)
                    ctx.fillText(activePreset.tagline, cx, cy + 14 * s * scale)

                    // Bottom of Hub: Clickable Dark / Darker / Light Mode Pill
                    var mpW = 84 * s * scale
                    var mpH = 23 * s * scale
                    var mpX = cx - mpW * 0.5
                    var mpY = cy + 32 * s * scale
                    drawRoundRect(mpX, mpY + 2 * s, mpW, mpH, 9 * s * scale)
                    ctx.fillStyle = wheelRoot.rgbaCss(theme.lineShadow, 0.72)
                    ctx.fill()
                    drawRoundRect(mpX, mpY, mpW, mpH, 9 * s * scale)
                    ctx.fillStyle = wheelRoot.hubHovered
                        ? activePreset.a
                        : wheelRoot.rgbaCss(theme.chipFill, 1.0)
                    ctx.fill()
                    ctx.strokeStyle = wheelRoot.rgbaCss(theme.ringWhite, 0.95)
                    ctx.lineWidth = 1.4 * s
                    ctx.stroke()

                    var modeGlyph = theme.themeMode === "light" ? "\uE518"
                        : (theme.themeMode === "darker" ? "\uEB37" : "\uE51C")
                    var modeLbl = theme.themeMode === "light" ? "LIGHT"
                        : (theme.themeMode === "darker" ? "DARKER" : "DARK")
                    var mpIconPx = Math.max(10, Math.round(13.0 * s * scale))
                    ctx.font = "400 " + mpIconPx + "px \"" + wheelRoot.iconFont + "\""
                    ctx.fillStyle = wheelRoot.hubHovered
                        ? wheelRoot.rgbaCss(theme.onAccent, 1.0)
                        : activePreset.a
                    ctx.fillText(modeGlyph, cx - 23 * s * scale, mpY + mpH * 0.5 + 0.5 * s)

                    var mpFontPx = Math.max(8, Math.round(9.8 * s * scale))
                    ctx.font = "800 " + mpFontPx + "px \"" + wheelRoot.uiFont + "\", sans-serif"
                    ctx.fillStyle = wheelRoot.hubHovered
                        ? wheelRoot.rgbaCss(theme.onAccent, 1.0)
                        : wheelRoot.rgbaCss(theme.chipInk, 1.0)
                    ctx.fillText(modeLbl, cx + 8 * s * scale, mpY + mpH * 0.5 + 0.5 * s)
                }
            }

            MouseArea {
                anchors.fill: parent
                hoverEnabled: true
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                cursorShape: (wheelRoot.hubHovered || wheelRoot.selectedIndex >= 0) ? Qt.PointingHandCursor : Qt.ArrowCursor

                onPositionChanged: function(mouse) {
                    if (!wheelRoot.wheelOpen) return
                    var h = wheelRoot.hitSector(mouse.x, mouse.y)
                    if (h === -2) {
                        if (!wheelRoot.hubHovered) {
                            wheelRoot.hubHovered = true
                            wheelCanvas.requestPaint()
                        }
                    } else if (h >= 0) {
                        var changed = wheelRoot.hubHovered || (h !== wheelRoot.selectedIndex)
                        wheelRoot.hubHovered = false
                        if (changed) {
                            wheelRoot.previewIndex(h)
                        }
                    } else {
                        if (wheelRoot.hubHovered) {
                            wheelRoot.hubHovered = false
                            wheelCanvas.requestPaint()
                        }
                    }
                }

                onClicked: function(mouse) {
                    if (!wheelRoot.wheelOpen) return
                    if (mouse.button === Qt.RightButton) {
                        wheelRoot.cancelAndClose()
                        return
                    }
                    var h = wheelRoot.hitSector(mouse.x, mouse.y)
                    if (h === -2) {
                        wheelRoot.cycleModeLive()
                    } else if (h >= 0) {
                        wheelRoot.selectedIndex = h
                        wheelRoot.commitAndClose()
                    } else {
                        wheelRoot.cancelAndClose()
                    }
                }
            }
        }

        // Bottom Keycap Hint Bar (matches Wibu-Shell radial_wheel.rs)
        SekaiCard {
            anchors.horizontalCenter: parent.horizontalCenter
            theme: wheelRoot.theme
            width: hintRow.implicitWidth + Math.round(32 * uiScale)
            height: Math.round(38 * uiScale)
            cardRadius: 14 * uiScale
            shadowOffsetY: 3.5 * uiScale
            fillColor: theme.surface

            Row {
                id: hintRow
                anchors.centerIn: parent
                spacing: Math.round(8 * uiScale)

                Repeater {
                    model: [
                        { key: "Click",  desc: "apply" },
                        { key: "Center", desc: "mode"  },
                        { key: "← →",    desc: "move"  },
                        { key: "M",      desc: "dark/light" },
                        { key: "Esc",    desc: "cancel" }
                    ]
                    delegate: Row {
                        spacing: Math.round(5 * uiScale)
                        anchors.verticalCenter: parent.verticalCenter

                        Rectangle {
                            width: kcTxt.implicitWidth + 12 * uiScale
                            height: 20 * uiScale
                            radius: 6 * uiScale
                            color: theme.chipFill
                            border.color: theme.ringWhite
                            border.width: 1.2
                            anchors.verticalCenter: parent.verticalCenter

                            Text {
                                id: kcTxt
                                anchors.centerIn: parent
                                text: modelData.key
                                font.family: wheelRoot.uiFont
                                font.weight: Font.ExtraBold
                                font.pixelSize: Math.round(9.5 * uiScale)
                                color: theme.chipInk
                            }
                        }

                        Text {
                            text: modelData.desc
                            font.family: wheelRoot.uiFont
                            font.weight: Font.Medium
                            font.pixelSize: Math.round(10.5 * uiScale)
                            color: theme.inkSub
                            anchors.verticalCenter: parent.verticalCenter
                        }
                    }
                }
            }
        }
    }
}

import QtQuick
import QtQuick.Layouts
import QtQuick.Effects
import "components"

Item {
    id: root
    width: Screen.width
    height: Screen.height

    readonly property real s: Math.max(0.65, Math.min(1.35, height / 1080.0))
    readonly property int maxDots: 16

    // Load bundled Google Sans Flex so SDDM (uid sddm) always renders exact Wibu-Shell typography
    FontLoader {
        id: googleSansLoader
        source: "fonts/GoogleSansFlex.ttf"
    }
    readonly property string uiFont: googleSansLoader.status === FontLoader.Ready
        ? googleSansLoader.name
        : "Google Sans Flex"
    readonly property string iconFont: "Material Symbols Rounded"

    ThemeBridge {
        id: theme
    }

    // State
    property string activeMode: theme.lockStyle === "poster" ? "poster" : "gacha"
    property int userIndex: (typeof userModel !== "undefined" && userModel.lastIndex >= 0) ? userModel.lastIndex : 0
    property int sessionIndex: (typeof sessionModel !== "undefined" && sessionModel.lastIndex >= 0) ? sessionModel.lastIndex : 0
    property bool sessionMenuOpen: false
    property bool userMenuOpen: false
    property bool checking: false
    property bool loginDone: false
    property string errorMsg: ""
    property string confirmPowerKind: ""
    property bool capsOn: (typeof keyboard !== "undefined" && keyboard.capsLock !== undefined) ? keyboard.capsLock : false

    // Subtle mouse parallax (clamped, damped)
    property real targetParallaxX: 0.0
    property real targetParallaxY: 0.0
    property real parallaxX: 0.0
    property real parallaxY: 0.0
    Behavior on parallaxX { SmoothedAnimation { velocity: 45; duration: 360 } }
    Behavior on parallaxY { SmoothedAnimation { velocity: 45; duration: 360 } }

    // Clock strings updated every second
    property string clockHHMM: "00:00"
    property string clockDigits: "0000"
    property string dateLong: ""
    property string hostNameStr: (typeof sddm !== "undefined" && sddm.hostName) ? sddm.hostName : "heaven"

    // Entrance choreography properties (staggered spring settle)
    property real bgScale: 1.07
    property real sidebarEnter: 0.0
    property real clockEnter: 0.0
    property real controlsEnter: 0.0
    property real exitProgress: 0.0

    // Harmonic shake offset for wrong password
    property real shakeX: 0.0

    function updateClock() {
        var d = new Date()
        var h = d.getHours()
        var m = d.getMinutes()
        var dispH = theme.clock24h ? h : ((h % 12) === 0 ? 12 : (h % 12))
        var hs = (dispH < 10 ? "0" : "") + dispH
        var ms = (m < 10 ? "0" : "") + m
        clockHHMM = hs + ":" + ms
        clockDigits = hs + ms
        var days = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"]
        var months = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]
        dateLong = days[d.getDay()] + ", " + months[d.getMonth()] + " " + d.getDate()
    }

    function currentUserLogin() {
        if (userHelper.currentItem && userHelper.currentItem.uLogin !== "")
            return userHelper.currentItem.uLogin
        if (typeof userModel !== "undefined" && userModel.lastUser)
            return userModel.lastUser
        if (theme.syncedUsername !== "")
            return theme.syncedUsername
        return "luxion"
    }

    function currentUserDisplay() {
        if (userHelper.currentItem && userHelper.currentItem.uName !== "")
            return userHelper.currentItem.uName
        return currentUserLogin()
    }

    function currentSessionName() {
        if (sessionHelper.currentItem && sessionHelper.currentItem.sName !== "")
            return sessionHelper.currentItem.sName
        return "Niri"
    }

    function resolvedWallpaper() {
        if (theme.wallpaperUrl && theme.wallpaperUrl !== "")
            return theme.wallpaperUrl
        if (typeof config !== "undefined" && config.FallbackWallpaper)
            return Qt.resolvedUrl(config.FallbackWallpaper)
        return Qt.resolvedUrl("fallback-bg.png")
    }

    function resolvedAvatar() {
        if (theme.avatarUrl && theme.avatarUrl !== "")
            return theme.avatarUrl
        if (userHelper.currentItem && userHelper.currentItem.uIcon && userHelper.currentItem.uIcon !== "")
            return userHelper.currentItem.uIcon
        if (typeof config !== "undefined" && config.FallbackAvatar)
            return Qt.resolvedUrl(config.FallbackAvatar)
        return Qt.resolvedUrl("fallback-avatar.jpg")
    }

    function submitLogin() {
        if (checking || loginDone) return
        if (passInput.text.length === 0) {
            errorMsg = "Enter your password"
            shakeAnim.restart()
            passInput.forceActiveFocus()
            return
        }
        errorMsg = ""
        checking = true
        if (typeof sddm !== "undefined") {
            sddm.login(currentUserLogin(), passInput.text, root.sessionIndex)
        }
    }

    function triggerPower(kind) {
        if (kind === "sleep") {
            confirmPowerKind = ""
            bootIris.startPowerOut("Entering sleep…", function() {
                if (typeof sddm !== "undefined" && sddm.canSuspend) sddm.suspend()
            })
            return
        }
        if (confirmPowerKind === kind) {
            confirmPowerKind = ""
            confirmResetTimer.stop()
            var lbl = (kind === "reboot") ? "Restarting…" : "Shutting down…"
            bootIris.startPowerOut(lbl, function() {
                if (typeof sddm !== "undefined") {
                    if (kind === "reboot" && sddm.canReboot) sddm.reboot()
                    else if (kind === "poweroff" && sddm.canPowerOff) sddm.powerOff()
                }
            })
        } else {
            confirmPowerKind = kind
            confirmResetTimer.restart()
        }
    }

    // Hidden model helpers (safe in both real SDDM and --test-mode)
    ListView {
        id: sessionHelper
        model: typeof sessionModel !== "undefined" ? sessionModel : null
        currentIndex: root.sessionIndex
        opacity: 0; width: 1; height: 1; z: -100
        delegate: Item { property string sName: model.name || "" }
    }

    ListView {
        id: userHelper
        model: typeof userModel !== "undefined" ? userModel : null
        currentIndex: root.userIndex
        opacity: 0; width: 1; height: 1; z: -100
        delegate: Item {
            property string uName: model.realName || model.name || ""
            property string uLogin: model.name || ""
            property string uIcon: model.icon || ""
        }
    }

    Timer {
        interval: 1000
        running: true
        repeat: true
        onTriggered: root.updateClock()
    }

    Timer {
        id: confirmResetTimer
        interval: 4000
        repeat: false
        onTriggered: root.confirmPowerKind = ""
    }

    // SDDM backend signals
    Connections {
        target: typeof sddm !== "undefined" ? sddm : null
        function onLoginFailed() {
            root.checking = false
            root.errorMsg = "Incorrect password"
            passInput.text = ""
            shakeAnim.restart()
            passInput.forceActiveFocus()
        }
        function onLoginSucceeded() {
            root.checking = false
            root.loginDone = true
            root.errorMsg = ""
            loginExitAnim.start()
        }
    }

    Connections {
        target: typeof keyboard !== "undefined" ? keyboard : null
        function onCapsLockChanged() {
            root.capsOn = keyboard.capsLock
        }
    }

    // Damped harmonic horizontal shake matching wibu-lock
    SequentialAnimation {
        id: shakeAnim
        NumberAnimation { target: root; property: "shakeX"; to: -15 * s; duration: 48; easing.type: Easing.OutQuad }
        NumberAnimation { target: root; property: "shakeX"; to:  13 * s; duration: 64; easing.type: Easing.InOutQuad }
        NumberAnimation { target: root; property: "shakeX"; to:  -9 * s; duration: 60; easing.type: Easing.InOutQuad }
        NumberAnimation { target: root; property: "shakeX"; to:   6 * s; duration: 56; easing.type: Easing.InOutQuad }
        NumberAnimation { target: root; property: "shakeX"; to:  -3 * s; duration: 50; easing.type: Easing.InOutQuad }
        NumberAnimation { target: root; property: "shakeX"; to:   0;     duration: 48; easing.type: Easing.OutQuad }
    }

    // Boot-in choreographed entrance
    ParallelAnimation {
        id: bootEntranceAnim
        NumberAnimation {
            target: root; property: "bgScale"
            from: 1.07; to: 1.0; duration: 860; easing.type: Easing.OutCubic
        }
        SequentialAnimation {
            PauseAnimation { duration: 160 }
            NumberAnimation {
                target: root; property: "sidebarEnter"
                from: 0.0; to: 1.0; duration: 460; easing.type: Easing.OutBack; easing.overshoot: 1.05
            }
        }
        SequentialAnimation {
            PauseAnimation { duration: 230 }
            NumberAnimation {
                target: root; property: "clockEnter"
                from: 0.0; to: 1.0; duration: 480; easing.type: Easing.OutCubic
            }
        }
        SequentialAnimation {
            PauseAnimation { duration: 300 }
            NumberAnimation {
                target: root; property: "controlsEnter"
                from: 0.0; to: 1.0; duration: 460; easing.type: Easing.OutBack; easing.overshoot: 1.08
            }
        }
    }

    // Login-succeeded seamless handoff into Niri + skwd-walld (cards exit, wallpaper stays full-bleed!)
    NumberAnimation {
        id: loginExitAnim
        target: root
        property: "exitProgress"
        from: 0.0
        to: 1.0
        duration: 240
        easing.type: Easing.InCubic
    }

    Component.onCompleted: {
        updateClock()
        bootIris.startBootReveal()
        bootEntranceAnim.start()
        passInput.forceActiveFocus()
    }

    // 1. Solid dark-enamel base (identical to Plymouth `#11141b`)
    Rectangle {
        anchors.fill: parent
        color: theme.bg
        z: -1000
    }

    // 2. Synced Wallpaper backdrop with smooth settle + gentle parallax
    Item {
        anchors.fill: parent
        clip: true
        z: -500

        Image {
            id: bgImage
            width: parent.width + 24 * s
            height: parent.height + 24 * s
            x: -12 * s - root.parallaxX * 0.8
            y: -12 * s - root.parallaxY * 0.8
            source: root.resolvedWallpaper()
            fillMode: Image.PreserveAspectCrop
            smooth: true
            scale: root.bgScale
            transformOrigin: Item.Center

            onStatusChanged: {
                if (status === Image.Error && source !== Qt.resolvedUrl("fallback-bg.png")) {
                    source = Qt.resolvedUrl("fallback-bg.png")
                }
            }
        }
    }

    // 3. Atmosphere scrim + drifting motes + pulsing 4-point Sekai sparkles
    AtmosphereCanvas {
        anchors.fill: parent
        theme: theme
        parallaxX: root.parallaxX
        parallaxY: root.parallaxY
        active: !root.loginDone
        opacity: 1.0 - root.exitProgress * 0.75
        z: -100
    }

    // 4. Click-anywhere focus keeper + subtle pointer parallax tracker
    MouseArea {
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.ArrowCursor
        z: 0
        onPositionChanged: function(mouse) {
            var nx = (mouse.x / Math.max(1, root.width)) - 0.5
            var ny = (mouse.y / Math.max(1, root.height)) - 0.5
            root.parallaxX = nx * 16.0 * s
            root.parallaxY = ny * 12.0 * s
        }
        onClicked: {
            root.sessionMenuOpen = false
            root.userMenuOpen = false
            passInput.forceActiveFocus()
        }
    }

    // Hidden real password input (keyboard-first, instant capture on boot!)
    TextInput {
        id: passInput
        width: 1
        height: 1
        opacity: 0
        echoMode: TextInput.Password
        maximumLength: 128
        focus: true
        onTextChanged: {
            if (text.length > 0 && root.errorMsg !== "") {
                root.errorMsg = ""
            }
        }
        Keys.onReturnPressed: root.submitLogin()
        Keys.onEnterPressed: root.submitLogin()
        Keys.onEscapePressed: {
            text = ""
            root.errorMsg = ""
            root.sessionMenuOpen = false
            root.userMenuOpen = false
        }
        Keys.onPressed: function(event) {
            if (event.key === Qt.Key_T && (event.modifiers & Qt.AltModifier)) {
                root.sessionMenuOpen = false
                root.userMenuOpen = false
                themeWheel.open()
                event.accepted = true
            }
        }
    }

    // =========================================================================
    // 5. FOREGROUND UI LAYER (Gacha & Poster dual mode with full parity!)
    // =========================================================================
    Item {
        id: fgLayer
        anchors.fill: parent
        anchors.leftMargin: Math.round(56 * s)
        anchors.rightMargin: Math.round(56 * s)
        anchors.topMargin: Math.round(38 * s)
        anchors.bottomMargin: Math.round(40 * s)
        opacity: 1.0 - root.exitProgress
        z: 10

        // --- TOP-RIGHT STATUS & MODE PILLS ---
        Row {
            id: topRightRow
            anchors.top: parent.top
            anchors.right: parent.right
            spacing: 10 * s
            opacity: root.clockEnter
            transform: Translate { y: (1.0 - root.clockEnter) * -18 * s - root.exitProgress * 22 * s }

            // CapsLock warning pill
            SekaiCard {
                visible: root.capsOn
                theme: theme
                width: capsRow.implicitWidth + 28 * s
                height: 40 * s
                cardRadius: 14 * s
                shadowOffsetY: 3.5 * s
                fillColor: theme.coral
                bodyOpacity: 0.96

                Row {
                    id: capsRow
                    anchors.centerIn: parent
                    spacing: 6 * s
                    Text {
                        text: "\uE002"
                        font.family: root.iconFont
                        font.pixelSize: Math.round(16 * s)
                        color: theme.onAccent
                        anchors.verticalCenter: parent.verticalCenter
                    }
                    Text {
                        text: "Caps Lock"
                        font.family: root.uiFont
                        font.weight: Font.ExtraBold
                        font.pixelSize: Math.round(12.5 * s)
                        color: theme.onAccent
                        anchors.verticalCenter: parent.verticalCenter
                    }
                }
            }

            // Gacha / Poster live layout switcher pill
            SekaiCard {
                theme: theme
                width: modeToggleRow.implicitWidth + 28 * s
                height: 40 * s
                cardRadius: 14 * s
                shadowOffsetY: 3.5 * s
                fillColor: modeMouse.containsMouse ? theme.mixColor(theme.chipFill, theme.ringWhite, 0.14) : theme.chipFill

                Row {
                    id: modeToggleRow
                    anchors.centerIn: parent
                    spacing: 7 * s
                    Text {
                        text: root.activeMode === "gacha" ? "\uE8F0" : "\uE935"
                        font.family: root.iconFont
                        font.pixelSize: Math.round(16 * s)
                        color: theme.accentMint
                        anchors.verticalCenter: parent.verticalCenter
                    }
                    Text {
                        text: root.activeMode === "gacha" ? "Gacha" : "Poster"
                        font.family: root.uiFont
                        font.weight: Font.ExtraBold
                        font.pixelSize: Math.round(12.5 * s)
                        color: theme.chipInk
                        anchors.verticalCenter: parent.verticalCenter
                    }
                }

                MouseArea {
                    id: modeMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: {
                        root.activeMode = (root.activeMode === "gacha") ? "poster" : "gacha"
                        passInput.forceActiveFocus()
                    }
                }
            }

            // Dark / Darker / Light live mode switcher pill
            SekaiCard {
                theme: theme
                width: themeModeRow.implicitWidth + 26 * s
                height: 40 * s
                cardRadius: 14 * s
                shadowOffsetY: 3.5 * s
                fillColor: tmMouse.containsMouse ? theme.mixColor(theme.chipFill, theme.ringWhite, 0.14) : theme.chipFill

                Row {
                    id: themeModeRow
                    anchors.centerIn: parent
                    spacing: 6 * s
                    Text {
                        text: theme.themeMode === "light" ? "\uE518" : (theme.themeMode === "darker" ? "\uEB37" : "\uE51C")
                        font.family: root.iconFont
                        font.pixelSize: Math.round(16 * s)
                        color: theme.accentMint
                        anchors.verticalCenter: parent.verticalCenter
                    }
                    Text {
                        text: theme.themeMode === "light" ? "Light" : (theme.themeMode === "darker" ? "Darker" : "Dark")
                        font.family: root.uiFont
                        font.weight: Font.ExtraBold
                        font.pixelSize: Math.round(12 * s)
                        color: theme.chipInk
                        anchors.verticalCenter: parent.verticalCenter
                    }
                }

                MouseArea {
                    id: tmMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: {
                        theme.cycleMode()
                        passInput.forceActiveFocus()
                    }
                }
            }

            // Clickable Theme Quick-Wheel Trigger Pill (opens 12-preset SekaiPop Radial Wheel!)
            SekaiCard {
                theme: theme
                width: hostRow.implicitWidth + 28 * s
                height: 40 * s
                cardRadius: 14 * s
                shadowOffsetY: 3.5 * s
                fillColor: presetMouse.containsMouse ? theme.mixColor(theme.chipFill, theme.ringWhite, 0.14) : theme.chipFill

                Row {
                    id: hostRow
                    anchors.centerIn: parent
                    spacing: 7 * s
                    Rectangle {
                        width: 9 * s
                        height: 9 * s
                        rotation: 45
                        color: theme.accentMint
                        border.color: theme.line
                        border.width: 1.2
                        anchors.verticalCenter: parent.verticalCenter
                    }
                    Text {
                        text: root.hostNameStr + " · " + theme.themePreset
                        font.family: root.uiFont
                        font.weight: Font.ExtraBold
                        font.pixelSize: Math.round(12.5 * s)
                        color: theme.chipInk
                        anchors.verticalCenter: parent.verticalCenter
                    }
                    Text {
                        text: "\uE40A"
                        font.family: root.iconFont
                        font.pixelSize: Math.round(15 * s)
                        color: theme.accentMint
                        anchors.verticalCenter: parent.verticalCenter
                    }
                }

                MouseArea {
                    id: presetMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: {
                        root.sessionMenuOpen = false
                        root.userMenuOpen = false
                        themeWheel.open()
                    }
                }
            }
        }

        // --- DATE STAMP PILL (top-left in Poster mode, above clock in Gacha mode) ---
        SekaiCard {
            id: posterDatePill
            visible: root.activeMode === "poster"
            anchors.top: parent.top
            anchors.left: parent.left
            theme: theme
            width: posterDateRow.implicitWidth + 32 * s
            height: 42 * s
            cardRadius: 15 * s
            shadowOffsetY: 3.5 * s
            fillColor: theme.chipFill
            opacity: root.clockEnter
            transform: Translate { y: (1.0 - root.clockEnter) * -18 * s - root.exitProgress * 22 * s }

            Row {
                id: posterDateRow
                anchors.centerIn: parent
                spacing: 8 * s
                Rectangle {
                    width: 9 * s; height: 9 * s; rotation: 45
                    color: theme.accentMint; border.color: theme.line; border.width: 1.4
                    anchors.verticalCenter: parent.verticalCenter
                }
                Text {
                    text: root.dateLong
                    font.family: root.uiFont
                    font.weight: Font.ExtraBold
                    font.pixelSize: Math.round(14 * s)
                    color: theme.chipInk
                    anchors.verticalCenter: parent.verticalCenter
                }
            }
        }

        // =====================================================================
        // GACHA LAYOUT: Left 3-Layer Enamel Sidebar + Hero Outlined Clock
        // =====================================================================
        Item {
            id: gachaTopArea
            visible: root.activeMode === "gacha"
            anchors.top: parent.top
            anchors.left: parent.left
            anchors.right: parent.right
            height: Math.round(460 * s)

            // Left Dark Enamel User / Session / Power Sidebar
            SekaiCard {
                id: sidebarCard
                theme: theme
                width: Math.round(332 * s)
                height: sidebarCol.implicitHeight + Math.round(32 * s)
                y: Math.round(58 * s)
                cardRadius: 24 * s
                shadowOffsetY: 6 * s
                opacity: Math.min(1.0, Math.max(0.0, root.sidebarEnter))
                transform: Translate {
                    x: (1.0 - root.sidebarEnter) * -42 * s - root.exitProgress * 46 * s
                }

                Column {
                    id: sidebarCol
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: Math.round(16 * s)
                    spacing: Math.round(12 * s)

                    // Hero SekaiPlate User Tab (balanced edge-to-edge: Avatar Left · Identity Center · Diamond Crest Right!)
                    SekaiPlate {
                        width: parent.width
                        height: Math.round(96 * s)
                        theme: theme
                        plateRadius: 18 * s
                        shadowOffsetY: 4 * s

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 14 * s
                            anchors.rightMargin: 14 * s
                            spacing: 12 * s

                            // Left: Double-ringed circular Avatar badge
                            Item {
                                width: Math.round(58 * s)
                                height: Math.round(58 * s)
                                Layout.alignment: Qt.AlignVCenter

                                Rectangle {
                                    x: 0; y: 2.5 * s
                                    width: parent.width; height: parent.height
                                    radius: width / 2
                                    color: theme.lineShadow
                                }

                                Rectangle {
                                    anchors.fill: parent
                                    radius: width / 2
                                    color: theme.line
                                    border.color: theme.line
                                    border.width: 1.5

                                    Rectangle {
                                        anchors.fill: parent
                                        anchors.margins: 2 * s
                                        radius: width / 2
                                        color: theme.chipFill
                                        border.color: theme.ringWhite
                                        border.width: 2.2

                                        Image {
                                            id: avatarImg
                                            anchors.fill: parent
                                            anchors.margins: 2.2 * s
                                            source: root.resolvedAvatar()
                                            fillMode: Image.PreserveAspectCrop
                                            visible: false
                                            onStatusChanged: {
                                                if (status === Image.Error && source !== Qt.resolvedUrl("fallback-avatar.jpg")) {
                                                    source = Qt.resolvedUrl("fallback-avatar.jpg")
                                                }
                                            }
                                        }

                                        Item {
                                            id: avatarMask
                                            anchors.fill: avatarImg
                                            layer.enabled: true
                                            visible: false
                                            Rectangle {
                                                anchors.fill: parent
                                                radius: width / 2
                                                color: "black"
                                            }
                                        }

                                        MultiEffect {
                                            anchors.fill: avatarImg
                                            source: avatarImg
                                            maskEnabled: true
                                            maskSource: avatarMask
                                            visible: avatarImg.status === Image.Ready
                                        }

                                        Text {
                                            anchors.centerIn: parent
                                            visible: avatarImg.status !== Image.Ready
                                            text: "\uE7FD"
                                            font.family: root.iconFont
                                            font.pixelSize: Math.round(28 * s)
                                            color: theme.accentMint
                                        }
                                    }
                                }
                            }

                            // Center: Username + Status/Preset pills (fills width cleanly, zero left void!)
                            ColumnLayout {
                                Layout.fillWidth: true
                                Layout.alignment: Qt.AlignVCenter
                                spacing: 5 * s

                                Text {
                                    Layout.fillWidth: true
                                    text: root.currentUserDisplay()
                                    font.family: root.uiFont
                                    font.weight: Font.ExtraBold
                                    font.pixelSize: Math.round(22 * s)
                                    color: theme.onAccent
                                    elide: Text.ElideRight
                                }

                                Row {
                                    spacing: 6 * s

                                    Rectangle {
                                        width: statusRow.implicitWidth + 16 * s
                                        height: 22 * s
                                        radius: 10 * s
                                        color: theme.chipFill
                                        border.color: theme.ringWhite
                                        border.width: 1.2

                                        Row {
                                            id: statusRow
                                            anchors.centerIn: parent
                                            spacing: 5 * s
                                            Rectangle {
                                                width: 7 * s; height: 7 * s; rotation: 45
                                                color: root.checking ? theme.yellow : theme.accentMint
                                                border.color: theme.line; border.width: 1
                                                anchors.verticalCenter: parent.verticalCenter
                                            }
                                            Text {
                                                text: root.checking ? "SIGNING IN" : "READY"
                                                font.family: root.uiFont
                                                font.weight: Font.ExtraBold
                                                font.pixelSize: Math.round(9.5 * s)
                                                color: theme.chipInk
                                                anchors.verticalCenter: parent.verticalCenter
                                            }
                                        }
                                    }

                                    Rectangle {
                                        width: presetTagTxt.implicitWidth + 14 * s
                                        height: 22 * s
                                        radius: 9 * s
                                        color: theme.withAlpha(theme.ringWhite, 0.24)
                                        border.color: theme.withAlpha(theme.onAccent, 0.45)
                                        border.width: 1.0

                                        Text {
                                            id: presetTagTxt
                                            anchors.centerIn: parent
                                            text: theme.themePreset.toUpperCase()
                                            font.family: root.uiFont
                                            font.weight: Font.ExtraBold
                                            font.pixelSize: Math.round(9.5 * s)
                                            color: theme.onAccent
                                        }
                                    }
                                }
                            }

                            // Right: SekaiPop Diamond Crest Stamp
                            Item {
                                width: Math.round(34 * s)
                                height: Math.round(34 * s)
                                Layout.alignment: Qt.AlignVCenter

                                Rectangle {
                                    x: 0; y: 2 * s
                                    width: parent.width; height: parent.height
                                    radius: 11 * s
                                    color: theme.lineShadow
                                }

                                Rectangle {
                                    anchors.fill: parent
                                    radius: 11 * s
                                    color: theme.chipFill
                                    border.color: theme.ringWhite
                                    border.width: 1.6

                                    Rectangle {
                                        anchors.centerIn: parent
                                        width: 13 * s
                                        height: 13 * s
                                        rotation: 45
                                        radius: 2 * s
                                        color: theme.accentMint
                                        border.color: theme.line
                                        border.width: 1.4
                                    }
                                }
                            }
                        }
                    }

                    // Dotted rule
                    Canvas {
                        width: parent.width
                        height: 6 * s
                        onPaint: {
                            var ctx = getContext("2d")
                            ctx.clearRect(0, 0, width, height)
                            ctx.fillStyle = theme.withAlpha(theme.surfaceDivider, 0.55).toString()
                            for (var x = 4; x < width - 4; x += 9) {
                                ctx.beginPath()
                                ctx.arc(x, height * 0.5, 1.7, 0, Math.PI * 2)
                                ctx.fill()
                            }
                        }
                    }

                    // Session Selector Tile
                    Rectangle {
                        width: parent.width
                        height: Math.round(48 * s)
                        radius: 14 * s
                        color: sessMouse.containsMouse ? theme.surfaceHover : theme.surfaceTile
                        border.color: root.sessionMenuOpen ? theme.accentMint : theme.surfaceDivider
                        border.width: root.sessionMenuOpen ? 1.8 : 1.2

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 12 * s
                            anchors.rightMargin: 12 * s
                            spacing: 10 * s

                            Rectangle {
                                width: 30 * s; height: 30 * s; radius: 10 * s
                                color: theme.chipFill
                                border.color: theme.ringWhite; border.width: 1.2
                                Text {
                                    anchors.centerIn: parent
                                    text: "\uE30A"
                                    font.family: root.iconFont
                                    font.pixelSize: Math.round(17 * s)
                                    color: theme.accentMint
                                }
                            }

                            Column {
                                Layout.fillWidth: true
                                spacing: 1
                                Text {
                                    text: root.currentSessionName()
                                    font.family: root.uiFont
                                    font.weight: Font.ExtraBold
                                    font.pixelSize: Math.round(13.5 * s)
                                    color: theme.ink
                                }
                                Text {
                                    text: "Wayland session"
                                    font.family: root.uiFont
                                    font.weight: Font.Medium
                                    font.pixelSize: Math.round(10.5 * s)
                                    color: theme.inkSub
                                }
                            }

                            Text {
                                text: root.sessionMenuOpen ? "\uE5CE" : "\uE5CF"
                                font.family: root.iconFont
                                font.pixelSize: Math.round(20 * s)
                                color: theme.inkSub
                            }
                        }

                        MouseArea {
                            id: sessMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: {
                                root.sessionMenuOpen = !root.sessionMenuOpen
                                root.userMenuOpen = false
                                passInput.forceActiveFocus()
                            }
                        }
                    }

                    // Smooth expanding Session Picker List
                    Item {
                        width: parent.width
                        height: root.sessionMenuOpen ? sessListCol.implicitHeight : 0
                        clip: true
                        Behavior on height { NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }

                        Column {
                            id: sessListCol
                            width: parent.width
                            spacing: 5 * s

                            Repeater {
                                model: typeof sessionModel !== "undefined" ? sessionModel : null
                                delegate: Rectangle {
                                    width: sessListCol.width
                                    height: Math.round(36 * s)
                                    radius: 10 * s
                                    readonly property bool isSel: index === root.sessionIndex
                                    color: isSel ? theme.accentMint : (sItemMouse.containsMouse ? theme.surfaceHover : theme.chipFill)
                                    border.color: isSel ? theme.ringWhite : theme.surfaceDivider
                                    border.width: isSel ? 1.5 : 1.0

                                    Row {
                                        anchors.verticalCenter: parent.verticalCenter
                                        anchors.left: parent.left
                                        anchors.leftMargin: 12 * s
                                        spacing: 8 * s
                                        Rectangle {
                                            width: 7 * s; height: 7 * s; rotation: 45
                                            color: isSel ? theme.onAccent : theme.accentCyan
                                            anchors.verticalCenter: parent.verticalCenter
                                        }
                                        Text {
                                            text: model.name || "Session"
                                            font.family: root.uiFont
                                            font.weight: Font.Bold
                                            font.pixelSize: Math.round(12.5 * s)
                                            color: isSel ? theme.onAccent : theme.chipInk
                                            anchors.verticalCenter: parent.verticalCenter
                                        }
                                    }

                                    MouseArea {
                                        id: sItemMouse
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        cursorShape: Qt.PointingHandCursor
                                        onClicked: {
                                            root.sessionIndex = index
                                            root.sessionMenuOpen = false
                                            passInput.forceActiveFocus()
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // User Switcher (only shown if > 1 user account exists)
                    Rectangle {
                        visible: typeof userModel !== "undefined" && userModel.rowCount() > 1
                        width: parent.width
                        height: Math.round(40 * s)
                        radius: 12 * s
                        color: uSwMouse.containsMouse ? theme.surfaceHover : theme.surfaceTile
                        border.color: theme.surfaceDivider
                        border.width: 1.2

                        Row {
                            anchors.centerIn: parent
                            spacing: 7 * s
                            Text {
                                text: "\uE7FB"
                                font.family: root.iconFont
                                font.pixelSize: Math.round(17 * s)
                                color: theme.accentCyan
                                anchors.verticalCenter: parent.verticalCenter
                            }
                            Text {
                                text: "Switch account"
                                font.family: root.uiFont
                                font.weight: Font.Bold
                                font.pixelSize: Math.round(12.5 * s)
                                color: theme.ink
                                anchors.verticalCenter: parent.verticalCenter
                            }
                        }

                        MouseArea {
                            id: uSwMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: {
                                if (typeof userModel !== "undefined" && userModel.rowCount() > 0) {
                                    root.userIndex = (root.userIndex + 1) % userModel.rowCount()
                                }
                                passInput.forceActiveFocus()
                            }
                        }
                    }

                    // Dotted rule
                    Canvas {
                        width: parent.width
                        height: 6 * s
                        onPaint: {
                            var ctx = getContext("2d")
                            ctx.clearRect(0, 0, width, height)
                            ctx.fillStyle = theme.withAlpha(theme.surfaceDivider, 0.55).toString()
                            for (var x = 4; x < width - 4; x += 9) {
                                ctx.beginPath()
                                ctx.arc(x, height * 0.5, 1.7, 0, Math.PI * 2)
                                ctx.fill()
                            }
                        }
                    }

                    // 3-Button Power Deck (Sleep / Reboot / Power with 2-step Confirm safety!)
                    Row {
                        width: parent.width
                        spacing: Math.round(8 * s)

                        Repeater {
                            model: [
                                { kind: "sleep",    glyph: "\uEF44", label: "Sleep",  armed: "Sleep",   accent: "cyan" },
                                { kind: "reboot",   glyph: "\uF053", label: "Reboot", armed: "Confirm", accent: "yellow" },
                                { kind: "poweroff", glyph: "\uE8AC", label: "Power",  armed: "Confirm", accent: "coral" }
                            ]

                            delegate: Item {
                                width: Math.floor((sidebarCol.width - 16 * s) / 3)
                                height: Math.round(44 * s)
                                readonly property bool isArmed: root.confirmPowerKind === modelData.kind
                                readonly property color toneCol: modelData.accent === "coral" ? theme.coral
                                    : (modelData.accent === "yellow" ? theme.yellow : theme.accentCyan)

                                Rectangle {
                                    x: 0; y: 2.5 * s
                                    width: parent.width; height: parent.height
                                    radius: 13 * s
                                    color: theme.lineShadow
                                }

                                Rectangle {
                                    anchors.fill: parent
                                    radius: 13 * s
                                    color: theme.line
                                    border.color: theme.line
                                    border.width: 1.4

                                    Rectangle {
                                        anchors.fill: parent
                                        anchors.margins: 1.6 * s
                                        radius: 11.5 * s
                                        color: isArmed ? toneCol : (pBtnMouse.containsMouse ? theme.mixColor(theme.chipFill, theme.ringWhite, 0.14) : theme.chipFill)
                                        border.color: isArmed ? theme.ringWhite : theme.withAlpha(theme.ringWhite, 0.72)
                                        border.width: 1.4

                                        Row {
                                            anchors.centerIn: parent
                                            spacing: 4 * s
                                            Text {
                                                text: modelData.glyph
                                                font.family: root.iconFont
                                                font.pixelSize: Math.round(16 * s)
                                                color: isArmed ? theme.onAccent : toneCol
                                                anchors.verticalCenter: parent.verticalCenter
                                            }
                                            Text {
                                                text: isArmed ? modelData.armed : modelData.label
                                                font.family: root.uiFont
                                                font.weight: Font.ExtraBold
                                                font.pixelSize: Math.round(11.5 * s)
                                                color: isArmed ? theme.onAccent : theme.chipInk
                                                anchors.verticalCenter: parent.verticalCenter
                                            }
                                        }
                                    }
                                }

                                MouseArea {
                                    id: pBtnMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: root.triggerPower(modelData.kind)
                                }
                            }
                        }
                    }
                }
            }

            // Right of Sidebar: Date Stamp + Giant 4-Layer Chunky Outlined Sticker Clock
            Column {
                anchors.left: sidebarCard.right
                anchors.leftMargin: Math.round(44 * s)
                anchors.top: parent.top
                anchors.topMargin: Math.round(10 * s)
                spacing: Math.round(4 * s)
                opacity: root.clockEnter
                transform: Translate {
                    y: (1.0 - root.clockEnter) * -24 * s - root.exitProgress * 28 * s
                }

                SekaiCard {
                    theme: theme
                    width: gachaDateRow.implicitWidth + 32 * s
                    height: 40 * s
                    cardRadius: 14 * s
                    shadowOffsetY: 3.5 * s
                    fillColor: theme.chipFill

                    Row {
                        id: gachaDateRow
                        anchors.centerIn: parent
                        spacing: 8 * s
                        Rectangle {
                            width: 9 * s; height: 9 * s; rotation: 45
                            color: theme.accentMint
                            border.color: theme.line
                            border.width: 1.4
                            anchors.verticalCenter: parent.verticalCenter
                        }
                        Text {
                            text: root.dateLong
                            font.family: root.uiFont
                            font.weight: Font.ExtraBold
                            font.pixelSize: Math.round(14 * s)
                            color: theme.chipInk
                            anchors.verticalCenter: parent.verticalCenter
                        }
                    }
                }

                StickerClock {
                    theme: theme
                    clockText: root.clockHHMM
                    fontFamily: root.uiFont
                    fontPixelSize: Math.round(152 * s)
                }
            }
        }

        // =====================================================================
        // POSTER LAYOUT: Keycap Clock + Triptych Strips + Live Month Calendar
        // =====================================================================
        PosterCenter {
            visible: root.activeMode === "poster"
            anchors.centerIn: parent
            anchors.verticalCenterOffset: -14 * s
            theme: theme
            clockDigits: root.clockDigits
            wallpaperSource: bgImage.source
            userName: root.currentUserDisplay()
            avatarSource: root.resolvedAvatar()
            fontFamily: root.uiFont
            uiScale: root.s
            opacity: root.clockEnter
            transform: Translate {
                y: (1.0 - root.clockEnter) * 20 * s - root.exitProgress * 28 * s
            }
        }

        // =====================================================================
        // BOTTOM BAR: Left User/Session Chip + Right Password Pill & ENTER Plate
        // =====================================================================
        RowLayout {
            id: bottomRow
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            opacity: Math.min(1.0, Math.max(0.0, root.controlsEnter))
            transform: Translate {
                y: (1.0 - root.controlsEnter) * 38 * s + root.exitProgress * 44 * s
            }

            // Bottom-left session badge + compact Poster-mode power controls
            Row {
                Layout.alignment: Qt.AlignBottom
                spacing: 10 * s

                SekaiCard {
                    theme: theme
                    width: bottomLeftRow.implicitWidth + 32 * s
                    height: 46 * s
                    cardRadius: 15 * s
                    shadowOffsetY: 4 * s
                    fillColor: theme.chipFill

                    Row {
                        id: bottomLeftRow
                        anchors.centerIn: parent
                        spacing: 9 * s
                        Text {
                            text: "\uE897"
                            font.family: root.iconFont
                            font.pixelSize: Math.round(18 * s)
                            color: theme.accentMint
                            anchors.verticalCenter: parent.verticalCenter
                        }
                        Text {
                            text: root.currentUserDisplay() + "  ·  " + root.currentSessionName()
                            font.family: root.uiFont
                            font.weight: Font.ExtraBold
                            font.pixelSize: Math.round(13.5 * s)
                            color: theme.chipInk
                            anchors.verticalCenter: parent.verticalCenter
                        }
                    }
                }

                // Compact Power Deck pill shown in Poster mode (when Gacha sidebar is hidden)
                SekaiCard {
                    visible: root.activeMode === "poster"
                    theme: theme
                    width: posterPowerRow.implicitWidth + 20 * s
                    height: 46 * s
                    cardRadius: 15 * s
                    shadowOffsetY: 4 * s
                    fillColor: theme.chipFill

                    Row {
                        id: posterPowerRow
                        anchors.centerIn: parent
                        spacing: 6 * s

                        Repeater {
                            model: [
                                { kind: "sleep",    glyph: "\uEF44", label: "Sleep",  armed: "Sleep",   accent: "cyan" },
                                { kind: "reboot",   glyph: "\uF053", label: "Reboot", armed: "Confirm", accent: "yellow" },
                                { kind: "poweroff", glyph: "\uE8AC", label: "Power",  armed: "Confirm", accent: "coral" }
                            ]

                            delegate: Rectangle {
                                readonly property bool isArmed: root.confirmPowerKind === modelData.kind
                                readonly property color toneCol: modelData.accent === "coral" ? theme.coral
                                    : (modelData.accent === "yellow" ? theme.yellow : theme.accentCyan)
                                width: ppInner.implicitWidth + 18 * s
                                height: 32 * s
                                radius: 10 * s
                                color: isArmed ? toneCol : (ppMouse.containsMouse ? theme.surfaceHover : theme.surfaceTile)
                                border.color: isArmed ? theme.ringWhite : theme.surfaceDivider
                                border.width: 1.2

                                Row {
                                    id: ppInner
                                    anchors.centerIn: parent
                                    spacing: 4 * s
                                    Text {
                                        text: modelData.glyph
                                        font.family: root.iconFont
                                        font.pixelSize: Math.round(15 * s)
                                        color: isArmed ? theme.onAccent : toneCol
                                        anchors.verticalCenter: parent.verticalCenter
                                    }
                                    Text {
                                        text: isArmed ? modelData.armed : modelData.label
                                        font.family: root.uiFont
                                        font.weight: Font.ExtraBold
                                        font.pixelSize: Math.round(11.5 * s)
                                        color: isArmed ? theme.onAccent : theme.ink
                                        anchors.verticalCenter: parent.verticalCenter
                                    }
                                }

                                MouseArea {
                                    id: ppMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: root.triggerPower(modelData.kind)
                                }
                            }
                        }
                    }
                }
            }

            Item { Layout.fillWidth: true }

            // Bottom-right Password Pill + ENTER Unlock SekaiPlate
            Row {
                spacing: Math.round(16 * s)
                Layout.alignment: Qt.AlignBottom

                // Password Stack (Optional Error Bubble + Password Pill)
                Column {
                    spacing: Math.round(10 * s)
                    anchors.bottom: parent.bottom

                    // Coral SekaiPop Error Bubble
                    SekaiCard {
                        visible: root.errorMsg !== ""
                        x: Math.round(16 * s)
                        theme: theme
                        width: errRow.implicitWidth + 30 * s
                        height: 38 * s
                        cardRadius: 13 * s
                        shadowOffsetY: 3.5 * s
                        fillColor: theme.coral
                        bodyOpacity: 0.98

                        Row {
                            id: errRow
                            anchors.centerIn: parent
                            spacing: 7 * s
                            Text {
                                text: "\uE002"
                                font.family: root.iconFont
                                font.pixelSize: Math.round(17 * s)
                                color: theme.onAccent
                                anchors.verticalCenter: parent.verticalCenter
                            }
                            Text {
                                text: root.errorMsg
                                font.family: root.uiFont
                                font.weight: Font.ExtraBold
                                font.pixelSize: Math.round(13.5 * s)
                                color: theme.onAccent
                                anchors.verticalCenter: parent.verticalCenter
                            }
                        }
                    }

                    // Tactile Password Pill (matches wibu-lock 446x104!)
                    SekaiCard {
                        width: Math.round(446 * s)
                        height: Math.round(104 * s)
                        theme: theme
                        cardRadius: 24 * s
                        shadowOffsetY: 5.5 * s
                        ringColor: root.errorMsg !== "" ? theme.coral : theme.ringWhite
                        ringWidth: root.errorMsg !== "" ? 2.8 : 2.2
                        transform: Translate { x: root.shakeX }

                        ColumnLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 18 * s
                            anchors.rightMargin: 18 * s
                            anchors.topMargin: 11 * s
                            anchors.bottomMargin: 12 * s
                            spacing: 8 * s

                            // Header row inside pill
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 7 * s

                                Rectangle {
                                    width: 8 * s; height: 8 * s; rotation: 45
                                    color: root.errorMsg !== "" ? theme.coral : theme.accentMint
                                    border.color: theme.line; border.width: 1.2
                                }

                                Text {
                                    text: root.checking ? "Verifying credentials…" : "Password"
                                    font.family: root.uiFont
                                    font.weight: Font.ExtraBold
                                    font.pixelSize: Math.round(13 * s)
                                    color: theme.inkSub
                                    Layout.fillWidth: true
                                }

                                Text {
                                    visible: passInput.text.length > 0
                                    text: passInput.text.length + " chars"
                                    font.family: root.uiFont
                                    font.weight: Font.Bold
                                    font.pixelSize: Math.round(11 * s)
                                    color: theme.accentMint
                                }
                            }

                            // Recessed password pip slot
                            Rectangle {
                                Layout.fillWidth: true
                                Layout.preferredHeight: Math.round(48 * s)
                                radius: 16 * s
                                color: theme.chipFill
                                border.color: passInput.activeFocus ? theme.accentMint : theme.surfaceDivider
                                border.width: passInput.activeFocus ? 1.8 : 1.2

                                // Empty placeholder hint
                                Text {
                                    anchors.verticalCenter: parent.verticalCenter
                                    anchors.left: parent.left
                                    anchors.leftMargin: 16 * s
                                    visible: passInput.text.length === 0
                                    text: "Type password and press Enter"
                                    font.family: root.uiFont
                                    font.weight: Font.Medium
                                    font.pixelSize: Math.round(13.5 * s)
                                    color: theme.chipInkSub
                                }

                                // Spring-bouncing SekaiPop diamond/dot pips!
                                Row {
                                    anchors.verticalCenter: parent.verticalCenter
                                    anchors.left: parent.left
                                    anchors.leftMargin: 16 * s
                                    spacing: 10 * s
                                    visible: passInput.text.length > 0

                                    Repeater {
                                        model: Math.min(passInput.text.length, root.maxDots)
                                        delegate: Rectangle {
                                            width: 12 * s
                                            height: 12 * s
                                            radius: (index % 2 === 0) ? 3 * s : 6 * s
                                            rotation: (index % 2 === 0) ? 45 : 0
                                            color: (index % 2 === 0) ? theme.accentMint : theme.accentCyan
                                            border.color: theme.ringWhite
                                            border.width: 1.4
                                            scale: 0.2

                                            Component.onCompleted: popAnim.start()
                                            NumberAnimation on scale {
                                                id: popAnim
                                                from: 0.2
                                                to: 1.0
                                                duration: 180
                                                easing.type: Easing.OutBack
                                                easing.overshoot: 1.6
                                            }
                                        }
                                    }

                                    Text {
                                        visible: passInput.text.length > root.maxDots
                                        text: "+" + (passInput.text.length - root.maxDots)
                                        font.family: root.uiFont
                                        font.weight: Font.ExtraBold
                                        font.pixelSize: Math.round(12 * s)
                                        color: theme.accentAlt
                                        anchors.verticalCenter: parent.verticalCenter
                                    }
                                }
                            }
                        }

                        MouseArea {
                            anchors.fill: parent
                            cursorShape: Qt.IBeamCursor
                            onClicked: passInput.forceActiveFocus()
                        }
                    }
                }

                // ENTER SekaiPlate Unlock Button (matches wibu-lock 248x104!)
                SekaiPlate {
                    width: Math.round(248 * s)
                    height: Math.round(104 * s)
                    anchors.bottom: parent.bottom
                    theme: theme
                    plateRadius: 24 * s
                    shadowOffsetY: 5.5 * s
                    hovered: unlockMouse.containsMouse

                    ColumnLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 18 * s
                        anchors.rightMargin: 18 * s
                        anchors.topMargin: 11 * s
                        anchors.bottomMargin: 11 * s
                        spacing: 8 * s

                        Row {
                            Layout.alignment: Qt.AlignHCenter
                            spacing: 9 * s

                            Rectangle {
                                width: enterKeyTxt.implicitWidth + 18 * s
                                height: 22 * s
                                radius: 9 * s
                                color: theme.chipFill
                                border.color: theme.ringWhite
                                border.width: 1.3
                                anchors.verticalCenter: parent.verticalCenter

                                Text {
                                    id: enterKeyTxt
                                    anchors.centerIn: parent
                                    text: "ENTER"
                                    font.family: root.uiFont
                                    font.weight: Font.ExtraBold
                                    font.pixelSize: Math.round(11 * s)
                                    color: theme.chipInk
                                }
                            }

                            Text {
                                text: root.checking ? "Checking" : "Sign in"
                                font.family: root.uiFont
                                font.weight: Font.ExtraBold
                                font.pixelSize: Math.round(20 * s)
                                color: theme.onAccent
                                anchors.verticalCenter: parent.verticalCenter
                            }
                        }

                        // Recessed dark enamel arrow well
                        Rectangle {
                            Layout.fillWidth: true
                            Layout.preferredHeight: Math.round(42 * s)
                            radius: 21 * s
                            color: theme.chipFill
                            border.color: theme.ringWhite
                            border.width: 1.5

                            Text {
                                anchors.centerIn: parent
                                text: root.checking ? "\uE9D0" : "\uE5C8"
                                font.family: root.iconFont
                                font.pixelSize: Math.round(24 * s)
                                color: theme.accentMint

                                RotationAnimation on rotation {
                                    from: 0; to: 360; duration: 900
                                    loops: Animation.Infinite
                                    running: root.checking
                                }
                            }
                        }
                    }

                    MouseArea {
                        id: unlockMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.submitLogin()
                    }
                }
            }
        }
    }

    // 5b. Radial Quick-Access Theme Selector Wheel (click top-right preset pill or press Alt+T)
    ThemeWheel {
        id: themeWheel
        theme: theme
        uiFont: root.uiFont
        iconFont: root.iconFont
        uiScale: root.s
        z: 800
        onClosed: passInput.forceActiveFocus()
    }

    Timer {
        id: autoWheelPreviewTimer
        interval: 650
        repeat: false
        running: typeof config !== "undefined" && (config.AutoOpenWheel === true || config.AutoOpenWheel === "true")
        onTriggered: themeWheel.open()
    }

    // 6. Boot-in Iris Reveal & Power-out Plymouth Handoff Overlay
    BootIrisOverlay {
        id: bootIris
        anchors.fill: parent
        theme: theme
        fontFamily: root.uiFont
        z: 1000
    }
}

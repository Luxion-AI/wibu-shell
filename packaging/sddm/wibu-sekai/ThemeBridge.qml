import QtQuick

QtObject {
    id: bridge

    readonly property string syncDir: (typeof config !== "undefined" && config.SyncDir && config.SyncDir !== "")
        ? config.SyncDir
        : "/var/lib/wibu-shell/sddm-sync"

    // Default SekaiPop Dark Enamel (Titanium / Dark) fallback tokens
    property color bg: "#11141b"
    property color deep: "#181d26"
    property color surface: "#222934"
    property color surfaceHover: "#2f3948"
    property color surfaceTile: "#2a3342"
    property color surfaceDivider: "#4c596d"
    property color line: "#485261"
    property color lineShadow: "#0c0f15"
    property color ringWhite: "#f7f8fa"
    property color chipFill: "#2f3743"
    property color accentMint: "#c8dbf0"
    property color accentCyan: "#7eb6f7"
    property color accentAlt: "#b8d0eb"
    property color secondary: "#c6d7e8"
    property color ink: "#ebf2f8"
    property color inkSub: "#b2bcc6"
    readonly property color chipInk: "#f4f7fb"
    readonly property color chipInkSub: "#c8d2de"
    property color numberFill: "#101319"
    property color onAccent: "#242b35"
    property color coral: "#f46c8a"
    property color yellow: "#ffe066"
    property color green: "#98e2c0"
    property color pink: "#ff92c0"
    property color lavender: "#b8a0e8"

    property string themePreset: "titanium"
    property string themeMode: "dark"
    property bool isDark: true
    property bool isMono: false
    property string lockStyle: (typeof config !== "undefined" && config.DefaultLockStyle) ? config.DefaultLockStyle : "gacha"
    property bool clock24h: (typeof config !== "undefined" && config.Clock24h !== undefined) ? (config.Clock24h === true || config.Clock24h === "true") : true
    property string transitionStyle: "iris"
    property string syncedUsername: ""
    property string wallpaperUrl: ""
    property string avatarUrl: ""
    property bool loadedFromSync: false
    property var syncedSnapshot: null

    readonly property var presetCatalog: [
        { id: "titanium",   shortName: "TITAN",  label: "Titanium",       tagline: "Galaxy Enamel",  border: "#485261", a: "#b8d0eb", b: "#7eb6f7", deep: "#181d26", mono: false },
        { id: "vs",         shortName: "VS",     label: "Virtual Singer", tagline: "Miku Mint",      border: "#555473", a: "#04feee", b: "#00ffcb", deep: "#232235", mono: false },
        { id: "leoneed",    shortName: "L/N",    label: "Leo/need",       tagline: "Starlight Blue", border: "#2d3775", a: "#8ea3ff", b: "#9fd8ff", deep: "#181e3f", mono: false },
        { id: "mmj",        shortName: "MMJ",    label: "More More Jump", tagline: "Clover Mint",    border: "#39662d", a: "#a4ee55", b: "#7fe9a8", deep: "#223c1b", mono: false },
        { id: "vbs",        shortName: "VBS",    label: "Vivid BAD",      tagline: "Street Crimson", border: "#561938", a: "#ff5c9a", b: "#ff96c0", deep: "#43142c", mono: false },
        { id: "wxs",        shortName: "WxS",    label: "Wonderlands",    tagline: "Carnival Gold",  border: "#6a3c11", a: "#ffa51f", b: "#ffd54a", deep: "#4b2a0c", mono: false },
        { id: "nightcord",  shortName: "N25",    label: "Nightcord 25",   tagline: "Indigo 25:00",   border: "#43285f", a: "#c08cf2", b: "#e2b5ff", deep: "#2b1a3d", mono: false },
        { id: "catppuccin", shortName: "CATP",   label: "Catppuccin",     tagline: "Mocha Mauve",    border: "#45475a", a: "#cba6f7", b: "#89b4fa", deep: "#181825", mono: false },
        { id: "tokyo",      shortName: "TOKYO",  label: "Tokyo Night",    tagline: "Storm Cyan",     border: "#3b4261", a: "#7dcfff", b: "#7aa2f7", deep: "#1a1b26", mono: false },
        { id: "sakura",     shortName: "SAKURA", label: "Sakura",         tagline: "Blossom Rose",   border: "#5e334a", a: "#ffb7d5", b: "#ff85b3", deep: "#24141d", mono: false },
        { id: "rose",       shortName: "ROSÉ",   label: "Rosé Pine",      tagline: "Velvet Dawn",    border: "#403d52", a: "#ebbcba", b: "#9ccfd8", deep: "#191724", mono: false },
        { id: "mono",       shortName: "MONO",   label: "Monochrome",     tagline: "Noir Minimal",   border: "#444444", a: "#f0f0f0", b: "#bdbdbd", deep: "#1a1a1a", mono: true  },
        { id: "matcha",     shortName: "MATCHA", label: "Matcha Milk",    tagline: "Sage Cream",     border: "#3f5241", a: "#9ed9a4", b: "#d8e8b8", deep: "#1c241d", mono: false },
        { id: "nord",       shortName: "NORD",   label: "Nordic Frost",   tagline: "Glacier Slate",  border: "#3b4658", a: "#88c0d0", b: "#81a1c1", deep: "#1d222b", mono: false },
        { id: "espresso",   shortName: "MOCHA",  label: "Mocha Latte",    tagline: "Caramel Roast",  border: "#594539", a: "#e0b084", b: "#f0cfa8", deep: "#231a15", mono: false },
        { id: "gruvbox",    shortName: "AMBER",  label: "Retro Amber",    tagline: "Warm Arcade",    border: "#544636", a: "#fabd2f", b: "#b8bb26", deep: "#221e1a", mono: false },
        { id: "blueprint",  shortName: "DRAFT",  label: "Drafting Ink",   tagline: "Cobalt Print",   border: "#2e4570", a: "#8ec5ff", b: "#e2f0ff", deep: "#142038", mono: false },
        { id: "sunset",     shortName: "DUSK",   label: "Dusk Arcade",    tagline: "Peach Horizon",  border: "#5c3747", a: "#ff9a76", b: "#ffd18a", deep: "#24161e", mono: false }
    ]

    function hexToColor(hex) {
        return Qt.color(hex)
    }

    function mixColor(c1, c2, t) {
        var a = (typeof c1 === "string") ? Qt.color(c1) : c1
        var b = (typeof c2 === "string") ? Qt.color(c2) : c2
        var k = Math.max(0.0, Math.min(1.0, t))
        return Qt.rgba(
            a.r + (b.r - a.r) * k,
            a.g + (b.g - a.g) * k,
            a.b + (b.b - a.b) * k,
            a.a + (b.a - a.a) * k
        )
    }

    function withAlpha(col, a) {
        var c = (typeof col === "string") ? Qt.color(col) : col
        return Qt.rgba(c.r, c.g, c.b, a)
    }

    function applyBuiltinPreset(presetId, mode) {
        var def = null
        for (var i = 0; i < presetCatalog.length; i++) {
            if (presetCatalog[i].id === presetId) {
                def = presetCatalog[i]
                break
            }
        }
        if (!def) {
            if (syncedSnapshot) {
                applyJson(syncedSnapshot)
            }
            return
        }

        var m = (mode === "light" || mode === "darker") ? mode : "dark"
        var isLight = (m === "light")
        var isDarker = (m === "darker")
        var white = Qt.color("#ffffff")
        var black = Qt.color("#000000")
        var bdr = Qt.color(def.border)
        var accA = Qt.color(def.a)
        var accB = Qt.color(def.b)
        var dp = Qt.color(def.deep)
        var lAcc = mixColor(accA, white, 0.22)

        themePreset = def.id
        themeMode = m
        isDark = !isLight
        isMono = def.mono

        accentMint = lAcc
        accentCyan = accB
        accentAlt = accA
        secondary = mixColor(accA, "#d8e0e4", 0.45)

        if (def.mono) {
            coral = "#b2b2b2"
            yellow = "#e8e8e8"
            green = "#c0c0c0"
            pink = "#dadada"
            lavender = "#cccccc"
        } else {
            coral = "#f46c8a"
            yellow = "#ffe066"
            green = "#98e2c0"
            pink = "#ff92c0"
            lavender = "#b8a0e8"
        }

        if (isLight) {
            deep = dp
            bg = mixColor(white, accB, 0.06)
            surface = mixColor(white, lAcc, 0.06)
            surfaceHover = mixColor(white, bdr, 0.10)
            surfaceTile = mixColor(white, lAcc, 0.14)
            surfaceDivider = mixColor(white, bdr, 0.26)
            line = mixColor(white, bdr, 0.72)
            lineShadow = withAlpha(bdr, 0.36)
            ringWhite = white
            chipFill = mixColor(dp, bdr, 0.42)
            ink = bdr
            inkSub = withAlpha(bdr, 0.72)
            numberFill = mixColor(dp, bdr, 0.30)
            onAccent = mixColor(dp, bdr, 0.32)
        } else if (isDarker) {
            var dp2 = mixColor(dp, black, 0.42)
            deep = dp2
            bg = mixColor(dp, black, 0.58)
            surface = mixColor(dp2, black, 0.35)
            surfaceHover = mixColor(surface, bdr, 0.30)
            surfaceTile = mixColor(surface, bdr, 0.22)
            surfaceDivider = mixColor(surface, lAcc, 0.24)
            line = mixColor(bdr, black, 0.32)
            lineShadow = mixColor(dp2, black, 0.72)
            ringWhite = mixColor(surface, white, 0.54)
            chipFill = mixColor(dp2, black, 0.48)
            ink = mixColor("#f4f7f8", accB, 0.08)
            inkSub = withAlpha(ink, 0.68)
            numberFill = mixColor(dp2, black, 0.55)
            onAccent = mixColor(dp, bdr, 0.28)
        } else {
            deep = dp
            bg = mixColor(dp, black, 0.30)
            surface = mixColor(dp, bdr, 0.20)
            surfaceHover = mixColor(surface, bdr, 0.42)
            surfaceTile = mixColor(surface, bdr, 0.30)
            surfaceDivider = mixColor(surface, lAcc, 0.28)
            line = bdr
            lineShadow = mixColor(dp, black, 0.48)
            ringWhite = mixColor(white, bdr, 0.04)
            chipFill = mixColor(dp, bdr, 0.48)
            ink = mixColor("#f4f7f8", accB, 0.08)
            inkSub = withAlpha(ink, 0.70)
            numberFill = mixColor(dp, black, 0.36)
            onAccent = mixColor(dp, bdr, 0.26)
        }
    }

    function cyclePreset() {
        var idx = -1
        for (var i = 0; i < presetCatalog.length; i++) {
            if (presetCatalog[i].id === themePreset) {
                idx = i
                break
            }
        }
        var next = presetCatalog[(idx + 1) % presetCatalog.length]
        applyBuiltinPreset(next.id, themeMode)
    }

    function cycleMode() {
        var nextMode = (themeMode === "dark") ? "darker" : ((themeMode === "darker") ? "light" : "dark")
        applyBuiltinPreset(themePreset, nextMode)
    }

    function applyJson(data) {
        if (!data) return
        syncedSnapshot = data
        if (data.bg) bg = data.bg
        if (data.deep) deep = data.deep
        if (data.surface) surface = data.surface
        if (data.surfaceHover) surfaceHover = data.surfaceHover
        if (data.surfaceTile) surfaceTile = data.surfaceTile
        if (data.surfaceDivider) surfaceDivider = data.surfaceDivider
        if (data.line) line = data.line
        if (data.lineShadow) lineShadow = data.lineShadow
        if (data.ringWhite) ringWhite = data.ringWhite
        if (data.chipFill) chipFill = data.chipFill
        if (data.accentMint) accentMint = data.accentMint
        if (data.accentCyan) accentCyan = data.accentCyan
        if (data.accentAlt) accentAlt = data.accentAlt
        if (data.secondary) secondary = data.secondary
        if (data.ink) ink = data.ink
        if (data.inkSub) inkSub = data.inkSub
        if (data.numberFill) numberFill = data.numberFill
        if (data.onAccent) onAccent = data.onAccent
        if (data.coral) coral = data.coral
        if (data.yellow) yellow = data.yellow
        if (data.green) green = data.green
        if (data.pink) pink = data.pink
        if (data.lavender) lavender = data.lavender

        if (data.themePreset) themePreset = data.themePreset
        if (data.themeMode) themeMode = data.themeMode
        if (data.isDark !== undefined) isDark = Boolean(data.isDark)
        if (data.isMono !== undefined) isMono = Boolean(data.isMono)
        if (data.lockStyle) lockStyle = String(data.lockStyle).toLowerCase() === "poster" ? "poster" : "gacha"
        if (data.clock24h !== undefined) clock24h = Boolean(data.clock24h)
        if (data.transitionStyle) transitionStyle = data.transitionStyle
        if (data.username) syncedUsername = data.username

        if (data.wallpaperFile && data.wallpaperFile !== "") {
            wallpaperUrl = data.wallpaperFile.indexOf("/") === 0
                ? ("file://" + data.wallpaperFile)
                : ("file://" + syncDir + "/" + data.wallpaperFile)
        }
        if (data.avatarFile && data.avatarFile !== "") {
            avatarUrl = data.avatarFile.indexOf("/") === 0
                ? ("file://" + data.avatarFile)
                : ("file://" + syncDir + "/" + data.avatarFile)
        }
        loadedFromSync = true
    }

    function loadSyncedTheme() {
        var candidates = [
            "file://" + syncDir + "/theme.json"
        ]
        for (var i = 0; i < candidates.length; i++) {
            try {
                var xhr = new XMLHttpRequest()
                xhr.open("GET", candidates[i], false)
                xhr.send()
                if ((xhr.status === 200 || xhr.status === 0) && xhr.responseText && xhr.responseText.trim().length > 2) {
                    var parsed = JSON.parse(xhr.responseText)
                    applyJson(parsed)
                    return
                }
            } catch (e) {
                // Fall back cleanly to built-in titanium palette
            }
        }
    }

    Component.onCompleted: loadSyncedTheme()
}

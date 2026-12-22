//! Wave D — Native Emoji, Kaomoji & Symbol Picker (`Mod+Period` / `wibu-ctl ui emoji`).
//! 180+ curated entries across 7 categories + persistent Recents + instant keyword search
//! + 1-click Copy & Auto-Paste via `wl-copy` + `wtype`.

use crate::anim::{ease_in_cubic, ease_out_back};
use crate::sekai::{
    BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col, sekai_card, sekai_diamond, sekai_pill_btn,
    sekai_plate, sticker_text,
};
use iced::widget::{
    Column, Space, button, column, container, float, mouse_area, row, scrollable, stack, text,
    text_input,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Vector};
use std::path::PathBuf;
use std::time::Instant;
use wibu_proto::ThemePalette;

const OPEN_SECS: f32 = 0.25;
const CLOSE_SECS: f32 = 0.17;
const CARD_W: f32 = 620.0;
pub const EMOJI_SEARCH_ID: &str = "wibu-emoji-search";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmojiCat {
    Recent,
    Smileys,
    Hands,
    Anime,
    Objects,
    Kaomoji,
    Symbols,
}

impl EmojiCat {
    pub const ALL: [Self; 7] = [
        Self::Recent,
        Self::Smileys,
        Self::Hands,
        Self::Anime,
        Self::Objects,
        Self::Kaomoji,
        Self::Symbols,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Recent => "Recent",
            Self::Smileys => "Smileys",
            Self::Hands => "Hands",
            Self::Anime => "Anime",
            Self::Objects => "Objects",
            Self::Kaomoji => "Kaomoji",
            Self::Symbols => "Symbols",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct EmojiEntry {
    pub glyph: &'static str,
    pub name: &'static str,
    pub tags: &'static str,
    pub cat: EmojiCat,
}

const ENTRIES: &[EmojiEntry] = &[
    // Smileys
    EmojiEntry {
        glyph: "😀",
        name: "Grinning",
        tags: "happy smile senyum senang",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "😁",
        name: "Beaming",
        tags: "grin happy cengir",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "😂",
        name: "Joy Tears",
        tags: "laugh lol ngakak wkwk ketawa",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "🤣",
        name: "ROFL",
        tags: "laugh lol ngakak guling",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "🥹",
        name: "Holding Back Tears",
        tags: "touched terharu cute uwu",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "😊",
        name: "Blush Smile",
        tags: "warm happy malu",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "😍",
        name: "Heart Eyes",
        tags: "love suka cinta jatuh",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "🤩",
        name: "Star Struck",
        tags: "wow keren hype amazing",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "😎",
        name: "Cool Sunglasses",
        tags: "keren mantap santai",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "🥳",
        name: "Party Face",
        tags: "celebrate ultah pesta hore",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "😏",
        name: "Smirk",
        tags: "sly smug hehe",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "🤔",
        name: "Thinking",
        tags: "hmm pikir mikir tanya",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "🤨",
        name: "Raised Eyebrow",
        tags: "sus curiga wait",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "😐",
        name: "Neutral",
        tags: "datar meh poker",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "😑",
        name: "Expressionless",
        tags: "capek datar sigh",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "🙄",
        name: "Eye Roll",
        tags: "malas hadeh whatever",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "😮",
        name: "Surprised",
        tags: "kaget wow gasp",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "😱",
        name: "Scream",
        tags: "shock panik takut",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "😭",
        name: "Loud Cry",
        tags: "sad nangis sedih sob",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "😤",
        name: "Triumph",
        tags: "kesel hmph proud",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "😡",
        name: "Angry",
        tags: "marah rage mad",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "🤯",
        name: "Mind Blown",
        tags: "kaget insane gila",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "😴",
        name: "Sleeping",
        tags: "ngantuk tidur zzz",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "🫠",
        name: "Melting",
        tags: "leleh malu capek",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "🫡",
        name: "Salute",
        tags: "siap hormat o7 bos",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "😈",
        name: "Smiling Imp",
        tags: "devil evil nakal",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "🤡",
        name: "Clown",
        tags: "badut kocak",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "💀",
        name: "Skull",
        tags: "dead mati bruhh",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "👻",
        name: "Ghost",
        tags: "hantu boo spooky",
        cat: EmojiCat::Smileys,
    },
    EmojiEntry {
        glyph: "🤖",
        name: "Robot",
        tags: "ai bot tech",
        cat: EmojiCat::Smileys,
    },
    // Hands & Hearts
    EmojiEntry {
        glyph: "👍",
        name: "Thumbs Up",
        tags: "ok sip bagus yes mantap",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "👎",
        name: "Thumbs Down",
        tags: "no jelek bad",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "👏",
        name: "Clap",
        tags: "tepuk bravo mantap",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "🙌",
        name: "Raising Hands",
        tags: "hore yay mantap",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "🤝",
        name: "Handshake",
        tags: "deal sepakat collab",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "🙏",
        name: "Folded Hands",
        tags: "please makasih terima kasih tolong",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "✌️",
        name: "Peace",
        tags: "damai victory",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "🫰",
        name: "Finger Heart",
        tags: "love korea cute",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "🫶",
        name: "Heart Hands",
        tags: "love sayang appreciation",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "💪",
        name: "Flex Muscle",
        tags: "kuat semangat gas",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "👋",
        name: "Wave",
        tags: "halo hai bye dadah",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "👀",
        name: "Eyes",
        tags: "lihat intip curiga look",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "❤️",
        name: "Red Heart",
        tags: "love cinta hati merah",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "🩷",
        name: "Pink Heart",
        tags: "love pink kawaii",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "🩵",
        name: "Light Blue Heart",
        tags: "miku cyan mint love",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "💜",
        name: "Purple Heart",
        tags: "nightcord ungu violet",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "🖤",
        name: "Black Heart",
        tags: "dark mono hitam",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "💔",
        name: "Broken Heart",
        tags: "galau sedih patah",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "🔥",
        name: "Fire",
        tags: "lit keren panas gacor gas",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "💯",
        name: "100",
        tags: "perfect sempurna mantap",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "⚡",
        name: "Lightning",
        tags: "cepat fast petir turbo",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "✨",
        name: "Sparkles",
        tags: "kilau magic cantik shiny",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "💥",
        name: "Boom",
        tags: "ledak impact boom",
        cat: EmojiCat::Hands,
    },
    EmojiEntry {
        glyph: "💢",
        name: "Anger",
        tags: "anime kesal urat",
        cat: EmojiCat::Hands,
    },
    // Anime, Music & Cozy
    EmojiEntry {
        glyph: "🌸",
        name: "Sakura",
        tags: "anime bunga jepang pink",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🎀",
        name: "Ribbon",
        tags: "pita cute kawaii",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "⭐",
        name: "Star",
        tags: "bintang rate fav",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🌟",
        name: "Glowing Star",
        tags: "sekai bintang bersinar",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🌙",
        name: "Crescent Moon",
        tags: "malam nightcord bulan",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🌈",
        name: "Rainbow",
        tags: "pelangi warna",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🎧",
        name: "Headphones",
        tags: "audiophile iem musik audio",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🎵",
        name: "Musical Note",
        tags: "lagu musik lirik",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🎶",
        name: "Musical Notes",
        tags: "musik lagu nyanyi",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🎤",
        name: "Microphone",
        tags: "karaoke vocaloid nyanyi",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🎸",
        name: "Guitar",
        tags: "leoneed band rock",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🎹",
        name: "Piano",
        tags: "synth keyboard musik",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🎮",
        name: "Game Controller",
        tags: "game gaming main",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🕹️",
        name: "Joystick",
        tags: "arcade retro game",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "☕",
        name: "Coffee",
        tags: "kopi ngopi begadang",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🍵",
        name: "Matcha Tea",
        tags: "teh hijau santai",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🧋",
        name: "Bubble Tea",
        tags: "boba minum manis",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🍜",
        name: "Ramen",
        tags: "mie makan lapar",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🍣",
        name: "Sushi",
        tags: "jepang makan",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🍡",
        name: "Dango",
        tags: "jepang manis snack",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🍰",
        name: "Shortcake",
        tags: "kue ultah manis",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🐱",
        name: "Cat",
        tags: "kucing neko meow",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🦊",
        name: "Fox",
        tags: "rubah kitsune",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🐧",
        name: "Penguin",
        tags: "linux arch tux",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🦋",
        name: "Butterfly",
        tags: "kupu cantik",
        cat: EmojiCat::Anime,
    },
    EmojiEntry {
        glyph: "🌌",
        name: "Milky Way",
        tags: "galaxy angkasa malam",
        cat: EmojiCat::Anime,
    },
    // Tech & Objects
    EmojiEntry {
        glyph: "💻",
        name: "Laptop",
        tags: "coding dev kerja pc",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "🖥️",
        name: "Desktop",
        tags: "monitor layar",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "📱",
        name: "Phone",
        tags: "hp mobile wibuphone",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "⌨️",
        name: "Keyboard",
        tags: "ketik rgb keybind",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "🦀",
        name: "Rust Crab",
        tags: "rust cargo ferris",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "🚀",
        name: "Rocket",
        tags: "launch gas deploy cepat",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "📦",
        name: "Package",
        tags: "paket arch aur build",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "🛠️",
        name: "Tools",
        tags: "fix config oprek",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "⚙️",
        name: "Gear",
        tags: "settings pengaturan",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "🐛",
        name: "Bug",
        tags: "error debug issue",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "🧪",
        name: "Test Tube",
        tags: "test eksperimen lab",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "🔒",
        name: "Locked",
        tags: "kunci aman security",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "🔑",
        name: "Key",
        tags: "kunci token password",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "📌",
        name: "Pin",
        tags: "tempel penting note",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "📝",
        name: "Memo",
        tags: "catatan tulis todo",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "📁",
        name: "Folder",
        tags: "file direktori",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "🔍",
        name: "Search",
        tags: "cari find",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "📷",
        name: "Camera",
        tags: "screenshot foto",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "🎨",
        name: "Palette",
        tags: "tema warna desain",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "🎯",
        name: "Target",
        tags: "goal fokus tepat",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "🏆",
        name: "Trophy",
        tags: "menang juara win",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "🎉",
        name: "Party Popper",
        tags: "selamat rilis sukses",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "✅",
        name: "Check Mark",
        tags: "ok done selesai lulus",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "❌",
        name: "Cross Mark",
        tags: "salah gagal no cancel",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "⚠️",
        name: "Warning",
        tags: "hati awas alert",
        cat: EmojiCat::Objects,
    },
    EmojiEntry {
        glyph: "💡",
        name: "Light Bulb",
        tags: "ide tips pintar",
        cat: EmojiCat::Objects,
    },
    // Kaomoji
    EmojiEntry {
        glyph: "(ﾉ◕ヮ◕)ﾉ*:･ﾟ✧",
        name: "Sparkle Joy",
        tags: "happy excited magic kawaii",
        cat: EmojiCat::Kaomoji,
    },
    EmojiEntry {
        glyph: "¯\\_(ツ)_/¯",
        name: "Shrug",
        tags: "dunno terserah entah",
        cat: EmojiCat::Kaomoji,
    },
    EmojiEntry {
        glyph: "(´• ω •`)",
        name: "Cute UwU",
        tags: "kawaii soft imut",
        cat: EmojiCat::Kaomoji,
    },
    EmojiEntry {
        glyph: "(╯°□°）╯︵ ┻━┻",
        name: "Table Flip",
        tags: "marah rage kesel",
        cat: EmojiCat::Kaomoji,
    },
    EmojiEntry {
        glyph: "┬─┬ノ( º _ ºノ)",
        name: "Put Table Back",
        tags: "sabar tenang calm",
        cat: EmojiCat::Kaomoji,
    },
    EmojiEntry {
        glyph: "(づ｡◕‿‿◕｡)づ",
        name: "Big Hug",
        tags: "peluk love comfort",
        cat: EmojiCat::Kaomoji,
    },
    EmojiEntry {
        glyph: "ヾ(•ω•`)o",
        name: "Wave Hi",
        tags: "halo dadah sapa",
        cat: EmojiCat::Kaomoji,
    },
    EmojiEntry {
        glyph: "(⌐■_■)",
        name: "Deal With It",
        tags: "cool keren sunglasses",
        cat: EmojiCat::Kaomoji,
    },
    EmojiEntry {
        glyph: "(⁄ ⁄•⁄ω⁄•⁄ ⁄)",
        name: "Shy Blush",
        tags: "malu blush cute",
        cat: EmojiCat::Kaomoji,
    },
    EmojiEntry {
        glyph: "(╥﹏╥)",
        name: "Crying",
        tags: "sedih nangis sad",
        cat: EmojiCat::Kaomoji,
    },
    EmojiEntry {
        glyph: "( ͡° ͜ʖ ͡°)",
        name: "Lenny Face",
        tags: "smirk hehe sus",
        cat: EmojiCat::Kaomoji,
    },
    EmojiEntry {
        glyph: "ʕ•ᴥ•ʔ",
        name: "Kuma Bear",
        tags: "beruang cute",
        cat: EmojiCat::Kaomoji,
    },
    EmojiEntry {
        glyph: "(=^･ω･^=)",
        name: "Neko Cat",
        tags: "kucing nya meow",
        cat: EmojiCat::Kaomoji,
    },
    EmojiEntry {
        glyph: "♪(´▽｀)",
        name: "Happy Music",
        tags: "lagu nyanyi musik",
        cat: EmojiCat::Kaomoji,
    },
    EmojiEntry {
        glyph: "(ง'̀-'́)ง",
        name: "Fight Spirit",
        tags: "semangat gas lawan",
        cat: EmojiCat::Kaomoji,
    },
    EmojiEntry {
        glyph: "(☞ﾟヮﾟ)☞",
        name: "Finger Guns",
        tags: "mantap ayo bro",
        cat: EmojiCat::Kaomoji,
    },
    EmojiEntry {
        glyph: "(*≧ω≦*)",
        name: "Super Happy",
        tags: "senang banget kawaii",
        cat: EmojiCat::Kaomoji,
    },
    EmojiEntry {
        glyph: "(｡•̀ᴗ-)✧",
        name: "Wink Star",
        tags: "kedip keren oke",
        cat: EmojiCat::Kaomoji,
    },
    // Symbols
    EmojiEntry {
        glyph: "→",
        name: "Right Arrow",
        tags: "arrow kanan next",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "←",
        name: "Left Arrow",
        tags: "arrow kiri back",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "↑",
        name: "Up Arrow",
        tags: "arrow atas",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "↓",
        name: "Down Arrow",
        tags: "arrow bawah",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "⇒",
        name: "Double Arrow",
        tags: "implies hasil",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "⇔",
        name: "Bidirectional",
        tags: "iff bolak balik",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "✓",
        name: "Check",
        tags: "ok centang benar",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "✗",
        name: "Cross",
        tags: "silang salah",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "★",
        name: "Black Star",
        tags: "bintang penuh",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "☆",
        name: "White Star",
        tags: "bintang kosong",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "◆",
        name: "Diamond",
        tags: "sekai wajik",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "◇",
        name: "Hollow Diamond",
        tags: "sekai outline",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "•",
        name: "Bullet",
        tags: "titik list",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "·",
        name: "Middle Dot",
        tags: "pemisah sep",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "—",
        name: "Em Dash",
        tags: "garis strip",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "…",
        name: "Ellipsis",
        tags: "titik tiga",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "°",
        name: "Degree",
        tags: "derajat suhu",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "±",
        name: "Plus Minus",
        tags: "math tambah kurang",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "×",
        name: "Multiply",
        tags: "kali math",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "÷",
        name: "Divide",
        tags: "bagi math",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "∞",
        name: "Infinity",
        tags: "tak hingga math",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "≠",
        name: "Not Equal",
        tags: "tidak sama math",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "≈",
        name: "Approx",
        tags: "kira-kira math",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "≤",
        name: "Less Equal",
        tags: "math",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "≥",
        name: "Greater Equal",
        tags: "math",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "λ",
        name: "Lambda",
        tags: "greek functional",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "π",
        name: "Pi",
        tags: "greek math",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "Ω",
        name: "Omega",
        tags: "ohm greek",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "⌘",
        name: "Command",
        tags: "mod key",
        cat: EmojiCat::Symbols,
    },
    EmojiEntry {
        glyph: "©",
        name: "Copyright",
        tags: "hak cipta",
        cat: EmojiCat::Symbols,
    },
];

#[derive(Debug, Clone)]
pub enum EmojiMsg {
    Noop,
    Close,
    QueryChanged(String),
    SetCat(EmojiCat),
    ToggleAutoPaste,
    Pick(String),
}

pub struct EmojiPickerState {
    pub query: String,
    pub cat: EmojiCat,
    pub auto_paste: bool,
    pub recents: Vec<String>,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    pub progress: f32,
}

impl Default for EmojiPickerState {
    fn default() -> Self {
        Self::new()
    }
}

fn recent_path() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state")
        })
        .join("wibu-shell/emoji-recent.json")
}

impl EmojiPickerState {
    pub fn new() -> Self {
        let recents = std::fs::read_to_string(recent_path())
            .ok()
            .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
            .unwrap_or_else(|| {
                vec![
                    "🔥".into(),
                    "✨".into(),
                    "😂".into(),
                    "👍".into(),
                    "🩵".into(),
                    "🦀".into(),
                    "🎧".into(),
                    "(ﾉ◕ヮ◕)ﾉ*:･ﾟ✧".into(),
                ]
            });
        Self {
            query: String::new(),
            cat: EmojiCat::Smileys,
            auto_paste: true,
            recents,
            open_started: None,
            close_started: None,
            progress: 0.0,
        }
    }

    pub fn record_recent(&mut self, glyph: &str) {
        self.recents.retain(|g| g != glyph);
        self.recents.insert(0, glyph.to_string());
        self.recents.truncate(24);
        #[cfg(not(test))]
        {
            let p = recent_path();
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string(&self.recents) {
                let _ = std::fs::write(p, json);
            }
        }
    }

    pub fn start_open(&mut self) {
        self.query.clear();
        self.close_started = None;
        self.open_started = Some(Instant::now());
        self.progress = 0.0;
    }

    pub fn notify_surface_ready(&mut self, now: Instant) {
        // Only the first (or re-armed) ready event restarts the open anim; a
        // late/duplicate ready event must not snap-reset an in-flight progress.
        if self.open_started.is_some() && self.close_started.is_none() && self.progress == 0.0 {
            self.open_started = Some(now);
            self.progress = 0.0;
        }
    }

    pub fn start_close(&mut self) -> bool {
        if self.close_started.is_some() {
            return false;
        }
        self.open_started = None;
        self.close_started = Some(Instant::now());
        true
    }

    pub fn is_closing(&self) -> bool {
        self.close_started.is_some()
    }

    pub fn has_active_anim(&self) -> bool {
        self.open_started.is_some() || self.close_started.is_some()
    }

    pub fn step_anim(&mut self, now: Instant) -> bool {
        if let Some(t0) = self.open_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OPEN_SECS).clamp(0.0, 1.0);
            self.progress = ease_out_back(t, 0.72).clamp(0.0, 1.06);
            if t >= 1.0 {
                self.open_started = None;
                self.progress = 1.0;
            }
        } else if let Some(t0) = self.close_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / CLOSE_SECS).clamp(0.0, 1.0);
            self.progress = (1.0 - ease_in_cubic(t)).clamp(0.0, 1.0);
            if t >= 1.0 {
                self.close_started = None;
                self.progress = 0.0;
                return true;
            }
        }
        false
    }

    pub fn visible_entries(&self) -> Vec<(String, String, bool)> {
        let q = self.query.trim().to_ascii_lowercase();
        if !q.is_empty() {
            return ENTRIES
                .iter()
                .filter(|e| {
                    e.glyph.contains(&q)
                        || e.name.to_ascii_lowercase().contains(&q)
                        || e.tags.to_ascii_lowercase().contains(&q)
                })
                .map(|e| {
                    (
                        e.glyph.to_string(),
                        e.name.to_string(),
                        e.cat == EmojiCat::Kaomoji,
                    )
                })
                .collect();
        }
        if self.cat == EmojiCat::Recent {
            return self
                .recents
                .iter()
                .map(|g| {
                    let is_k = ENTRIES
                        .iter()
                        .find(|e| e.glyph == g)
                        .map(|e| e.cat == EmojiCat::Kaomoji)
                        // ASCII-art fallback for glyphs not in the catalog: kaomoji
                        // are made only of ASCII letters/punctuation symbols.
                        .unwrap_or_else(|| {
                            g.is_ascii()
                                && g.chars()
                                    .any(|c| c.is_ascii_graphic() && !c.is_alphanumeric())
                        });
                    let name = ENTRIES
                        .iter()
                        .find(|e| e.glyph == g)
                        .map(|e| e.name.to_string())
                        .unwrap_or_else(|| "Recent".into());
                    (g.clone(), name, is_k)
                })
                .collect();
        }
        ENTRIES
            .iter()
            .filter(|e| e.cat == self.cat)
            .map(|e| {
                (
                    e.glyph.to_string(),
                    e.name.to_string(),
                    e.cat == EmojiCat::Kaomoji,
                )
            })
            .collect()
    }

    pub fn view<'a>(&'a self, palette: &ThemePalette) -> Element<'a, EmojiMsg> {
        let c = SekaiPalette::from_theme(palette);
        let prog = self.progress.clamp(0.0, 1.06);
        let dim_a = 0.14 * prog.clamp(0.0, 1.0);
        let y_off = (1.0 - prog) * 36.0;

        let items = self.visible_entries();

        let auto_btn = container(sekai_pill_btn(
            row![
                text("\u{e14d}")
                    .font(MS_FONT)
                    .size(13.5)
                    .color(if self.auto_paste {
                        c.on_accent
                    } else {
                        c.ring_white
                    }),
                text(if self.auto_paste {
                    "AUTO-PASTE"
                } else {
                    "COPY ONLY"
                })
                .font(BOLD_FONT)
                .size(9.5)
                .color(if self.auto_paste {
                    c.on_accent
                } else {
                    c.ring_white
                })
                .wrapping(text::Wrapping::None),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
            if self.auto_paste {
                Background::Color(c.green)
            } else {
                Background::Color(c.chip_fill)
            },
            10.0,
            [4, 9],
            c,
            EmojiMsg::ToggleAutoPaste,
        ))
        .width(Length::Shrink);

        let close_btn = container(sekai_pill_btn(
            text("\u{e5cd}")
                .font(MS_FONT)
                .size(16.0)
                .color(c.ring_white)
                .into(),
            Background::Color(c.chip_fill),
            11.0,
            [4, 4],
            c,
            EmojiMsg::Close,
        ))
        .width(34.0);

        let header = sekai_plate(
            row![
                column![
                    row![
                        sekai_diamond(8.0, c.on_accent, Color::TRANSPARENT),
                        text("EMOJI & KAOMOJI PICKER")
                            .font(BOLD_FONT)
                            .size(10.5)
                            .color(c.on_accent),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    sticker_text(
                        if self.query.trim().is_empty() {
                            self.cat.label().to_string()
                        } else {
                            "Search".to_string()
                        },
                        22.0,
                        180.0,
                        32.0,
                        c.number_fill,
                        c.ring_white,
                        c.line,
                        iced::alignment::Horizontal::Left,
                    ),
                ]
                .spacing(1),
                Space::new().width(Length::Fill),
                auto_btn,
                close_btn,
            ]
            .spacing(6)
            .padding([8, 12])
            .align_y(Alignment::Center)
            .into(),
            72.0,
            c.accent_mint,
            c.accent_cyan,
            16.0,
            c,
        );

        let search = text_input(
            "Search emoji / kaomoji (e.g. laugh, love, miku, fire, shrug)...",
            &self.query,
        )
        .id(EMOJI_SEARCH_ID)
        .on_input(EmojiMsg::QueryChanged)
        .padding(iced::Padding {
            top: 7.0,
            right: 32.0,
            bottom: 7.0,
            left: 12.0,
        })
        .size(12.0)
        .style(move |_, _| text_input::Style {
            background: Background::Color(c.surface_tile),
            border: Border {
                color: c.accent_mint,
                width: 1.4,
                radius: 11.0.into(),
            },
            icon: c.accent_mint,
            placeholder: c.ink_sub,
            value: c.ink,
            selection: Color {
                a: 0.35,
                ..c.accent_cyan
            },
        });
        let search = stack![
            search,
            container(
                float(
                    text("\u{e8b6}")
                        .font(MS_FONT)
                        .size(15.0)
                        .color(c.accent_mint),
                )
                .translate(|_, _| Vector::new(-8.0, -1.0))
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::End),
        ];

        let mut cats = row![].spacing(5).width(Length::Fill);
        for cat in EmojiCat::ALL {
            let act = self.query.trim().is_empty() && self.cat == cat;
            cats = cats.push(
                button(
                    container(text(cat.label()).font(BOLD_FONT).size(9.8).color(if act {
                        c.on_accent
                    } else {
                        c.ink
                    }))
                    .width(Length::Fill)
                    .center_x(Length::Fill),
                )
                .width(Length::Fill)
                .padding([5, 3])
                .on_press(EmojiMsg::SetCat(cat))
                .style(move |_, st| {
                    let hov = matches!(st, button::Status::Hovered);
                    button::Style {
                        background: Some(Background::Color(if act {
                            c.accent_mint
                        } else if hov {
                            mix_col(c.surface_tile, c.accent_cyan, 0.24)
                        } else {
                            c.surface_tile
                        })),
                        border: Border {
                            color: if act { c.line } else { c.surface_divider },
                            width: if act { 1.3 } else { 1.0 },
                            radius: 9.0.into(),
                        },
                        ..Default::default()
                    }
                }),
            );
        }

        let grid_el: Element<'a, EmojiMsg> = if items.is_empty() {
            container(
                text("No emoji or kaomoji match your search.")
                    .font(MED_FONT)
                    .size(12.0)
                    .color(c.ink_sub),
            )
            .width(Length::Fill)
            .height(284.0)
            .center_x(Length::Fill)
            .center_y(284.0)
            .into()
        } else {
            // Tile builder shared by both layout modes.
            let tile_of = |glyph: String, name: String, is_k: bool| -> Element<'a, EmojiMsg> {
                let inner: Element<'a, EmojiMsg> = if is_k {
                    container(
                        column![
                            text(glyph.clone())
                                .font(BOLD_FONT)
                                .size(13.0)
                                .color(c.ink)
                                .wrapping(text::Wrapping::None),
                            text(name)
                                .font(MED_FONT)
                                .size(9.0)
                                .color(c.ink_sub)
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(2)
                        .align_x(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .center_x(Length::Fill)
                    .clip(true)
                    .into()
                } else {
                    text(glyph.clone())
                        .size(24.0)
                        .color(c.ink)
                        .align_x(iced::alignment::Horizontal::Center)
                        .align_y(iced::alignment::Vertical::Center)
                        .into()
                };
                button(
                    container(inner)
                        .width(Length::Fill)
                        .height(if is_k { 52.0 } else { 50.0 })
                        .center_x(Length::Fill)
                        .center_y(if is_k { 52.0 } else { 50.0 }),
                )
                .width(Length::Fill)
                .padding(2)
                .on_press(EmojiMsg::Pick(glyph))
                .style(move |_, st| {
                    let hov = matches!(st, button::Status::Hovered);
                    button::Style {
                        background: Some(Background::Color(if hov {
                            mix_col(c.surface_hover, c.accent_cyan, 0.22)
                        } else {
                            // Recessed enamel slot: slightly darker than the card.
                            c.surface_tile
                        })),
                        border: Border {
                            color: if hov { c.accent_cyan } else { c.line },
                            width: if hov { 1.8 } else { 1.0 },
                            radius: 11.0.into(),
                        },
                        shadow: if hov {
                            iced::Shadow {
                                color: c.line_shadow,
                                offset: Vector::new(0.0, 2.0),
                                blur_radius: 7.0,
                            }
                        } else {
                            iced::Shadow::default()
                        },
                        ..Default::default()
                    }
                })
                .into()
            };

            let emoji_items: Vec<&(String, String, bool)> =
                items.iter().filter(|(_, _, is_k)| !*is_k).collect();
            let kaomoji_items: Vec<&(String, String, bool)> =
                items.iter().filter(|(_, _, is_k)| *is_k).collect();

            // Short categories (e.g. Smileys ~30) leave dead space under the
            // grid — a slightly taller tile row + count pill balances the card.
            let tile_h = if items.len() < 48 { 62.0 } else { 50.0 };
            let mut col = column![].spacing(6).width(Length::Fill);
            let push_row = |col: Column<'a, EmojiMsg>,
                            chunk: &[&(String, String, bool)],
                            cols: usize,
                            tile_h: f32|
             -> Column<'a, EmojiMsg> {
                let mut r = row![].spacing(6).width(Length::Fill);
                for (glyph, name, is_k) in chunk {
                    let glyph = glyph.clone();
                    let name = name.clone();
                    r = r.push(
                        container(tile_of(glyph, name, *is_k))
                            .width(Length::Fill)
                            .height(tile_h)
                            .center_y(tile_h),
                    );
                }
                for _ in chunk.len()..cols {
                    r = r.push(Space::new().width(Length::Fill));
                }
                col.push(r)
            };

            let col = if kaomoji_items.is_empty() || emoji_items.is_empty() {
                // Pure-emoji or pure-kaomoji sets keep the classic single grid.
                let cols = if kaomoji_items.is_empty() { 8 } else { 3 };
                for chunk in items.chunks(cols) {
                    let refs: Vec<&(String, String, bool)> = chunk.iter().collect();
                    col = push_row(col, &refs, cols, tile_h);
                }
                col
            } else {
                // Mixed recents: emoji keep the dense 8-col grid, kaomoji get a
                // wide 3-col strip beneath so a single kaomoji does not
                // collapse the whole grid to 3 columns.
                for chunk in emoji_items.chunks(8) {
                    col = push_row(col, chunk, 8, tile_h);
                }
                for chunk in kaomoji_items.chunks(3) {
                    col = push_row(col, chunk, 3, 52.0);
                }
                col
            };

            // Slim themed scrollbar: short grids fit fully (4 rows) without
            // clipping halfway across the last row; tall grids scroll smoothly.
            scrollable(col)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::new()
                        .width(4.0)
                        .scroller_width(4.0)
                        .margin(3.0),
                ))
                .height(284.0)
                .width(Length::Fill)
                .into()
        };

        let footer = row![
            sekai_diamond(6.0, c.accent_mint, Color::TRANSPARENT),
            text(format!(
                "{} item{} · Click to {} · Mod+. · Esc closes",
                items.len(),
                if items.len() == 1 { "" } else { "s" },
                if self.auto_paste {
                    "insert + auto-paste"
                } else {
                    "copy"
                }
            ))
            .font(MED_FONT)
            .size(10.0)
            .color(c.ink_sub),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let card = sekai_card(
            column![header, search, cats, grid_el, footer]
                .spacing(9)
                .into(),
            CARD_W,
            14,
            c,
        );

        let dismiss_bg = mouse_area(
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_| {
                container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, dim_a))),
                    ..Default::default()
                }
            }),
        )
        .on_press(EmojiMsg::Close)
        .on_right_press(EmojiMsg::Close);

        let fg = float(
            container(mouse_area(card).on_press(EmojiMsg::Noop))
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .padding(Padding::from(16)),
        )
        .translate(move |_, _| Vector::new(0.0, y_off));

        stack![dismiss_bg, fg]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searches_emoji_and_kaomoji_and_tracks_recents() {
        let mut st = EmojiPickerState::new();
        st.query = "miku".into();
        let res = st.visible_entries();
        assert!(res.iter().any(|(g, _, _)| g == "🩵"));

        st.query = "shrug".into();
        let res2 = st.visible_entries();
        assert!(res2.iter().any(|(g, _, is_k)| g.contains("ツ") && *is_k));

        st.record_recent("🚀");
        assert_eq!(st.recents.first().map(String::as_str), Some("🚀"));
    }

    #[test]
    fn recent_tab_classifies_kaomoji_by_catalog_category() {
        let mut st = EmojiPickerState::new();
        st.recents = vec!["✌️".into(), "(ﾉ◕ヮ◕)ﾉ*:･ﾟ✧".into()];
        st.cat = EmojiCat::Recent;
        let res = st.visible_entries();
        assert_eq!(res.len(), 2);
        assert!(!res[0].2, "✌️ must not be classified as kaomoji");
        assert!(res[1].2, "(ﾉ◕ヮ◕)ﾉ*:･ﾟ✧ must be classified as kaomoji");
    }
}

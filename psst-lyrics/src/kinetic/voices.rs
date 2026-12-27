//! Whose voice a song is sung with, when that is one of the virtual singers who have a body
//! here: then they are on stage for it.

use serde::{Deserialize, Serialize};

use super::{
    genre::{fold, words_of},
    theme::{bare, Hints},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Singer {
    /// Hatsune Miku.
    Miku,
    /// Kasane Teto.
    Teto,
}

/// What each is called in full, as [`fold`] leaves it.
const NAMES: [&[&str]; 2] = [
    &["hatsunemiku", "mikuhatsune", "初音ミク", "初音みく", "初音未来", "初音未來", "하츠네미쿠", "хацунемику", "хацунэмику"],
    &["kasaneteto", "tetokasane", "重音テト", "重音てと", "重音teto", "카사네테토", "касанетето", "касанэтето"],
];

/// What they are called for short. Others have these names too, so they only count beside a
/// word that says it is about a voice.
const SHORT: [&[&str]; 2] = [&["miku", "ミク", "미쿠"], &["teto", "テト", "테토"]];
const BEFORE: &[&str] = &["feat", "ft", "featuring", "w", "with", "vo", "vocal", "vocals"];
const AFTER: &[&str] = &["ver", "version", "cover", "edition", "sv", "ai", "v2", "v3", "v4x", "nt"];

/// Others who sing like that: a record named after one of the two has their songs on it as well.
const OTHERS: &[&str] = &[
    "kagamine", "鏡音", "megurineluka", "巡音ルカ", "gumi", "megpoid", "kaito", "meiko", "vflower", "kafu", "可不", "yuzukiyukari", "結月ゆかり", "adachirei", "足立レイ", "iaaria",
];

const M: &[Singer] = &[Singer::Miku];
const T: &[Singer] = &[Singer::Teto];
const BOTH: &[Singer] = &[Singer::Miku, Singer::Teto];

/// Songs that do not always say who sings them: by whom they are, what they are called, and who
/// does. No names at all are everything they made.
#[rustfmt::skip]
const SONGS: &[(&[&str], &[&str], &[Singer])] = &[
    (&["Jamie Paige"], &["BIRDBRAIN", "Machine Love"], T),
    (&["FLAVOR FOLEY"], &["Spoken For"], T),
    (&["LamazeP", "Lamaze-P", "ラマーズP"], &["Fukkireta", "吹っ切れた"], T),
    (&["LamazeP", "Lamaze-P", "ラマーズP"], &["Triple Baka", "トリプルバカ"], BOTH),
    (&["LamazeP", "Lamaze-P", "ラマーズP"], &["PoPiPo", "ぽっぴっぽー"], M),
    (&["Yoshida Yasei", "吉田夜世"], &["Override", "オーバーライド"], T),
    (&["Sasuke Haraguchi", "Haraguchi Sasuke", "原口沙輔"], &["Hito Mania", "人マニア", "Igaku", "イガク"], T),
    (&["Masarada", "マサラダ"], &["Liar Dancer", "ライアーダンサー", "Chicchana Watashi", "ちっちゃな私"], T),
    (&["Hiiragi Magnetite", "柊マグネタイト"], &["Tetoris", "テトリス"], T),
    (&["32ki", "Satsuki", "サツキ"], &["Mesmerizer", "メズマライザー"], BOTH),
    (&["Anamanaguchi"], &["Miku"], M),
    (&["SAWTOWNE"], &["M@GICAL☆CURE! LOVE ♥ SHOT!", "MAGICAL CURE! LOVE SHOT!", "Confessions of a Rotten Girl"], M),
    (&["supercell", "ryo", "ryo (supercell)"], &["World is Mine", "ワールドイズマイン", "Melt", "メルト", "Love is War", "恋は戦争", "Black Rock Shooter", "ブラック★ロックシューター", "ODDS&ENDS", "Hajimete no Koi ga Owaru Toki", "初めての恋が終わる時"], M),
    (&["wowaka"], &["Rolling Girl", "ローリンガール", "Two-Faced Lovers", "裏表ラバーズ", "World's End Dancehall", "ワールズエンド・ダンスホール", "Unhappy Refrain", "アンハッピーリフレイン", "Unknown Mother-Goose", "アンノウン・マザーグース"], M),
    (&["Kurousa-P", "Kurousa", "黒うさP", "黒うさ", "WhiteFlame"], &["Senbonzakura", "千本桜"], M),
    (&["Otomania"], &["Ievan Polkka", "Ievan Polka"], M),
    (&["livetune", "kz", "kz (livetune)"], &["Tell Your World", "Packaged", "Last Night, Good Night", "Redial"], M),
    (&["Mitchie M"], &["Freely Tomorrow", "Viva Happy", "ビバハピ", "Ageage Again", "アゲアゲアゲイン"], M),
    (&["DECO*27"], &["Ghost Rule", "ゴーストルール", "Hibana", "ヒバナ", "The Vampire", "Vampire", "ヴァンパイア", "Rabbit Hole", "ラビットホール", "Cinderella", "シンデレラ", "Animal", "アニマル", "Salamander", "サラマンダー", "Monitoring", "モニタリング", "Cherry Pop", "チェリーポップ", "Otome Dissection", "乙女解剖", "Two Breaths Walking", "二息歩行"], M),
    (&["PinocchioP", "ピノキオピー"], &["God-ish", "神っぽいな", "Non-breath Oblige", "ノンブレス・オブリージュ", "Magical Girl and Chocolate", "魔法少女とチョコレゐト", "Slow Motion", "すろぉもぉしょん", "Reincarnation Apple", "転生林檎"], M),
    (&["Hachi", "ハチ"], &["Sand Planet", "砂の惑星", "Matryoshka", "マトリョシカ", "Clock Lock Works", "クロックロックワークス"], M),
    (&["40mP"], &["Love Trial", "恋愛裁判", "Karakuri Pierrot", "からくりピエロ"], M),
    (&["doriko"], &["Romeo and Cinderella", "ロミオとシンデレラ"], M),
    (&["Jin", "じん", "Jin (Shizen no Teki-P)", "じん(自然の敵P)"], &["Kagerou Daze", "カゲロウデイズ"], M),
    (&["syudou"], &["Bitter Choco Decoration", "ビターチョコデコレーション", "Jackpot Sad Girl", "ジャックポットサッドガール"], M),
    (&["Kairiki Bear", "かいりきベア"], &["Darling Dance", "ダーリンダンス"], M),
    (&["Omoi"], &["Teo", "テオ"], M),
    (&["sasakure.UK", "sasakure.‿UK"], &["Hello, Planet.", "*Hello, Planet."], M),
    (&["HachiojiP", "Hachioji P", "八王子P"], &["Gimme×Gimme", "Electric Love", "エレクトリック・ラブ", "Sweet Devil"], M),
    (&["Kikuo", "きくお"], &[], M),
    (&["MARETU"], &[], M),
];

/// What a song of sex is sung in, and how much each says; then the same for one of blood. A
/// word that says two things says little here, and swearing says nothing.
#[rustfmt::skip]
const SEX: &[(&str, f32)] = &[
    ("sex", 2.0), ("sexual", 2.0), ("pussy", 3.0), ("dick", 2.0), ("cock", 2.0), ("cum", 2.5), ("cumming", 3.0), ("horny", 2.5), ("orgasm", 3.0), ("porn", 3.0), ("naked", 1.2),
    ("nude", 1.5), ("nudes", 2.0), ("moan", 1.5), ("moaning", 1.5), ("tits", 2.5), ("boobs", 2.0), ("titties", 2.5), ("nipple", 2.5), ("nipples", 2.5), ("panties", 2.0),
    ("lingerie", 1.5), ("undress", 1.5), ("stripper", 1.5), ("strippers", 1.5), ("thighs", 0.8), ("kinky", 2.0), ("slut", 1.5), ("whore", 1.2), ("blowjob", 4.0), ("creampie", 4.0),
    ("fuck me", 2.0), ("fuck you good", 3.0), ("fucked her", 2.0), ("fucked him", 2.0), ("suck my", 1.5), ("suck it", 1.0), ("ride it", 0.8), ("in my bed", 0.6), ("lust", 0.8),
    ("seduce", 0.8), ("climax", 0.8), ("aphrodisiac", 1.5), ("rape", 6.0), ("raped", 6.0), ("molest", 6.0), ("molested", 6.0),
];
#[rustfmt::skip]
const BLOOD: &[(&str, f32)] = &[
    ("murder", 1.2), ("murdered", 1.2), ("murderer", 1.2), ("stab", 1.2), ("stabbed", 1.2), ("stabbing", 1.2), ("slit", 1.5), ("behead", 3.0), ("beheaded", 3.0), ("decapitate", 3.0),
    ("dismember", 3.0), ("dismembered", 3.0), ("gore", 2.0), ("guts", 0.8), ("intestines", 2.0), ("entrails", 2.5), ("corpse", 0.8), ("corpses", 0.8), ("torture", 1.2), ("tortured", 1.0),
    ("slaughter", 1.5), ("massacre", 2.0), ("bleed out", 1.0), ("kill", 0.5), ("killing", 0.5), ("killed", 0.5), ("blood", 0.3), ("suicide", 1.5), ("noose", 1.5), ("hang myself", 3.0),
    ("cut myself", 3.0), ("kill myself", 2.5), ("cannibal", 2.0), ("flesh", 0.5), ("knife", 0.4), ("bullet", 0.3), ("headshot", 0.6), ("glock", 0.6),
];
/// The same in Japanese, which has no spaces to tell words by.
#[rustfmt::skip]
const JAPANESE: &[(&str, f32)] = &[
    ("セックス", 3.0), ("エッチ", 2.0), ("えっち", 2.0), ("裸", 1.2), ("喘", 2.0), ("性欲", 3.0), ("発情", 2.5), ("欲情", 2.5), ("おっぱい", 2.5), ("乳首", 3.0), ("官能", 2.0), ("快楽", 0.8),
    ("孕", 2.5), ("淫", 3.0), ("愛撫", 2.0), ("犯し", 2.0), ("犯さ", 2.0), ("殺", 0.8), ("死ね", 0.8), ("首を絞", 1.5), ("首吊", 2.5), ("自殺", 2.0), ("リストカット", 3.0), ("解体", 0.8),
    ("内臓", 1.8), ("臓物", 2.5), ("切り刻", 1.8), ("血", 0.3), ("屍", 0.8), ("死体", 1.2),
];

impl Singer {
    pub const ALL: [Singer; 2] = [Singer::Miku, Singer::Teto];

    /// Who sings a song, and what told. Nobody when it is none of theirs.
    pub fn of(hints: &Hints) -> (Vec<Singer>, &'static str) {
        let found = |has: &dyn Fn(usize) -> bool| -> Vec<Singer> { Singer::ALL.into_iter().filter(|v| has(*v as usize)).collect() };
        // Both the names beside the song and the song's own: one may be in each.
        let (title, artist) = (fold(hints.title), format!("{} {}", fold(hints.artist), hints.artists.iter().map(|a| fold(a)).collect::<Vec<_>>().join(" ")));
        let said = words_of(hints.title);
        let full = |text: &str, v: usize| NAMES[v].iter().any(|n| text.contains(n));
        let by_name = found(&|v| full(&artist, v) || full(&title, v) || short(&said, v));
        if !by_name.is_empty() {
            return (by_name, "their name on it");
        }
        // The two of them by their short names together are nobody else.
        if (0..2).all(|v| said.iter().any(|w| SHORT[v].contains(&w.as_str()))) {
            return (BOTH.to_vec(), "their names in its title");
        }
        if let Some(who) = listed(hints) {
            return (who.to_vec(), "its title and artist");
        }
        let album = fold(hints.album);
        let playlist = words_of(hints.album).iter().any(|w| w == "playlist");
        let others = OTHERS.iter().any(|o| title.contains(o) || artist.contains(o));
        if !playlist && !others {
            let by_album = found(&|v| full(&album, v));
            if !by_album.is_empty() {
                return (by_album, "its album");
            }
        }
        (Vec::new(), "")
    }
}

/// Whether a title has a short name beside a word that says it is about a voice.
fn short(said: &[String], who: usize) -> bool {
    let names = SHORT[who];
    said.iter().enumerate().any(|(i, word)| {
        if names.contains(&word.as_str()) {
            let before = i > 0 && BEFORE.contains(&said[i - 1].as_str());
            return before || said.get(i + 1).is_some_and(|w| AFTER.contains(&w.as_str()));
        }
        // Without a space between them.
        names.iter().any(|n| word.strip_prefix(n).is_some_and(|rest| AFTER.contains(&rest)))
    })
}

/// Who sings one of the songs in the table.
fn listed(hints: &Hints) -> Option<&'static [Singer]> {
    let title = fold(bare(hints.title));
    let line = [hints.artist.to_string()];
    let split: Vec<String> = hints.artist.split([',', ';', '/', '&']).map(str::to_string).collect();
    let names: Vec<String> = hints.artists.iter().chain(&line).chain(&split).map(|n| fold(n)).collect();
    let song = |(makers, songs, _): &&(&[&str], &[&str], &[Singer])| makers.iter().any(|m| names.contains(&fold(m))) && (songs.is_empty() || songs.iter().any(|s| fold(s) == title));
    SONGS.iter().find(song).map(|s| s.2)
}

/// Whether a song is one they are not to be seen in: what is sung is mostly sex or blood.
/// `explicit` is what whoever published it says of it, which alone means no more than swearing.
pub fn sit_out(words: &str, explicit: bool) -> bool {
    let limit = if explicit { 4.0 } else { 6.0 };
    let text = format!(" {} ", words_of(words).join(" "));
    // The same word again says less each time.
    let much = |n: usize, w: f32| w * (n.min(4) as f32).sqrt();
    let heard = |list: &[(&str, f32)]| -> f32 { list.iter().map(|(word, w)| much(text.matches(&format!(" {word} ")).count(), *w)).sum() };
    let japanese: f32 = JAPANESE.iter().map(|(word, w)| much(words.matches(word).count(), *w)).sum();
    // A long song has more words of every kind.
    let long = (text.split(' ').count() as f32 / 420.0).clamp(1.0, 2.0);
    (heard(SEX).max(heard(BLOOD)) + japanese) / long >= limit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(title: &str, artist: &str, album: &str) -> Vec<Singer> {
        let artists: Vec<String> = artist.split(", ").map(str::to_string).collect();
        Singer::of(&Hints { title, artist, artists: &artists, album, ..Hints::default() }).0
    }

    #[test]
    fn knows_who_sings() {
        for (title, artist, album) in [
            ("A Song", "Somebody, Hatsune Miku", ""),
            ("A Song (feat. Hatsune Miku)", "Somebody", ""),
            ("ある歌 feat. 初音ミク", "だれか", ""),
            ("ある歌", "だれか, 初音ミク", ""),
            ("A Song (feat. Miku)", "Somebody", ""),
            ("A Song (Miku ver.)", "Somebody", ""),
            ("ある歌 (ミクver)", "だれか", ""),
            ("Miku", "Anamanaguchi", "Miku"),
            ("Hatsune Miku", "Some Rapper", ""),
            ("A Song", "cosMo@BousouP feat. Hatsune Miku", ""),
            ("A Song", "Somebody", "HATSUNE MIKU EXPO"),
            ("Rolling Girl", "wowaka", ""),
            ("Love Me, Love Me, Love Me", "Kikuo", "Kikuo Miku 3"),
        ] {
            assert_eq!(of(title, artist, album), [Singer::Miku], "{title} by {artist}");
        }
        for (title, artist, album) in [
            ("BIRDBRAIN (w/ OK Glass)", "Jamie Paige", ""),
            ("Birdbrain", "Jamie Paige, OK Glass", "Constant Companions"),
            ("Machine Love (feat. Kasane Teto)", "Jamie Paige", ""),
            ("オーバーライド", "吉田夜世", ""),
            ("ある歌 feat. 重音テトSV", "だれか", ""),
            ("Fukkireta", "LamazeP", ""),
            ("A Song (Teto SV)", "Somebody", ""),
        ] {
            assert_eq!(of(title, artist, album), [Singer::Teto], "{title} by {artist}");
        }
        for (title, artist) in [("A Song (feat. Hatsune Miku & Kasane Teto)", "Somebody"), ("A Song", "Somebody, 初音ミク, 重音テト"), ("A Song (feat. Kasane Teto)", "Somebody, Hatsune Miku"), ("メズマライザー", "サツキ"), ("Miku x Teto", "Somebody")] {
            assert_eq!(of(title, artist, ""), Singer::ALL, "{title} by {artist}");
        }
    }

    #[test]
    fn takes_nobody_else_for_them() {
        for (title, artist, album) in [
            // People and things that share a name with them.
            ("Fim de Semana no Rio", "Teto", ""),
            ("M4", "Teto, Matuê", "Previas"),
            ("Teto e Miragem", "Alguém", ""),
            ("Miku's Diary", "Somebody", ""),
            ("Tetris Theme", "Somebody", ""),
            ("テトリス", "だれか", ""),
            // Played by people, or sung by another of their kind.
            ("Senbonzakura", "Wagakki Band", ""),
            ("Melt", "Somebody", ""),
            ("A Song (feat. Kagamine Rin)", "Somebody", "Hatsune Miku and Friends"),
            ("A Song", "Somebody", "The Ultimate Hatsune Miku Playlist"),
            ("BIRDBRAIN", "Somebody Else", ""),
            ("", "", ""),
        ] {
            assert!(of(title, artist, album).is_empty(), "{title} by {artist}");
        }
    }

    #[test]
    fn they_sit_out_what_is_not_for_them() {
        // Swearing, a kiss, a knife in the heart: none of that keeps anybody off a stage.
        for (words, explicit) in [
            ("what the fuck is going on with this shit tonight, I don't give a fuck", true),
            ("kiss me under neon lights, my heart is bleeding, a knife in my back, you are killing me", false),
            ("I would kill for you, I would die for you, blood on the dance floor", true),
            ("愛して 殺して 血が出る", false),
            ("", true),
        ] {
            assert!(!sit_out(words, explicit), "{words}");
        }
        // Words of mine, no song's.
        for (words, explicit) in [
            ("sex sex all night, naked and moaning, horny for you", true),
            ("sex in the car, naked on the floor, she's moaning, pull down those panties", false),
            ("murder them all, dismember the corpse, slit every throat, behead the king, entrails on the floor", false),
            ("裸で喘ぐ 発情 性欲", false),
        ] {
            assert!(sit_out(words, explicit), "{words}");
        }
    }
}

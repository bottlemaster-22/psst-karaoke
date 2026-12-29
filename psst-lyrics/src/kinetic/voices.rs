//! Whose voice a song is sung with, when that is one of the virtual singers who have a body
//! here: then they are on stage for it.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use super::{
    genre::{family, fold, words_of, Genre},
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
#[rustfmt::skip]
const NAMES: [&[&str]; 2] = [
    &["hatsunemiku", "mikuhatsune", "初音ミク", "初音みく", "初音miku", "はつねみく", "ハツネミク", "初音未来", "初音未來", "하츠네미쿠", "хацунемику", "хацунэмику"],
    &["kasaneteto", "tetokasane", "重音テト", "重音てと", "重音teto", "かさねてと", "カサネテト", "카사네테토", "касанетето", "касанэтето"],
];

/// What they are called for short. People have these names too, so they only count where a list
/// says who sings, and there only beside something that tells of a voice of their kind.
const SHORT: [&[&str]; 2] = [&["miku", "ミク", "미쿠"], &["teto", "テト", "테토"]];

/// Words that say who sings comes next. "With" says so only where brackets or a dash begin.
const SINGS: &[&str] = &["feat", "ft", "featuring", "w", "vo", "vocal", "vocals", "cv", "歌", "唄", "ボーカル", "ヴォーカル"];

/// What only voices made by a machine have beside them, wherever it stands in a title.
const MADE: &[&str] = &[
    "sv", "synthv", "synthesizer v", "synth v", "utau", "vocaloid", "vocaloid2", "vocaloid3", "vocaloid4", "vocaloid5", "vocaloid6", "v4x", "cevio", "ボカロ", "ボーカロイド",
];
/// The same, one word at a time and only right beside a name: elsewhere they say other things.
const BANK: &[&str] = &["synthesizer", "synth", "v", "v2", "v3", "v4", "v5", "v6", "nt", "ai", "append"];
/// Words that say no more than that a name in a list is about a version.
const VERSION: &[&str] = &["ver", "version", "cover", "edition", "edit", "mix", "arrange", "solo", "版", "バージョン", "カバー"];

/// Others who sing like that. A song that names one of them and neither of the two is not theirs,
/// and beside one of them a short name is that of a voice.
#[rustfmt::skip]
const OTHERS: &[&str] = &[
    "kagamine", "鏡音", "megurine", "巡音", "gumi", "megpoid", "メグッポイド", "kaito", "meiko", "gackpo", "gackpoid", "がくぽ", "v flower", "vflower", "ci flower", "ia aria",
    "kafu", "可不", "yuzuki yukari", "結月ゆかり", "kizuna akari", "紲星あかり", "otomachi una", "音街ウナ", "zundamon", "ずんだもん", "adachi rei", "足立レイ", "akita neru", "亞北ネル",
    "亜北ネル", "yowane haku", "弱音ハク", "kaai yuki", "歌愛ユキ", "nekomura iroha", "猫村いろは", "tohoku kiritan", "東北きりたん", "momone momo", "桃音モモ", "namine ritsu", "波音リツ",
    "koharu rikka", "小春六花", "natsuki karin", "夏色花梨", "eleanor forte", "luo tianyi", "洛天依",
];
/// What they are called for short, which only counts in a list.
const OTHERS_SHORT: &[&str] = &["rin", "リン", "len", "レン", "luka", "ルカ", "ia", "flower", "una", "ウナ", "neru", "ネル", "グミ", "kiritan", "きりたん"];

/// Beside the name of a song: nobody sings this one, or whoever buys it does.
#[rustfmt::skip]
const UNSUNG: &[&str] = &[
    "instrumental", "inst", "karaoke", "off vocal", "backing track", "type beat", "originally performed by", "originally by", "made famous by", "in the style of", "tribute",
    "カラオケ", "インスト", "オフボーカル", "歌ってみた", "弾いてみた", "叩いてみた",
];
/// And played rather than sung, unless one of them is credited all the same.
#[rustfmt::skip]
const PLAYED: &[&str] = &[
    "piano", "pianist", "orchestra", "orchestral", "symphony", "symphonic", "philharmonic", "string quartet", "violin", "music box", "8 bit", "ピアノ", "オーケストラ", "交響",
    "シンフォニー", "オルゴール",
];
/// Somebody else sings a song that is known by its maker.
const COVERS: &[&str] = &["cover", "covered", "covers", "カバー", "歌ってみた"];

/// A rapper from Brazil is called Teto as well: whoever makes records with him, and what the
/// music of all of them is called.
const RAPPERS: &[&str] = &["Matuê", "WIU", "MC Cabelinho", "Cabelinho", "MC PH", "Brocasito", "Senndy", "Reid", "Ajax", "Borges", "Menor MC", "MC Vinny", "Earkid", "DJ Matt D"];
const RAP: &[&str] = &["trap", "rap", "hip hop", "drill", "funk", "brazilian", "brasileiro", "latin", "reggaeton", "pagode", "sertanejo"];
/// Words of the language he raps in.
const PORTUGUESE: &[&str] = &["nao", "voce", "pra", "minha", "meu", "ela", "eu", "uma", "quem", "tudo", "hoje", "nada", "esse", "essa", "porque", "quero", "tambem", "mais"];

const M: &[Singer] = &[Singer::Miku];
const T: &[Singer] = &[Singer::Teto];
const BOTH: &[Singer] = &[Singer::Miku, Singer::Teto];

/// Songs that do not always say who sings them: by whom they are, what they are called, and who
/// does. No names at all are everything they made.
#[rustfmt::skip]
const SONGS: &[(&[&str], &[&str], &[Singer])] = &[
    (&["Jamie Paige", "OK Glass"], &["BIRDBRAIN", "Machine Love"], T),
    (&["FLAVOR FOLEY"], &["Spoken For"], T),
    (&["FLAVOR FOLEY"], &["Static"], M),
    (&["LamazeP", "Lamaze-P", "ラマーズP"], &["Fukkireta", "吹っ切れた"], T),
    (&["LamazeP", "Lamaze-P", "ラマーズP"], &["Triple Baka", "トリプルバカ"], BOTH),
    (&["LamazeP", "Lamaze-P", "ラマーズP"], &["PoPiPo", "ぽっぴっぽー"], M),
    (&["Yoshida Yasei", "Yasei Yoshida", "吉田夜世"], &["Override", "オーバーライド", "Happy and End", "ハッピーアンドエンド"], T),
    (&["Sasuke Haraguchi", "Haraguchi Sasuke", "原口沙輔"], &["Hito Mania", "人マニア", "Igaku", "イガク"], T),
    (&["Masarada", "マサラダ"], &["Liar Dancer", "ライアーダンサー", "Chicchana Watashi", "ちっちゃな私"], T),
    (&["Hiiragi Magnetite", "柊マグネタイト"], &["Tetoris", "テトリス"], T),
    (&["Tokyo Manaka", "東京真中"], &["Brain Rot", "ブレインロット"], T),
    (&["Utsu-P", "鬱P"], &["gONE"], T),
    (&["32ki", "Satsuki", "サツキ"], &["Mesmerizer", "メズマライザー", "Obsolete Meat", "オブソミート"], BOTH),
    (&["TAK"], &["PPPP"], BOTH),
    (&["MIMI"], &["サイエンス"], T),
    (&["MIMI"], &["ぴょん"], BOTH),
    (&["Anamanaguchi"], &["Miku"], M),
    (&["SAWTOWNE"], &["M@GICAL☆CURE! LOVE ♥ SHOT!", "MAGICAL CURE! LOVE SHOT!", "Confessions of a Rotten Girl"], M),
    (&["ika", "ika_mo"], &["Miku Miku ni Shite Ageru", "Miku Miku ni Shite Ageru Shite Yanyo", "みくみくにしてあげる", "みくみくにしてあげる♪【してやんよ】"], M),
    (&["supercell", "ryo", "ryo (supercell)"], &["World is Mine", "ワールドイズマイン", "Melt", "メルト", "Love is War", "恋は戦争", "Black Rock Shooter", "ブラック★ロックシューター", "ODDS&ENDS", "Hajimete no Koi ga Owaru Toki", "初めての恋が終わる時", "Kocchi Muite Baby", "こっち向いて Baby"], M),
    (&["wowaka"], &["Rolling Girl", "ローリンガール", "Two-Faced Lovers", "裏表ラバーズ", "World's End Dancehall", "ワールズエンド・ダンスホール", "Unhappy Refrain", "アンハッピーリフレイン", "Unknown Mother-Goose", "アンノウン・マザーグース"], M),
    (&["Kurousa-P", "Kurousa", "黒うさP", "黒うさ", "WhiteFlame"], &["Senbonzakura", "千本桜"], M),
    (&["Otomania"], &["Ievan Polkka", "Ievan Polka"], M),
    (&["livetune", "kz", "kz (livetune)"], &["Tell Your World", "Packaged", "Last Night, Good Night", "Redial", "Hand in Hand"], M),
    (&["livetune", "kz", "kz (livetune)", "HachiojiP", "Hachioji P", "八王子P"], &["Weekender Girl"], M),
    (&["Mitchie M"], &["Freely Tomorrow", "Viva Happy", "ビバハピ", "Ageage Again", "アゲアゲアゲイン"], M),
    (&["sasakure.UK", "sasakure.‿UK", "DECO*27"], &["39"], M),
    (&["DECO*27"], &["Ghost Rule", "ゴーストルール", "Hibana", "ヒバナ", "The Vampire", "Vampire", "ヴァンパイア", "Rabbit Hole", "ラビットホール", "Cinderella", "シンデレラ", "Animal", "アニマル", "Salamander", "サラマンダー", "Monitoring", "モニタリング", "Cherry Pop", "チェリーポップ", "Telepathy", "テレパシ", "Otome Dissection", "乙女解剖", "Two Breaths Walking", "二息歩行", "Mousou Kanshou Daishou Renmei", "妄想感傷代償連盟", "Streaming Heart", "ストリーミングハート", "Android Girl", "アンドロイドガール", "Ai Kotoba", "愛言葉", "Ai Kotoba II", "愛言葉Ⅱ", "愛言葉II", "Ai Kotoba III", "愛言葉Ⅲ", "愛言葉III", "Ai Kotoba IV", "愛言葉Ⅳ", "愛言葉IV"], M),
    (&["PinocchioP", "ピノキオピー", "ピノキオP"], &["Don't Believe in T", "T氏の話を信じるな"], BOTH),
    (&["PinocchioP", "ピノキオピー", "ピノキオP"], &["God-ish", "神っぽいな", "Non-breath Oblige", "ノンブレス・オブリージュ", "Magical Girl and Chocolate", "魔法少女とチョコレゐト", "Slow Motion", "すろぉもぉしょん", "Reincarnation Apple", "転生林檎", "Anonymous M", "匿名M", "Common World Domination", "ありふれたせかいせいふく", "歌姫失格"], M),
    (&["Hachi", "ハチ"], &["Sand Planet", "砂の惑星", "Matryoshka", "マトリョシカ", "Clock Lock Works", "クロックロックワークス"], M),
    (&["40mP"], &["Love Trial", "恋愛裁判", "Karakuri Pierrot", "からくりピエロ"], M),
    (&["doriko"], &["Romeo and Cinderella", "ロミオとシンデレラ"], M),
    (&["Jin", "じん", "Jin (Shizen no Teki-P)", "じん(自然の敵P)"], &["Kagerou Daze", "カゲロウデイズ"], M),
    (&["syudou"], &["Bitter Choco Decoration", "ビターチョコデコレーション", "Jackpot Sad Girl", "ジャックポットサッドガール"], M),
    (&["Kairiki Bear", "かいりきベア"], &["Darling Dance", "ダーリンダンス"], M),
    (&["Mikito P", "みきとP"], &["Shoujo Rei", "少女レイ", "Sarishinohara", "サリシノハラ", "Shinzou Democracy", "心臓デモクラシー", "Sayoko", "小夜子", "39みゅーじっく!"], M),
    (&["Nayutalien", "Nayutan Seijin", "ナユタン星人"], &["Alien Alien", "エイリアンエイリアン", "Dance Robot Dance", "ダンスロボットダンス", "Taiyoukei Disco", "太陽系デスコ"], M),
    (&["n-buna", "ナブナ"], &["Yoake to Hotaru", "夜明けと蛍", "Umiyuri Kaiteitan", "ウミユリ海底譚"], M),
    (&["Harumaki Gohan", "はるまきごはん"], &["Melty Land Nightmare", "メルティランドナイトメア"], M),
    (&["Iyowa", "いよわ"], &["1000-nen Ikiteru", "Living Millennium", "1000年生きてる"], M),
    (&["Rusino", "ルシノ"], &["Looping the Rooms", "Loop the Room", "ループザルーム"], M),
    (&["Nakiso", "なきそ"], &["Imasugu Rinne", "いますぐ輪廻"], M),
    (&["Omoi"], &["Teo", "テオ", "Greenlights Serenade", "グリーンライツ・セレナーデ"], M),
    (&["sasakure.UK", "sasakure.‿UK"], &["Hello, Planet.", "*Hello, Planet."], M),
    (&["HachiojiP", "Hachioji P", "八王子P"], &["Gimme×Gimme", "Electric Love", "エレクトリック・ラブ", "Sweet Devil", "Blue Star", "ブルー・スター"], M),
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

    /// Who sings a song, and what told. Nobody when it is none of theirs. Their full names are
    /// trusted most, then what is said of who sings, then the table, then the album.
    pub fn of(hints: &Hints) -> (Vec<Singer>, &'static str) {
        let found = |has: &dyn Fn(usize) -> bool| -> Vec<Singer> { Singer::ALL.into_iter().filter(|v| has(*v as usize)).collect() };
        let bill = Bill::of(hints);
        if bill.unsung() {
            return (Vec::new(), "");
        }
        let by_name = found(&|v| bill.full(v) || bill.short(v));
        if !by_name.is_empty() {
            return (by_name, "their name on it");
        }
        if bill.another() {
            return (Vec::new(), "");
        }
        if let Some(who) = bill.listed() {
            return (who.to_vec(), "its title and artist");
        }
        let by_album = found(&|v| bill.album(v));
        let by = if by_album.is_empty() { "" } else { "its album" };
        (by_album, by)
    }
}

/// A name in a list without the words about voices and versions beside it, and whether one of
/// those says that it is a voice made by a machine.
struct Name {
    is: String,
    made: bool,
}

/// Names that stand together: in one pair of brackets, behind a dash, or behind a word that says
/// who sings.
#[derive(Default)]
struct List {
    /// Behind such a word.
    sings: bool,
    names: Vec<Name>,
}

/// A title or the name of an artist, taken apart.
struct Said {
    text: String,
    /// The same as [`fold`] leaves it.
    plain: String,
    /// The words of its own name and those of everything beside it, all with spaces around them.
    own: String,
    beside: String,
    /// The first is its own name.
    lists: Vec<List>,
}

/// Everything that says who is on a song.
struct Bill<'a> {
    hints: &'a Hints<'a>,
    title: Said,
    artists: Vec<Said>,
}

impl<'a> Bill<'a> {
    fn of(hints: &'a Hints<'a>) -> Self {
        let line = [hints.artist.to_string()];
        let artists = if hints.artists.is_empty() { &line[..] } else { hints.artists };
        Self { hints, title: Said::of(hints.title), artists: artists.iter().map(|a| Said::of(a)).collect() }
    }

    /// The title, then the artists.
    fn all(&self) -> impl Iterator<Item = &Said> {
        std::iter::once(&self.title).chain(&self.artists)
    }

    /// Every list beside the title and beside the artists.
    fn beside(&self) -> impl Iterator<Item = &List> {
        self.all().flat_map(|s| &s.lists[1..])
    }

    /// Whether one of these is said anywhere.
    fn tells(&self, what: &[&str]) -> bool {
        self.all().any(|s| tells(&s.own, what) || tells(&s.beside, what))
    }

    /// Whether one of the two is on it with the full name.
    fn full(&self, who: usize) -> bool {
        self.all().any(|s| full(&s.plain, who))
    }

    /// Whether nobody sings it, or whoever buys it does.
    fn unsung(&self) -> bool {
        // A song may itself be called "Piano", so its own name only counts with one of theirs in it.
        let theirs = (0..2).any(|who| full(&fold(&self.title.own), who));
        let is = |what: &[&str]| tells(&self.title.beside, what) || theirs && tells(&self.title.own, what) || self.artists.iter().any(|a| tells(&a.own, what) || tells(&a.beside, what));
        let credited = |who: usize| self.artists.iter().any(|a| full(&a.plain, who)) || self.beside().any(|l| l.sings && l.names.iter().any(|n| n.short(who) || full(&n.is, who)));
        is(UNSUNG) || is(PLAYED) && !(0..2).any(credited)
    }

    /// Whether another voice of their kind is on it.
    fn another(&self) -> bool {
        self.tells(OTHERS) || self.beside().any(|l| l.names.iter().any(|n| OTHERS_SHORT.contains(&n.is.as_str())))
    }

    /// Whether one of the two is on it with the short name, and not somebody else who has it too.
    fn short(&self, who: usize) -> bool {
        let named = |who: usize| self.all().flat_map(|s| &s.lists).any(|l| l.names.iter().any(|n| n.short(who)));
        if !named(who) {
            return false;
        }
        // The two of them together are nobody else.
        if named(1 - who) {
            return true;
        }
        let artist = self.artists.iter().any(|a| a.lists[0].names.iter().any(|n| n.short(who)));
        let listed = self.beside().any(|l| l.names.iter().any(|n| n.short(who)));
        let alone = self.beside().any(|l| l.names.len() == 1 && l.names[0].short(who));
        (artist || listed) && self.voices(who) || alone && !self.person(who)
    }

    /// Whether anything speaks of voices of their kind.
    fn voices(&self, who: usize) -> bool {
        let made = |l: &List| l.names.iter().any(|n| n.short(who) && n.made);
        self.full(1 - who)
            || self.another()
            || self.tells(MADE)
            || self.beside().any(made)
            || self.hints.genres.iter().any(|g| tells(&spaced(g), MADE))
            || self.artists.iter().any(|a| family(&a.text) == Some(Genre::Vocaloid))
    }

    /// Whether anything speaks for a person who has the same short name.
    fn person(&self, who: usize) -> bool {
        let teto = who == Singer::Teto as usize;
        // An artist who is called that, or has it for a first name.
        let namesake = |a: &Said| a.own.split(' ').any(|w| SHORT[who].contains(&w)) && (teto || a.own.split_whitespace().count() > 1);
        self.artists.iter().any(namesake) || teto && self.raps()
    }

    /// Whether it is music, or in a language, that the rapper who is called Teto makes records in.
    fn raps(&self) -> bool {
        let family = |a: &Said| matches!(family(&a.text), Some(Genre::Trap | Genre::Boombap | Genre::Phonk | Genre::Latin | Genre::Soul));
        let artist = |a: &Said| tells(&a.own, &["mc"]) || RAPPERS.iter().any(|r| fold(r) == a.plain) || family(a);
        let sung = words_of(self.hints.words);
        let portuguese = PORTUGUESE.iter().filter(|p| sung.iter().any(|w| w == *p)).count();
        self.artists.iter().any(artist) || self.hints.genres.iter().any(|g| tells(&spaced(g), RAP)) || portuguese > 3
    }

    /// Who sings it, when it is one of the songs in the table. Everybody on it has to be one of
    /// those who made it: anybody else may well be who sings.
    fn listed(&self) -> Option<&'static [Singer]> {
        if tells(&self.title.beside, COVERS) {
            return None;
        }
        let names = [fold(bare(&self.title.text)), fold(&self.title.own), self.title.plain.clone()];
        let remix = tells(&self.title.beside, &["remix"]);
        let song = |(makers, songs, _): &&(&[&str], &[&str], &[Singer])| {
            let makers: Vec<String> = makers.iter().map(|m| fold(m)).collect();
            let made = |a: &Said| makers.contains(&a.plain) || a.text.split([',', ';', '/', '&']).all(|a| makers.contains(&fold(a)));
            let by_them = if remix { self.artists.iter().any(made) } else { self.artists.iter().all(made) };
            by_them && self.title.lists.iter().all(|l| !l.sings || l.names.iter().all(|n| makers.contains(&n.is))) && (songs.is_empty() || songs.iter().any(|s| names.contains(&fold(s))))
        };
        SONGS.iter().find(song).map(|s| s.2)
    }

    /// Whether the record it is on is named after one of them, and nobody else is said to sing it.
    fn album(&self, who: usize) -> bool {
        let album = Said::of(self.hints.album);
        let mixed = [UNSUNG, PLAYED, &["playlist"]].iter().any(|what| tells(&album.own, what) || tells(&album.beside, what));
        full(&album.plain, who) && !mixed && !self.title.lists.iter().any(|l| l.sings)
    }
}

impl Said {
    fn of(text: &str) -> Self {
        let text = widen(text).into_owned();
        let all: Vec<char> = text.chars().collect();
        let blank = |i: usize| all.get(i).is_none_or(|c| c.is_whitespace());
        // A new line where something else begins, a comma between two names.
        let mut marks = String::with_capacity(text.len());
        for (i, &c) in all.iter().enumerate() {
            // Inside a word a dash is a part of it, and "w/" is a word of its own.
            let apart = i == 0 || blank(i - 1) || blank(i + 1);
            let with = c == '/' && i > 0 && matches!(all[i - 1], 'w' | 'W') && (i == 1 || !all[i - 2].is_alphanumeric());
            marks.push(match c {
                _ if with => ' ',
                '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '【' | '】' | '「' | '」' | '『' | '』' | '〈' | '〉' | '《' | '》' | '~' | '〜' | '|' => '\n',
                '-' | '–' | '—' | '−' | '/' if apart => '\n',
                ',' | '、' | '/' | '&' | '+' | '×' | '・' | ';' => ',',
                c if c.is_alphanumeric() => c,
                _ => ' ',
            });
        }
        let mut said = Self { plain: fold(&text), text, own: " ".to_string(), beside: " ".to_string(), lists: Vec::new() };
        for part in marks.split('\n') {
            let (mut list, mut name, mut first) = (List::default(), Vec::new(), true);
            for names in part.split(',') {
                list.add(&mut name);
                for word in names.split_whitespace().map(fold) {
                    let own = said.lists.is_empty();
                    let words = if own { &mut said.own } else { &mut said.beside };
                    words.push_str(&word);
                    words.push(' ');
                    if SINGS.contains(&word.as_str()) || first && !own && word == "with" {
                        list.add(&mut name);
                        said.lists.push(std::mem::take(&mut list));
                        list.sings = true;
                    } else if matches!(word.as_str(), "x" | "and" | "vs" | "with") {
                        list.add(&mut name);
                    } else {
                        name.push(word);
                    }
                    first = false;
                }
            }
            list.add(&mut name);
            said.lists.push(list);
        }
        said
    }
}

impl List {
    /// Adds the name these words are, if there are any, and leaves none.
    fn add(&mut self, words: &mut Vec<String>) {
        if words.is_empty() {
            return;
        }
        let mut name = Name { is: String::new(), made: false };
        for word in words.drain(..) {
            let bank = MADE.contains(&word.as_str()) || BANK.contains(&word.as_str());
            name.made |= bank;
            if !bank && !VERSION.contains(&word.as_str()) {
                name.is.push_str(&word);
            }
        }
        // Without a space between them: "テトSV", "ミクver".
        let known = SHORT.iter().copied().flatten().chain(OTHERS_SHORT);
        if let Some(rest) = known.filter_map(|n| name.is.strip_prefix(n)).find(|r| MADE.contains(r) || BANK.contains(r) || VERSION.contains(r)) {
            name.made |= !VERSION.contains(&rest);
            name.is.truncate(name.is.len() - rest.len());
        }
        self.names.push(name);
    }
}

impl Name {
    /// Whether it is the short name of one of the two.
    fn short(&self, who: usize) -> bool {
        SHORT[who].contains(&self.is.as_str())
    }
}

/// Whether a text as [`fold`] leaves it has one of the two in it with the full name.
fn full(plain: &str, who: usize) -> bool {
    NAMES[who].iter().any(|n| plain.contains(n))
}

/// A text as small words with spaces around them.
fn spaced(text: &str) -> String {
    format!(" {} ", words_of(text).join(" "))
}

/// Whether one of these is among the words of a text with spaces around them. Japanese has no
/// spaces to tell words by.
fn tells(text: &str, what: &[&str]) -> bool {
    let word = |at: usize, w: &str| text[..at].ends_with(' ') && text[at + w.len()..].starts_with(' ');
    what.iter().any(|w| if w.is_ascii() { text.match_indices(w).any(|(at, _)| word(at, w)) } else { text.contains(w) })
}

/// A text with its narrow and wide letters as the usual ones: "ﾐｸ" as "ミク", "ＳＶ" as "SV".
fn widen(text: &str) -> Cow<'_, str> {
    // The narrow ones in their order.
    const KANA: &str = "。「」、・ヲァィゥェォャュョッーアイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン゛゜";
    if !text.chars().any(|c| matches!(c, '\u{3000}' | '\u{ff01}'..='\u{ff9f}')) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let wide = match c {
            '\u{3000}' => ' ',
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
            '\u{ff61}'..='\u{ff9f}' => KANA.chars().nth(c as usize - 0xff61).unwrap_or(c),
            _ => c,
        };
        // The two marks that change a letter stand behind it there.
        let changed = match (wide, out.chars().last()) {
            ('゛', Some('ウ')) => Some('ヴ'),
            ('゛', Some(l @ ('カ'..='ト' | 'ハ'..='ホ'))) => char::from_u32(l as u32 + 1),
            ('゜', Some(l @ 'ハ'..='ホ')) => char::from_u32(l as u32 + 2),
            _ => None,
        };
        if changed.is_some() {
            out.pop();
        }
        out.push(changed.unwrap_or(wide));
    }
    Cow::Owned(out)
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
        with(title, artist, album, &[], "")
    }

    fn with(title: &str, artist: &str, album: &str, genres: &[&str], words: &str) -> Vec<Singer> {
        let artists: Vec<String> = artist.split(", ").map(str::to_string).collect();
        let genres: Vec<String> = genres.iter().map(|g| g.to_string()).collect();
        Singer::of(&Hints { title, artist, artists: &artists, album, genres: &genres, words, ..Hints::default() }).0
    }

    #[test]
    fn knows_who_sings() {
        for (title, artist, album) in [
            ("A Song", "Somebody, Hatsune Miku", ""),
            ("A Song (feat. Hatsune Miku)", "Somebody", ""),
            ("A Song [ft. HATSUNE  MIKU]", "Somebody", ""),
            ("A Song (feat. Miku Hatsune)", "Somebody", ""),
            ("ある歌 feat. 初音ミク", "だれか", ""),
            ("ある歌 (feat. 初音 ミク)", "だれか", ""),
            ("ある歌 / 初音ミク", "だれか", ""),
            ("ある歌", "だれか, 初音ミク", ""),
            ("A Song (feat. Miku)", "Somebody", ""),
            ("A Song (Miku ver.)", "Somebody", ""),
            ("ある歌 (ミクver)", "だれか", ""),
            ("Miku", "Anamanaguchi", "Miku"),
            ("Miku - Live", "Anamanaguchi", "Miku"),
            ("Hatsune Miku", "Some Rapper", ""),
            ("A Song", "cosMo@BousouP feat. Hatsune Miku", ""),
            ("A Song", "Somebody", "HATSUNE MIKU EXPO"),
            ("Rolling Girl", "wowaka", ""),
            ("Love Me, Love Me, Love Me", "Kikuo", "Kikuo Miku 3"),
            ("Coin Locker Baby", "MARETU", ""),
            ("Telepathy", "DECO*27", ""),
            ("ヒバナ -Reloaded-", "DECO*27", ""),
            ("Rabbit Hole (Somebody Remix)", "DECO*27, Somebody", ""),
            ("39", "sasakure.UK, DECO*27", ""),
            ("みくみくにしてあげる♪【してやんよ】", "ika_mo", ""),
        ] {
            assert_eq!(of(title, artist, album), [Singer::Miku], "{title} by {artist}");
        }
        for (title, artist, album) in [
            ("BIRDBRAIN (w/ OK Glass)", "Jamie Paige", ""),
            ("Birdbrain", "Jamie Paige, OK Glass", "Constant Companions"),
            ("Machine Love (feat. Kasane Teto)", "Jamie Paige", ""),
            ("Machine Love - Sped Up", "Jamie Paige", ""),
            ("オーバーライド", "吉田夜世", ""),
            ("ある歌 feat. 重音テトSV", "だれか", ""),
            ("Fukkireta", "LamazeP", ""),
            ("A Song (Teto SV)", "Somebody", ""),
        ] {
            assert_eq!(of(title, artist, album), [Singer::Teto], "{title} by {artist}");
        }
        for (title, artist) in [
            ("A Song (feat. Hatsune Miku & Kasane Teto)", "Somebody"),
            ("A Song", "Somebody, 初音ミク, 重音テト"),
            ("A Song (feat. Kasane Teto)", "Somebody, Hatsune Miku"),
            ("メズマライザー", "サツキ"),
            ("Miku x Teto", "Somebody"),
            ("A Song (feat. Miku & Teto)", "Somebody"),
            ("A Song (feat. Miku and Kasane Teto)", "Somebody"),
            ("A Song (Miku/Teto ver.)", "Somebody"),
            ("ある歌 feat. ミク, テト", "だれか"),
            ("ある歌 feat. ﾐｸ・ﾃﾄ", "だれか"),
        ] {
            assert_eq!(of(title, artist, ""), Singer::ALL, "{title} by {artist}");
        }
    }

    #[test]
    fn a_short_name_counts_beside_a_voice_of_their_kind() {
        for title in [
            "A Song (V4X Miku)",
            "A Song (MIKU V4X)",
            "A Song (Vocaloid Miku)",
            "A Song (Miku Append)",
            "A Song (Miku NT)",
            "A Song - Miku Mix",
            "A Song (Miku & Rin)",
            "A Song (feat. Rin & Miku)",
            "A Song feat. Luka, Miku",
            "A Song (feat. Miku, GUMI)",
            "A Song (feat. Miku & Somebody) [VOCALOID ver.]",
            "ある歌 (feat. ﾐｸ)",
            "ある歌 feat.ミク＆リン",
            "ある歌 / ミク",
            "ある歌 ～ミクver.～",
        ] {
            assert_eq!(of(title, "Somebody", ""), [Singer::Miku], "{title}");
        }
        for title in ["A Song (SynthV Teto)", "A Song (Teto Synthesizer V)", "A Song (UTAU Teto)", "A Song (feat. Gumi & Teto)", "A Song (w/ Teto)", "A Song (feat. TETO)", "ある歌 (テトSV)", "ある歌 Vo.テト"] {
            assert_eq!(of(title, "Somebody", ""), [Singer::Teto], "{title}");
        }
        // Its artists may be known for such songs, by the table or by what their music is called.
        assert_eq!(of("A Song (feat. Miku & Somebody)", "DECO*27", ""), [Singer::Miku]);
        assert_eq!(of("A Song", "DECO*27, Miku", ""), [Singer::Miku]);
        assert_eq!(with("A Song (feat. Teto & Somebody)", "Somebody Else", "", &["j-pop", "vocaloid"], ""), [Singer::Teto]);
        assert!(of("A Song (feat. Teto & Somebody)", "Somebody Else", "").is_empty());
    }

    #[test]
    fn takes_nobody_else_for_them() {
        for (title, artist, album) in [
            // People and things that share a name with them.
            ("Fim de Semana no Rio", "Teto", ""),
            ("M4", "Teto, Matuê", "Previas"),
            ("M4 (feat. Teto)", "Matuê", ""),
            ("M4 (feat. Teto)", "Matuê, Teto", ""),
            ("Vampiro (feat. Teto & WIU)", "Matuê", ""),
            ("A Song (with Teto)", "WIU", ""),
            ("Uma Coisa (part. Teto)", "MC Alguém", ""),
            ("A Song (feat. Teto)", "MC Alguém", ""),
            ("A Song (feat. Teto Preto)", "Alguém", ""),
            ("A Song (feat. Teto)", "Travis Scott", ""),
            ("MAGIC (feat. Matuê)", "Teto", ""),
            ("Teto e Miragem", "Alguém", ""),
            ("Dancing with Teto", "Alguém", ""),
            ("Miku's Diary", "Somebody", ""),
            ("A Song (feat. Miku Ito)", "Somebody", ""),
            ("A Song (feat. Miku Nakamura)", "Somebody", ""),
            ("A Song (feat. Miku)", "Miku Ito, Somebody", ""),
            ("A Song (Miku ver.)", "Nakano Miku", ""),
            ("Miku", "Miku Ito", ""),
            ("A Song", "Miku", ""),
            ("A Song", "Somebody, Teto", ""),
            ("Tetris Theme", "Somebody", ""),
            ("テトリス", "だれか", ""),
            // Played by people, or sung by another of their kind.
            ("Senbonzakura", "Wagakki Band", ""),
            ("Melt", "Somebody", ""),
            ("BIRDBRAIN", "Somebody Else", ""),
            ("A Song (feat. Kagamine Rin)", "Somebody", "Hatsune Miku and Friends"),
            ("A Song (Rin & Len ver.)", "Somebody", "Hatsune Miku and Friends"),
            ("A Song (feat. Somebody Else)", "Somebody", "Hatsune Miku and Friends"),
            ("A Song", "Somebody", "The Ultimate Hatsune Miku Playlist"),
            ("", "", ""),
        ] {
            assert!(of(title, artist, album).is_empty(), "{title} by {artist}");
        }
        // Nothing but what he raps in, or what his music is called, says who this one is.
        assert!(with("A Song (feat. Teto)", "Alguém", "", &[], "eu não vou, minha voz é pra você, ela quer tudo hoje").is_empty());
        assert!(with("A Song (feat. Teto)", "Alguém", "", &["brazilian trap"], "").is_empty());
        assert_eq!(with("A Song (feat. Teto)", "Somebody", "", &["electronica"], "sing to the moon tonight"), [Singer::Teto]);
    }

    #[test]
    fn the_table_gives_way_to_what_the_song_says() {
        for (title, artist) in [
            ("Mind Brand (feat. GUMI)", "MARETU"),
            ("Darling (feat. Kagamine Rin)", "Kikuo"),
            ("Cinderella (feat. Rin)", "DECO*27"),
            ("シンデレラ (リンver.)", "DECO*27"),
            ("Kagerou Daze (feat. IA)", "Jin"),
            ("Matryoshka (feat. GUMI)", "Hachi"),
            ("Vampire (Zundamon ver.)", "DECO*27"),
            ("Vampire (Cover)", "DECO*27"),
            ("Vampire (self cover)", "DECO*27"),
            ("Vampire (feat. Somebody)", "DECO*27"),
            ("World is Mine", "ryo, Nagi Yanagi"),
            ("Love is War", "supercell, Kasane Somebody"),
        ] {
            assert!(of(title, artist, "").is_empty(), "{title} by {artist}");
        }
        assert_eq!(of("Matryoshka (feat. Hatsune Miku, GUMI)", "Hachi", ""), [Singer::Miku]);
        assert_eq!(of("Mesmerizer (feat. Hatsune Miku & Kasane Teto)", "32ki", ""), Singer::ALL);
    }

    #[test]
    fn nobody_sings_what_is_only_played() {
        for (title, artist, album) in [
            ("Senbonzakura (Hatsune Miku Piano Cover)", "Pianist Person", ""),
            ("World is Mine (Hatsune Miku) - Piano Version", "Pianist Person", ""),
            ("World is Mine (Music Box)", "ryo (supercell)", ""),
            ("千本桜 (初音ミク) - Orchestra Instrumental", "Some Orchestra", ""),
            ("千本桜 / 初音ミク", "Some Orchestra", ""),
            ("千本桜 / 初音ミク (オルゴール)", "だれか", ""),
            ("【歌ってみた】 千本桜 / 初音ミク", "だれか", ""),
            ("A Song (Originally Performed by Hatsune Miku)", "Karaoke Crew", ""),
            ("A Song (In the Style of Hatsune Miku) [Karaoke]", "Karaoke Crew", ""),
            ("A Song (feat. Hatsune Miku) [Instrumental]", "Somebody", ""),
            ("ある歌 feat. 初音ミク (off vocal)", "だれか", ""),
            ("Hatsune Miku Type Beat", "Beat Maker", ""),
            ("Rolling Girl (Instrumental)", "wowaka", ""),
            ("A Song", "Somebody", "Hatsune Miku Piano Collection"),
        ] {
            assert!(of(title, artist, album).is_empty(), "{title} by {artist}");
        }
        // Unless they are said to sing it, or the song is only called that.
        for (title, artist) in [("A Song (Piano ver.) [feat. Hatsune Miku]", "Somebody"), ("A Song - Orchestra Version", "Somebody, Hatsune Miku"), ("Piano Lesson (Hatsune Miku ver.)", "Somebody"), ("Karaoke Night (feat. Hatsune Miku)", "Somebody")] {
            assert_eq!(of(title, artist, ""), [Singer::Miku], "{title} by {artist}");
        }
    }

    #[test]
    fn narrow_and_wide_letters_are_the_same() {
        for (from, to) in [("ﾐｸ", "ミク"), ("ﾃﾄ", "テト"), ("ﾊﾞｯﾌﾟ ｳﾞｫ", "バップ ヴォ"), ("ＳＶ　（ｖ４ｘ）", "SV (v4x)"), ("Miku", "Miku"), ("･｡ﾝﾜ", "・。ンワ")] {
            assert_eq!(widen(from), to);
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

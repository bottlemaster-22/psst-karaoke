//! The language of a song, as far as setting its words goes: where a line written without
//! spaces comes apart, which of its words are small, and what a word is in English, the one
//! language the director's word lists are in.
//!
//! Japanese, Chinese and Thai come apart where BudouX (https://github.com/google/budoux,
//! Apache License 2.0; its models are in `assets/budoux`) finds the end of a phrase: it scores
//! every place between two characters by the characters round it.

use std::{
    collections::{HashMap, HashSet},
    sync::OnceLock,
};

use serde::{Deserialize, Serialize};

use crate::kinetic::{film::Tie, lexicon};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tongue {
    /// English, and whatever isn't known to be another.
    #[default]
    English,
    Spanish,
    Portuguese,
    French,
    German,
    Italian,
    Russian,
    Japanese,
    Korean,
    /// Chinese in simplified characters.
    Chinese,
    /// Chinese in traditional ones.
    Traditional,
    Thai,
}

/// What `tongues.txt` has for one language.
#[derive(Default)]
struct Words {
    small: HashSet<&'static str>,
    calls: HashSet<&'static str>,
    /// I, me and my.
    me: HashSet<&'static str>,
    /// Spelled like an English word and not the same.
    other: HashSet<&'static str>,
    /// Words, and beginnings of words, with what they are in English.
    whole: HashMap<&'static str, &'static str>,
    stems: HashMap<&'static str, &'static str>,
}

fn lists() -> &'static HashMap<Tongue, Words> {
    static LISTS: OnceLock<HashMap<Tongue, Words>> = OnceLock::new();
    LISTS.get_or_init(|| {
        let mut all: HashMap<Tongue, Words> = HashMap::new();
        let mut on = Tongue::English;
        for line in include_str!("tongues.txt").lines() {
            let line = line.trim();
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                on = Tongue::named(name).unwrap_or_else(|| panic!("tongues.txt: no language {name}"));
                continue;
            }
            let Some((head, rest)) = line.split_once(' ').filter(|_| !line.starts_with('#')) else { continue };
            let words = all.entry(on).or_default();
            for word in rest.split_whitespace() {
                match head {
                    "small" => {
                        words.small.insert(word);
                    }
                    "calls" => {
                        words.calls.insert(word);
                    }
                    "me" => {
                        words.me.insert(word);
                    }
                    "other" => {
                        words.other.insert(word);
                    }
                    _ => {
                        match word.strip_suffix('*') {
                            Some(stem) => words.stems.entry(stem).or_insert(head),
                            None => words.whole.entry(word).or_insert(head),
                        };
                    }
                }
            }
        }
        all
    })
}

impl Tongue {
    const KNOWN: [(Tongue, &'static str); 10] = [
        (Tongue::Spanish, "Spanish"),
        (Tongue::Portuguese, "Portuguese"),
        (Tongue::French, "French"),
        (Tongue::German, "German"),
        (Tongue::Italian, "Italian"),
        (Tongue::Russian, "Russian"),
        (Tongue::Japanese, "Japanese"),
        (Tongue::Korean, "Korean"),
        (Tongue::Chinese, "Chinese"),
        (Tongue::Thai, "Thai"),
    ];

    fn named(name: &str) -> Option<Self> {
        Self::KNOWN.iter().find(|(_, n)| *n == name).map(|(t, _)| *t)
    }

    fn words(self) -> Option<&'static Words> {
        lists().get(&if self == Tongue::Traditional { Tongue::Chinese } else { self })
    }

    /// The language most of `lines` are in: by its letters where they give it away, by its
    /// commonest words where they don't.
    pub fn of<'a>(lines: impl IntoIterator<Item = &'a str>) -> Self {
        let mut letters = 0usize;
        // Kana, Han, Hangul, Thai, Cyrillic.
        let mut by = [0usize; 5];
        let (mut old, mut new) = (0usize, 0usize);
        let mut ukrainian = false;
        let mut total = 0usize;
        const LATIN: [Tongue; 6] = [Tongue::English, Tongue::Spanish, Tongue::Portuguese, Tongue::French, Tongue::German, Tongue::Italian];
        let mut hits = [0usize; 6];
        for line in lines {
            for c in line.chars().filter(|c| c.is_alphabetic()) {
                letters += 1;
                match c {
                    '\u{3040}'..='\u{30ff}' => by[0] += 1,
                    '\u{ac00}'..='\u{d7a3}' | '\u{1100}'..='\u{11ff}' => by[2] += 1,
                    '\u{0e00}'..='\u{0e7f}' => by[3] += 1,
                    '\u{0400}'..='\u{04ff}' => {
                        by[4] += 1;
                        ukrainian |= "іїєґІЇЄҐ".contains(c);
                    }
                    _ if han(c) => {
                        by[1] += 1;
                        match simpler(c) {
                            Some(_) => old += 1,
                            None => new += SIMPLER.chars().skip(1).step_by(3).any(|s| s == c) as usize,
                        }
                    }
                    _ => {}
                }
            }
            for word in line.split_whitespace() {
                let word = lexicon::bare(word);
                if word.is_empty() || !word.chars().any(char::is_alphabetic) {
                    continue;
                }
                total += 1;
                for (k, tongue) in LATIN.iter().enumerate() {
                    hits[k] += match tongue.words() {
                        Some(w) => w.small.contains(word.as_str()),
                        None => lexicon::is_stopword(&word),
                    } as usize;
                }
            }
        }
        let many = |k: usize| by[k] * 8 > letters;
        if by[0] * 12 > letters {
            return Tongue::Japanese;
        }
        if many(2) {
            return Tongue::Korean;
        }
        if many(1) {
            return if old > new { Tongue::Traditional } else { Tongue::Chinese };
        }
        if many(3) {
            return Tongue::Thai;
        }
        if many(4) {
            return if ukrainian { Tongue::English } else { Tongue::Russian };
        }
        let best = (0..LATIN.len()).max_by_key(|&k| (hits[k], LATIN.len() - k)).unwrap_or(0);
        if best > 0 && hits[best] * 5 >= total && hits[best] * 4 > hits[0] * 5 {
            LATIN[best]
        } else {
            Tongue::English
        }
    }

    /// The language of a name, where its letters say it: a few words are too little to go by.
    pub fn named_in(name: &str) -> Self {
        let tongue = Self::of([name]);
        if name.chars().any(|c| c as u32 >= 0x400 && c.is_alphabetic()) {
            tongue
        } else {
            Tongue::English
        }
    }

    /// What `word` is in English, if it is one of those the director knows.
    pub fn english(self, word: &str) -> Option<&'static str> {
        let words = self.words()?;
        let mut word = lexicon::bare(word);
        if self == Tongue::Traditional {
            word = word.chars().map(|c| simpler(c).unwrap_or(c)).collect();
        }
        if words.small.contains(word.as_str()) {
            return None;
        }
        words.whole.get(word.as_str()).copied().or_else(|| {
            let ends = word.char_indices().map(|(i, c)| i + c.len_utf8()).collect::<Vec<_>>();
            ends.iter().rev().find_map(|&end| words.stems.get(&word[..end]).copied())
        })
    }

    /// The word to ask the director's lists about: what `word` is in English, or itself.
    /// Empty where it only looks like an English one, as "die" and "war" do in German.
    pub fn key(self, word: &str) -> &str {
        let Some(words) = self.words() else { return word };
        if let Some(english) = self.english(word) {
            return english;
        }
        let bare = lexicon::bare(word);
        if words.small.contains(bare.as_str()) || words.other.contains(bare.as_str()) {
            ""
        } else {
            word
        }
    }

    /// Whether `word` joins others rather than saying something itself.
    pub fn small(self, word: &str) -> bool {
        let Some(words) = self.words() else { return lexicon::is_stopword(word) };
        let bare = lexicon::bare(word);
        // Songs have English in between, too.
        words.small.contains(bare.as_str()) || lexicon::is_stopword(word) && !words.other.contains(bare.as_str()) && self.english(word).is_none()
    }

    /// Whether `word` is thrown in rather than sung.
    pub fn call(self, word: &str) -> bool {
        match self.words() {
            None => lexicon::is_adlib(word),
            Some(w) => {
                let bare = lexicon::bare(word);
                w.calls.contains(bare.as_str()) || lexicon::is_adlib(word) && !w.small.contains(bare.as_str()) && !w.other.contains(bare.as_str())
            }
        }
    }

    /// Whether the singer speaks of themself with `word`.
    pub fn me(self, word: &str) -> bool {
        let bare = lexicon::bare(word);
        match self.words() {
            None => matches!(bare.as_str(), "i" | "i'm" | "im" | "my" | "me" | "myself" | "mine" | "i've" | "i'd" | "i'll"),
            Some(w) => w.me.contains(bare.as_str()),
        }
    }

    /// `text` as the words it is set in, each with how it follows the one before. A particle
    /// right after a space goes with the word before that, as in 3 で飛ぶ.
    pub fn split(self, text: &str) -> Vec<(&str, Tie)> {
        let mut out = Vec::new();
        for token in text.split_whitespace() {
            for (k, (part, trails)) in self.parts(token).into_iter().enumerate() {
                let tie = match k {
                    _ if trails => Tie::Tail,
                    0 => Tie::Free,
                    _ => Tie::Joined,
                };
                out.push((part, tie));
            }
        }
        out
    }

    /// Where rows of `text` may start, in bytes, in scripts that may by rule be cut after any
    /// character: where a phrase does, and in Korean where a word does. `None` for the rest,
    /// which has spaces to go by.
    pub fn rows(self, text: &str) -> Option<Vec<usize>> {
        if !text.chars().any(|c| unspaced(c) || matches!(c, '\u{ac00}'..='\u{d7a3}')) {
            return None;
        }
        let parts = self.split(text);
        let mut starts: Vec<usize> = parts.iter().filter(|(_, tie)| *tie != Tie::Tail).map(|(part, _)| part.as_ptr() as usize - text.as_ptr() as usize).collect();
        *starts.first_mut()? = 0;
        Some(starts)
    }

    /// Takes a stretch of text without spaces apart into the words it is set in. Each comes
    /// with whether it belongs to the one before it, as の does in 夜の.
    pub fn parts(self, token: &str) -> Vec<(&str, bool)> {
        if !token.chars().any(unspaced) {
            return vec![(token, false)];
        }
        let kana = token.chars().any(|c| matches!(c, '\u{3040}'..='\u{30ff}'));
        let thai = token.chars().any(|c| matches!(c, '\u{0e00}'..='\u{0e7f}'));
        let japanese = kana || self == Tongue::Japanese;
        let model = if japanese {
            Phrases::Japanese
        } else if thai {
            Phrases::Thai
        } else if self == Tongue::Traditional {
            Phrases::Traditional
        } else {
            Phrases::Chinese
        };
        let mut cuts = model.breaks(token);
        // Latin words in between stand by themselves; a number stays with what it counts.
        let chars: Vec<(usize, char)> = token.char_indices().collect();
        for pair in chars.windows(2) {
            let latin = |c: char| c.is_alphabetic() && (c as u32) < 0x250;
            if latin(pair[0].1) != latin(pair[1].1) && pair[0].1.is_alphanumeric() && pair[1].1.is_alphanumeric() {
                cuts.push(pair[1].0);
            }
        }
        cuts.push(0);
        cuts.push(token.len());
        cuts.sort_unstable();
        cuts.dedup();
        if japanese {
            mend(token, &mut cuts);
        }
        let mut parts: Vec<(&str, bool)> = Vec::new();
        let mut from = 0;
        for w in cuts.windows(2) {
            let part = &token[from..w[1]];
            // Signs go with the word they stand by.
            if !part.chars().any(char::is_alphanumeric) {
                if w[1] == token.len() {
                    if let Some((last, _)) = parts.last_mut() {
                        let start = last.as_ptr() as usize - token.as_ptr() as usize;
                        *last = &token[start..];
                    }
                }
                continue;
            }
            from = w[1];
            match particle(part).filter(|_| japanese) {
                Some(0) => parts.push((part, !parts.is_empty() || trailing(part))),
                Some(at) => parts.extend([(&part[..at], false), (&part[at..], true)]),
                None => parts.push((part, false)),
            }
        }
        if !japanese {
            // The models are finer than words are: those known are put together again.
            if let Some(words) = self.words().or_else(|| Tongue::Chinese.words()) {
                let mut k = 0;
                while k + 1 < parts.len() {
                    let start = parts[k].0.as_ptr() as usize - token.as_ptr() as usize;
                    let end = |n: usize| parts[n].0.as_ptr() as usize - token.as_ptr() as usize + parts[n].0.len();
                    let known = |n: usize| words.whole.contains_key(lexicon::bare(&token[start..end(n)]).as_str());
                    if let Some(n) = (k + 1..(k + 3).min(parts.len())).rev().find(|&n| known(n)) {
                        parts[k].0 = &token[start..end(n)];
                        parts.drain(k + 1..=n);
                    }
                    k += 1;
                }
            }
            for (part, tail) in parts.iter_mut().skip(1) {
                *tail = "的了着著过過吗嗎呢吧啊里裡裏们們".contains(*part);
            }
        }
        if parts.is_empty() {
            parts.push((token, false));
        }
        parts
    }
}

/// Where a phrase of Japanese comes apart into its word and the particle at its end: 夜|の,
/// ネオン|が. Right at its start when it is nothing but one. Endings of verbs stay: 揺れて.
fn particle(phrase: &str) -> Option<usize> {
    const PARTICLES: [&str; 40] = [
        "の", "を", "が", "は", "に", "へ", "と", "で", "も", "や", "な", "から", "まで", "だけ", "より", "って", "には", "では", "とは", "へと", "でも", "との", "への", "からの", "までも", "だけが", "だけの", "だけを", "だけは", "なら", "さえ", "しか", "こそ",
        "ほど", "など", "にも", "とも", "のに", "ので", "だ",
    ];
    let phrase = phrase.trim_end_matches(|c: char| !c.is_alphanumeric());
    let at = phrase.char_indices().rev().take_while(|(_, c)| hiragana(*c)).last()?.0;
    (PARTICLES.contains(&&phrase[at..]) && !WHOLE.split(' ').any(|word| phrase.ends_with(word))).then_some(at)
}

/// Whether a particle by itself hangs from what was said before it. The others can begin a
/// phrase as well: でも is "but", なら "then", より "more".
fn trailing(particle: &str) -> bool {
    !["でも", "なら", "より"].contains(&particle.trim_end_matches(|c: char| !c.is_alphanumeric()))
}

fn hiragana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{309f}')
}

/// Words of Japanese, or as much of them as tells, which the models take for two.
const WHOLE: &str = "独り占め 独りぼっち 一人ぼっち 二人ぼっち 独りきり 一人きり 二人きり 独りよがり 独り善がり 一人暮らし 笑い 笑い声 笑い話 笑い者 笑い方 笑い泣き 泣き笑い 作り笑い 追い風 向かい風 迷い子 迷い道 迷い猫 歌い手 占い師 願い事 決まり事 決まり文句 誘い文句 口説き文句 結び目 間違い 間違い探し 言い伝え 狂い咲き 返り咲き 殴り書き 走り書き 散り散り 成り行き 成れの果て 通り掛かり 立ち入り禁止 光り輝 舞い踊 奏で合 奏で続 巡り会 巡り逢 語り明か 踊り明か 歌い明か 解き明か 打ち明け 恋い焦がれ 死にた 死にそう 死に際 死に物狂い 終わりのない 終わり無き 限り有る 果てのない 手のひら 夢見がち 夢うつつ 夜空 夜更かし 夜もすがら 夜な夜な 瞬く間 昔話 明後日 空模様 想い出 もう一度 もう一回 何度でも いつまでも どこまでも それでも ああ";

/// Whether `left`, the stem of a verb, goes on in `right`, a verb that makes one word with it:
/// 乗り|越える, 切り|裂いて.
fn goes_on(left: &str, right: &str) -> bool {
    /// What the second half of such a word is written with.
    const SECOND: &str = "出込上下合続返越過切抜去落裂響散止留回付着立直戻始終尽放離取寄添詰重狂乱荒降注渡消残殺倒崩潰砕締当入掛継混沈誇起払捨占慣忘張延替換変積刻開拓求転破壊果疲飽焦交動";
    /// Verbs whose stem ends in い. After any other character that ends an adjective: 赤い.
    const IN_I: &str = "思想追言買笑戦願迷食使拾誘払問酔歌唄狂舞吸洗争縫這漂疑救祝負競添従通呪誓揃纏抗奪失襲装覆囲狙向違伝交恋";
    /// What stands before a verb without being one: 少し, 再び, 独り, 例え.
    const OTHER: &str = "少再独例何誰此其彼暫周";
    const LONGEST: usize = 10;
    let kana = left.chars().rev().take_while(|c| hiragana(*c)).count();
    let mut end = left.chars().rev();
    let (Some(last), Some(head)) = (end.next(), end.nth(kana.max(1) - 1)) else { return false };
    let stem = (1..=3).contains(&kana)
        && han(head)
        && !OTHER.contains(head)
        && if last == 'い' { IN_I.contains(head) } else { "きぎしじちにびみりえけげせねべめれ".contains(last) }
        && !["たり", "だり", "きり", "だけ", "さえ", "より"].iter().any(|e| left.ends_with(e))
        && particle(left).is_none();
    let mut next = right.chars();
    let verb = match (next.next(), next.next()) {
        (Some('ゆ'), Some(c)) => "きくけこ".contains(c),
        (Some(a), Some(b)) => SECOND.contains(a) && hiragana(b) && particle(right).is_none(),
        _ => false,
    };
    stem && verb && left.chars().count() + right.chars().count() <= LONGEST
}

/// Takes back those of `cuts`, among them both ends of `token`, that go through a word.
fn mend(token: &str, cuts: &mut Vec<usize>) {
    for word in WHOLE.split(' ') {
        for (at, _) in token.match_indices(word) {
            cuts.retain(|&c| c <= at || c >= at + word.len());
        }
    }
    // "Ah" stands by itself before what it is about.
    const AH: &str = "ああ";
    if token.strip_prefix(AH).and_then(|rest| rest.chars().next()).is_some_and(|c| unspaced(c) && !hiragana(c) && c != 'ー') {
        cuts.insert(1, AH.len());
        cuts.dedup();
    }
    let mut k = 1;
    while k + 1 < cuts.len() {
        let (left, right) = (&token[cuts[k - 1]..cuts[k]], &token[cuts[k]..cuts[k + 1]]);
        // One kana that is no particle is the end of the word before it: よ, ね, か.
        let mut said = right.chars().filter(|c| c.is_alphanumeric());
        let end = matches!((said.next(), said.next()), (Some(c), None) if hiragana(c)) && particle(right).is_none();
        if end || goes_on(left, right) {
            cuts.remove(k);
        } else {
            k += 1;
        }
    }
}

fn han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{2fa1f}' | '々')
}

/// A letter of a script that is written without spaces.
pub fn unspaced(c: char) -> bool {
    han(c) || matches!(c, '\u{3040}'..='\u{30ff}' | '\u{0e00}'..='\u{0e7f}')
}

/// A letter that takes the room of two: Han, kana, Hangul.
pub fn broad(c: char) -> bool {
    han(c) || matches!(c, '\u{3040}'..='\u{30ff}' | '\u{ac00}'..='\u{d7a3}' | '\u{ff01}'..='\u{ff60}')
}

/// Whether `text` has characters only the Chinese of the mainland write that way.
pub fn simplified(text: &str) -> bool {
    text.chars().filter(|&c| han(c)).any(|c| SIMPLER.chars().skip(1).step_by(3).any(|s| s == c))
}

/// Whether `text` runs from right to left.
pub fn leftward(text: &str) -> bool {
    let rtl = |c: char| matches!(c, '\u{0590}'..='\u{08ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}');
    let (own, all) = text.chars().filter(|c| c.is_alphabetic()).fold((0, 0), |(own, all), c| (own + rtl(c) as usize, all + 1));
    own * 2 > all
}

/// Whether the letters of `word` hold on to each other, or carry marks of their own, and can't
/// move one by one: Arabic, the scripts of India, Thai.
pub fn joined(word: &str) -> bool {
    word.chars().any(|c| matches!(c, '\u{0600}'..='\u{109f}' | '\u{1780}'..='\u{17ff}' | '\u{fb50}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}'))
}

/// How long a word is as it is seen, in letters of the Latin alphabet.
pub fn length(word: &str) -> usize {
    word.chars().map(|c| 1 + broad(c) as usize).sum()
}

/// Roughly how many syllables a word in other letters than Latin ones takes to sing.
pub fn beats(word: &str) -> Option<f32> {
    let kana = word.chars().any(|c| matches!(c, '\u{3040}'..='\u{30ff}'));
    let mut n = 0.0f32;
    let mut known = false;
    for c in word.chars() {
        n += match c {
            // Small ones are sung with the one before.
            'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'ゃ' | 'ゅ' | 'ょ' | 'ァ' | 'ィ' | 'ゥ' | 'ェ' | 'ォ' | 'ャ' | 'ュ' | 'ョ' => 0.0,
            '\u{3040}'..='\u{30ff}' | '\u{ac00}'..='\u{d7a3}' => 1.0,
            // One in Chinese; in Japanese more often two.
            _ if han(c) => {
                if kana {
                    1.6
                } else {
                    1.0
                }
            }
            'а' | 'е' | 'ё' | 'и' | 'о' | 'у' | 'ы' | 'э' | 'ю' | 'я' | 'і' | 'ї' | 'є' | 'А' | 'Е' | 'Ё' | 'И' | 'О' | 'У' | 'Ы' | 'Э' | 'Ю' | 'Я' | 'І' | 'Ї' | 'Є' => 1.0,
            '\u{0400}'..='\u{04ff}' => 0.0,
            // Consonants, more or less, with vowels written round them or not at all.
            '\u{0e01}'..='\u{0e2e}' | '\u{0590}'..='\u{05ff}' | '\u{0600}'..='\u{06ff}' | '\u{0904}'..='\u{0939}' => 0.55,
            _ => continue,
        };
        known = true;
    }
    known.then(|| n.max(1.0))
}

/// Traditional characters that are common in songs, each followed by its simplified form.
const SIMPLER: &str = "愛爱 淚泪 夢梦 風风 飛飞 雲云 電电 話话 車车 馬马 鳥鸟 燈灯 燒烧 煙烟 陽阳 歡欢 樂乐 聽听 聲声 滅灭 熱热 藍蓝 紅红 綠绿 亂乱 傷伤 獄狱 閃闪 槍枪 錢钱 鑽钻 靈灵 寶宝 們们 這这 沒没 會会 還还 過过 讓让 給给 對对 從从 為为 來来 裡里 裏里 說说 個个 時时 間间 開开 關关 無无 後后 頭头 見见 覺觉 誰谁 離离 難难 遠远 盡尽 舊旧 歲岁 國国 與与 嗎吗 麼么 樣样 現现 氣气 華华 運运 轉转 鐘钟 顏颜 臉脸 淺浅 滿满 記记 憶忆 憂忧 戀恋 戰战 鬥斗 劍剑 龍龙 島岛 橋桥 樓楼 牆墙 窗窗 門门 陰阴 雙双 吶呐 羅罗 碎碎 蘭兰 葉叶 黃黄 銀银 鐵铁 醫医 藥药 壞坏 歸归 聯联 認认 識识 語语 讀读 寫写 畫画 幾几 處处 邊边 進进 遲迟 醉醉 單单 獨独 靜静 飄飘 餘余 驚惊 體体";

/// Characters that are written otherwise in Japan than elsewhere: there, the traditional way and
/// the simplified one, where they differ.
const FORMS: &str = "涙淚泪 緑綠绿 説說说 歳歲岁 発發发 気氣气 桜櫻樱 戦戰战 楽樂乐 帰歸归 変變变 戻戾 駅驛驿 辺邊边 竜龍龙 鉄鐵铁 円圓圆 図圖图 広廣广 売賣卖 読讀读 続續续 伝傳传 単單单 厳嚴严 実實实 壊壞坏 聴聽听 対對对 帯帶带 応應应 悪惡恶 択擇择 拡擴扩 撃擊击 数數 暦曆历 栄榮荣 様樣样 権權权 歓歡欢 残殘 毎每 沢澤泽 温溫 滝瀧 満滿满 焼燒烧 猫貓 獣獸兽 県縣县 真眞 礼禮 穏穩稳 窓窗 糸絲丝 経經经 絵繪绘 縄繩绳 繋繫 脳腦脑 臓臟脏 芸藝艺 荘莊庄 蔵藏 虫蟲 蛍螢萤 覚覺觉 触觸 訳譯译 誉譽 譲讓让 豊豐 賛贊赞 軽輕轻 転轉转 酔醉 釈釋释 銭錢钱 鋭銳锐 鎮鎭镇 録錄录 隠隱隐 霊靈灵 頬頰颊 頼賴赖 顔顏颜 顕顯显 験驗验 鶏雞鸡 麺麵 黒黑 黙默 齢齡龄 剣劍剑 両兩两 学學 恵惠 拝拜 斉齊齐 晩晚 湾灣 瀬瀨濑 焔焰 総總总 継繼继 薬藥药 関關关 闘鬥 陥陷 随隨 雑雜杂 髪髮发 奥奧 姫姬 巻卷 徳德 掲揭 査查 歩步 涼凉 渇渴 産產产 稲稻 緒緖绪 縁緣缘 練练 視视 諸诸 贈赠 逓遞递 遅遲迟 郷鄉乡 閲閱阅 頻频 飲飮饮 館馆 騒騷骚 鳴鸣 鴎鷗鸥 東东 聞闻 詩诗 調调 論论 請请 謎谜 貝贝 負负 財财 責责 貴贵 質质 輝辉 輪轮 農农 達达 違违 鋼钢 錆锈 鍵键 鏡镜 長长 閉闭 階阶 際际 霧雾 韻韵 響响 頂顶 順顺 願愿 類类 飢饥 飾饰 駆驅驱 魚鱼 鮮鲜 麗丽 約约 級级 純纯 紙纸 細细 終终 結结 統统 絶絕绝 綺绮 網网 線线 締缔 編编 織织 職职 習习 聖圣 脚腳 腫肿 膚肤 興兴 蒼苍 術术 衝冲 裝装 複复 許许 評评 詞词 誇夸 誘诱 課课 謝谢 護护 讃讚赞 選选 適适 遺遗 郵邮 鄰隣邻 針针 鈴铃 鉛铅 銃铳 鎖锁 鎧铠";

/// How else `c` is written, its form in Japan first.
pub fn forms(c: char) -> impl Iterator<Item = char> {
    FORMS.split(' ').chain(SIMPLER.split(' ')).filter(move |group| group.contains(c)).flat_map(str::chars).filter(move |other| *other != c)
}

fn simpler(c: char) -> Option<char> {
    static MAP: OnceLock<HashMap<char, char>> = OnceLock::new();
    let map = MAP.get_or_init(|| {
        SIMPLER
            .split(' ')
            .filter_map(|p| {
                let mut c = p.chars();
                Some((c.next()?, c.next()?))
            })
            .filter(|(a, b)| a != b)
            .collect()
    });
    map.get(&c).copied()
}

/// The models of BudouX.
#[derive(Clone, Copy, Debug)]
enum Phrases {
    Japanese,
    Chinese,
    Traditional,
    Thai,
}

struct Model {
    /// How much each run of one to three characters says for a break, by where it stands: the
    /// features of BudouX, in the order of [`Phrases::FEATURES`].
    scores: HashMap<(u8, [char; 3]), i32>,
    total: i32,
}

impl Phrases {
    const FEATURES: [&'static str; 13] = ["UW1", "UW2", "UW3", "UW4", "UW5", "UW6", "BW1", "BW2", "BW3", "TW1", "TW2", "TW3", "TW4"];

    fn model(self) -> &'static Model {
        static MODELS: [OnceLock<Model>; 4] = [const { OnceLock::new() }; 4];
        MODELS[self as usize].get_or_init(|| {
            let file = match self {
                Phrases::Japanese => include_str!("../assets/budoux/ja.json"),
                Phrases::Chinese => include_str!("../assets/budoux/zh-hans.json"),
                Phrases::Traditional => include_str!("../assets/budoux/zh-hant.json"),
                Phrases::Thai => include_str!("../assets/budoux/th.json"),
            };
            let read: HashMap<String, HashMap<String, i32>> = serde_json::from_str(file).unwrap_or_default();
            let mut model = Model {
                scores: HashMap::new(),
                total: 0,
            };
            for (name, list) in read {
                let Some(k) = Self::FEATURES.iter().position(|f| *f == name) else { continue };
                for (run, score) in list {
                    let mut key = ['\0'; 3];
                    for (slot, c) in key.iter_mut().zip(run.chars()) {
                        *slot = c;
                    }
                    model.scores.insert((k as u8, key), score);
                    model.total += score;
                }
            }
            model
        })
    }

    /// Where the phrases of `text` begin, but for the first.
    fn breaks(self, text: &str) -> Vec<usize> {
        let model = self.model();
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        let n = chars.len() as isize;
        let mut out = Vec::new();
        for i in 1..n {
            let mut score = -model.total;
            // Each feature: where its run begins, from the character after the place, and how
            // long it is.
            const RUNS: [(isize, usize); 13] = [(-3, 1), (-2, 1), (-1, 1), (0, 1), (1, 1), (2, 1), (-2, 2), (-1, 2), (0, 2), (-3, 3), (-2, 3), (-1, 3), (0, 3)];
            for (k, (from, len)) in RUNS.into_iter().enumerate() {
                let a = i + from;
                if a < 0 || a + len as isize > n {
                    continue;
                }
                let mut key = ['\0'; 3];
                for (j, slot) in key.iter_mut().take(len).enumerate() {
                    *slot = chars[a as usize + j].1;
                }
                score += 2 * model.scores.get(&(k as u8, key)).copied().unwrap_or(0);
            }
            let (at, c) = chars[i as usize];
            // Marks stay with the letter they are on.
            let mark = matches!(c as u32, 0x0300..=0x036f | 0x3099..=0x309c | 0x0e31 | 0x0e33..=0x0e3a | 0x0e47..=0x0e4e | 0xfe00..=0xfe0f | 0xff9e..=0xff9f);
            if score > 0 && !mark {
                out.push(at);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(tongue: Tongue, text: &str) -> String {
        tongue.parts(text).iter().map(|(p, trails)| if *trails { format!("+{p}") } else { p.to_string() }).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn japanese_comes_apart_into_words_and_particles() {
        let ja = |t| split(Tongue::Japanese, t);
        assert_eq!(ja("夜のネオンが揺れている"), "夜 +の ネオン +が 揺れている");
        assert_eq!(ja("君の声だけ聞こえない"), "君 +の 声 +だけ 聞こえない");
        assert_eq!(ja("壊れたラジオが鳴り止まない"), "壊れた ラジオ +が 鳴り止まない");
        assert_eq!(ja("心臓がうるさい"), "心臓 +が うるさい");
        assert_eq!(ja("ラララ"), "ラララ");
        assert_eq!(ja("今夜はDANCEしよう！"), "今夜 +は DANCE しよう！");
        assert_eq!(ja("「さよなら」"), "「さよなら」");
        assert_eq!(ja("dance"), "dance");
    }

    /// A word made of two stays whole, and two that only look like one do not become one.
    #[test]
    fn compounds_stay_whole() {
        let ja = |t| split(Tongue::Japanese, t);
        assert_eq!(ja("夜空を独り占め"), "夜空 +を 独り占め");
        assert_eq!(ja("壁を乗り越えて"), "壁 +を 乗り越えて");
        assert_eq!(ja("夜を切り裂いて"), "夜 +を 切り裂いて");
        assert_eq!(ja("迷い込んだ森"), "迷い込んだ 森");
        assert_eq!(ja("空が染まりゆく"), "空 +が 染まりゆく");
        assert_eq!(ja("笑い声が響く"), "笑い声 +が 響く");
        assert_eq!(ja("二人きりの夜"), "二人きりの 夜");
        assert_eq!(ja("もう一度だけ"), "もう一度 +だけ");
        assert_eq!(ja("歌い続けるよ"), "歌い続けるよ");
        assert_eq!(ja("ああ夜が明ける"), "ああ 夜 +が 明ける");
        assert_eq!(ja("何度でもやり直せる"), "何度でも やり直せる");
        assert_eq!(ja("赤い花が散る"), "赤い 花 +が 散る");
        assert_eq!(ja("少し落ち着いて"), "少し 落ち着いて");
        assert_eq!(ja("走ったり止まったり"), "走ったり 止まったり");
        for whole in WHOLE.split(' ') {
            for text in [whole.to_string(), format!("君と{whole}"), format!("夜空の{whole}")] {
                let parts = Tongue::Japanese.parts(&text);
                assert!(parts.iter().any(|p| p.0.contains(whole)), "{whole} in {text}: {parts:?}");
            }
        }
    }

    /// A particle goes with the word before it, whatever that is written in and even after a
    /// space; what can begin a phrase does so.
    #[test]
    fn particles_go_with_the_word_before() {
        let ties = |t| Tongue::Japanese.split(t).into_iter().map(|(p, tie)| (p.to_string(), tie)).collect::<Vec<_>>();
        let is = |t, want: &[(&str, Tie)]| assert_eq!(ties(t), want.iter().map(|(p, tie)| (p.to_string(), *tie)).collect::<Vec<_>>());
        is("3 で飛び出して", &[("3", Tie::Free), ("で", Tie::Tail), ("飛び出して", Tie::Joined)]);
        is("3で飛び出して", &[("3", Tie::Free), ("で", Tie::Tail), ("飛び出して", Tie::Joined)]);
        is("LOVEの歌", &[("LOVE", Tie::Free), ("の", Tie::Tail), ("歌", Tie::Joined)]);
        is("君 と 踊る", &[("君", Tie::Free), ("と", Tie::Tail), ("踊る", Tie::Free)]);
        is("今夜 でも", &[("今夜", Tie::Free), ("でも", Tie::Free)]);
        is("24時間", &[("24時間", Tie::Free)]);
    }

    #[test]
    fn characters_have_other_forms() {
        let first = |c| forms(c).next();
        assert_eq!((first('电'), first('話'), first('发')), (Some('電'), Some('话'), Some('発')));
        assert_eq!(forms('淚').collect::<String>(), "涙泪泪");
        assert_eq!(first('夜'), None);
        for group in FORMS.split(' ') {
            assert!((2..=3).contains(&group.chars().count()) && group.chars().all(han), "{group}");
        }
    }

    #[test]
    fn chinese_and_thai_come_apart() {
        assert_eq!(split(Tongue::Chinese, "月亮落下的夜晚"), "月亮 落下 +的 夜晚");
        assert!(split(Tongue::Thai, "วิทยุเก่าไม่ยอมหยุด").contains(' '));
        for (tongue, text) in [(Tongue::Chinese, "坏掉的收音机停不下来"), (Tongue::Thai, "เต้นรำจนถึงเช้า"), (Tongue::Japanese, "どこまでも高く飛べ…"), (Tongue::Traditional, "電話響了我不接")] {
            let all: String = tongue.parts(text).iter().map(|p| p.0).collect();
            assert_eq!(all, text);
        }
    }

    #[test]
    fn languages_are_told_apart() {
        let of = |t: &str| Tongue::of(t.lines());
        assert_eq!(of("Riding slow through the static night\nyou and me and the radio"), Tongue::English);
        assert_eq!(of("La noche está fría y tú no estás\nbailo sola con la luna"), Tongue::Spanish);
        assert_eq!(of("A noite é fria e você não está\neu danço com a lua"), Tongue::Portuguese);
        assert_eq!(of("La nuit est froide et tu n'es pas là\nje danse avec la lune"), Tongue::French);
        assert_eq!(of("Die Nacht ist kalt und du bist nicht da\nich tanze mit dem Mond"), Tongue::German);
        assert_eq!(of("La notte è fredda e tu non ci sei\nio ballo con la luna"), Tongue::Italian);
        assert_eq!(of("Ночь холодна и тебя нет\nя танцую с луной"), Tongue::Russian);
        assert_eq!(of("Baby baby come on\n夜のネオンが揺れている"), Tongue::Japanese);
        assert_eq!(of("네온 불빛이 흔들리는 밤\ndance with me"), Tongue::Korean);
        assert_eq!(of("霓虹灯在夜里摇晃\n只有你的声音听不见"), Tongue::Chinese);
        assert_eq!(of("霓虹燈在夜裡搖晃\n只有你的聲音聽不見"), Tongue::Traditional);
        assert_eq!(of("คืนนี้แสงนีออนสั่นไหว"), Tongue::Thai);
        assert_eq!(of(""), Tongue::English);
    }

    /// Every meaning is one the director's lists have, and no word is listed under two.
    #[test]
    fn every_meaning_is_known() {
        use lexicon::*;
        let mut unknown: Vec<&str> = Vec::new();
        for (tongue, words) in lists() {
            assert!(words.small.len() > 20 && words.me.len() > 1, "{tongue:?}");
            for english in words.whole.values().chain(words.stems.values()) {
                if idea(english).is_none() && tint(english).is_none() && gravity(english) == 0.0 && !sensual(english) {
                    unknown.push(english);
                }
            }
            for word in &words.other {
                assert!(!words.whole.contains_key(word) && !words.small.contains(word), "{tongue:?}: “{word}” is listed twice");
            }
        }
        unknown.sort_unstable();
        unknown.dedup();
        assert!(unknown.is_empty(), "nothing is known about {unknown:?}");
    }

    #[test]
    fn words_mean_what_they_do_in_english() {
        assert_eq!(Tongue::Spanish.english("¡Fuego!"), Some("fire"));
        assert_eq!(Tongue::Spanish.english("llorando"), Some("crying"));
        assert_eq!(Tongue::Spanish.english("la"), None);
        assert_eq!(Tongue::Japanese.english("揺れている"), Some("shake"));
        assert_eq!(Tongue::Japanese.english("心臓"), Some("heart"));
        assert_eq!(Tongue::Korean.english("불빛이"), Some("light"));
        assert_eq!(Tongue::Korean.english("불꽃을"), Some("fireworks"));
        assert_eq!(Tongue::Traditional.english("眼淚"), Some("tears"));
        assert_eq!(Tongue::English.english("fire"), None);
        assert!(Tongue::Japanese.small("の") && Tongue::Japanese.small("the") && !Tongue::Japanese.small("夜"));
        assert!(Tongue::German.small("die") && !Tongue::English.small("die"));
    }

    #[test]
    fn ways_of_writing() {
        assert!(leftward("ليل النيون") && leftward("לילה של ניאון") && !leftward("Neon Rain") && !leftward("夜"));
        assert!(joined("المطر") && joined("ฝัน") && joined("दिल") && !joined("לילה") && !joined("夜") && !joined("ночь"));
    }

    #[test]
    fn syllables_of_other_scripts() {
        assert_eq!(beats("hello"), None);
        assert_eq!(beats("ネオン"), Some(3.0));
        assert_eq!(beats("네온"), Some(2.0));
        assert_eq!(beats("Радио"), Some(3.0));
        assert_eq!(length("夜のa"), 5);
    }
}

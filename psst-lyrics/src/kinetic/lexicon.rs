//! What words mean, as far as pictures go: a word list that maps words to ideas, and each idea
//! to the pictogram, particles, motion and colour that show it. The director reads it once per
//! song; nothing here runs while a film plays.

use std::{collections::HashMap, sync::OnceLock};

use super::film::{Back, Fx, Layout, Look, Particles};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Idea {
    Fire,
    Rain,
    Tears,
    Ocean,
    Ice,
    Love,
    Heartbreak,
    Kiss,
    Money,
    Diamond,
    Win,
    Royal,
    Night,
    Moon,
    Stars,
    Sun,
    Sky,
    Fly,
    Holy,
    Devil,
    Death,
    Ghost,
    Blood,
    Weapon,
    Explode,
    Speed,
    Car,
    Space,
    Party,
    Dance,
    Drink,
    Smoke,
    Drugs,
    Crazy,
    Time,
    Phone,
    Eyes,
    Music,
    City,
    Flower,
    Nature,
    Storm,
    Wind,
    Dream,
    Sad,
    Happy,
    Anger,
    Chains,
    Key,
    Mind,
    World,
    Snake,
    Butterfly,
    Beast,
    Big,
    Small,
    Up,
    Down,
    Spin,
    Shake,
    Stop,
    Echo,
    Repeat,
    Scream,
    Whisper,
    Light,
    Dark,
    Home,
    Camera,
    Screen,
    Robot,
    Alien,
    Wedding,
    Gamble,
    Hospital,
    Sound,
    Number,
}

/// A typeface by character, resolved against the film's look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    Gothic,
    Script,
    Mono,
    Shout,
    Glitch,
    Drip,
    Screen,
}

/// How an idea shows.
#[derive(Clone, Copy, Debug)]
pub struct Treatment {
    pub icons: &'static [char],
    pub particles: Particles,
    pub fx: Fx,
    pub tint: Option<[f32; 3]>,
    pub voice: Option<Voice>,
    pub layout: Option<Layout>,
    pub back: Option<Back>,
    /// How strongly the idea should show when it comes up, 0..1.
    pub weight: f32,
    /// Which looks the idea leans toward, for picking the film's look from all its words.
    pub looks: &'static [(Look, f32)],
}

const fn t(
    icons: &'static [char],
    particles: Particles,
    fx: Fx,
    weight: f32,
    looks: &'static [(Look, f32)],
) -> Treatment {
    Treatment {
        icons,
        particles,
        fx,
        tint: None,
        voice: None,
        layout: None,
        back: None,
        weight,
        looks,
    }
}

impl Treatment {
    const fn tint(mut self, c: [f32; 3]) -> Self {
        self.tint = Some(c);
        self
    }
    const fn voice(mut self, v: Voice) -> Self {
        self.voice = Some(v);
        self
    }
    const fn layout(mut self, l: Layout) -> Self {
        self.layout = Some(l);
        self
    }
    const fn back(mut self, b: Back) -> Self {
        self.back = Some(b);
        self
    }
}

const RED: [f32; 3] = [0.91, 0.19, 0.16];
const BLOOD: [f32; 3] = [0.72, 0.04, 0.08];
const ORANGE: [f32; 3] = [1.0, 0.5, 0.12];
const GOLD: [f32; 3] = [0.98, 0.76, 0.24];
const PINK: [f32; 3] = [1.0, 0.44, 0.66];
const ICE: [f32; 3] = [0.72, 0.9, 1.0];
const SKY: [f32; 3] = [0.45, 0.72, 1.0];
const GREEN: [f32; 3] = [0.3, 0.84, 0.42];
const TEAL: [f32; 3] = [0.15, 0.78, 0.75];
const VIOLET: [f32; 3] = [0.6, 0.38, 1.0];
const BONE: [f32; 3] = [0.9, 0.88, 0.82];
const GREY: [f32; 3] = [0.6, 0.62, 0.66];

pub fn treatment(idea: Idea) -> Treatment {
    use Look::*;
    use Particles as P;
    match idea {
        Idea::Fire => t(&['🔥'], P::Embers, Fx::Burn, 1.0, &[(Street, 0.5), (Poster, 0.3), (Gothic, 0.3)])
            .tint(ORANGE),
        Idea::Rain => t(&['🌧', '💧'], P::Rain, Fx::None, 0.9, &[(Film, 0.5), (Dream, 0.4), (Neon, 0.3)])
            .tint(SKY),
        Idea::Tears => t(&['💧'], P::Rain, Fx::Melt, 0.85, &[(Film, 0.4), (Dream, 0.5)]).tint(ICE),
        Idea::Ocean => t(&['🌊'], P::Bubbles, Fx::Wave, 0.8, &[(Dream, 0.5), (Retro, 0.3), (Cover, 0.2)])
            .tint(TEAL),
        Idea::Ice => t(&['❄', '🧊'], P::Snow, Fx::Freeze, 0.9, &[(Swiss, 0.3), (Chrome, 0.4), (Dream, 0.2)])
            .tint(ICE),
        Idea::Love => t(&['♥', '❤'], P::Petals, Fx::None, 0.8, &[(Dream, 0.5), (Retro, 0.4), (Cover, 0.3)])
            .tint(PINK)
            .voice(Voice::Script),
        Idea::Heartbreak => t(&['💔', '🥀'], P::Ash, Fx::Shake, 0.85, &[(Film, 0.4), (Dream, 0.3), (Gothic, 0.3)])
            .tint(BLOOD),
        Idea::Kiss => t(&['💋'], P::Icons, Fx::None, 0.7, &[(Retro, 0.5), (Poster, 0.3)]).tint(RED),
        Idea::Money => t(&['💰', '💵', '💸'], P::Icons, Fx::None, 0.9, &[(Street, 0.6), (Poster, 0.4), (Chrome, 0.3)])
            .tint(GREEN),
        Idea::Diamond => t(&['💎'], P::Sparkles, Fx::None, 0.8, &[(Chrome, 0.6), (Street, 0.3)]).tint(ICE),
        Idea::Win => t(&['🏆', '🥇'], P::Confetti, Fx::Big, 0.75, &[(Poster, 0.4), (Retro, 0.3), (Chrome, 0.3)])
            .tint(GOLD),
        Idea::Royal => t(&['👑'], P::Sparkles, Fx::None, 0.8, &[(Editorial, 0.4), (Gothic, 0.3), (Poster, 0.3)])
            .tint(GOLD)
            .voice(Voice::Gothic),
        Idea::Night => t(&['🌙', '🌃'], P::Dust, Fx::None, 0.7, &[(Neon, 0.7), (Dream, 0.3)])
            .tint(VIOLET)
            .back(Back::Stars),
        Idea::Moon => t(&['🌙'], P::Sparkles, Fx::None, 0.8, &[(Neon, 0.5), (Dream, 0.5)])
            .tint([0.98, 0.92, 0.7])
            .back(Back::Stars),
        Idea::Stars => t(&['⭐', '✨'], P::Sparkles, Fx::Flicker, 0.8, &[(Dream, 0.4), (Chrome, 0.4), (Neon, 0.3)])
            .tint([1.0, 0.92, 0.6])
            .back(Back::Stars),
        Idea::Sun => t(&['☀'], P::Dust, Fx::None, 0.8, &[(Retro, 0.6), (Poster, 0.3), (Cover, 0.3)])
            .tint(GOLD)
            .back(Back::Rays),
        Idea::Sky => t(&['☁'], P::None, Fx::Rise, 0.6, &[(Dream, 0.6)]).tint(SKY).back(Back::Aura),
        Idea::Fly => t(&['🕊', '✈'], P::None, Fx::Rise, 0.7, &[(Dream, 0.5), (Retro, 0.2)]),
        Idea::Holy => t(&['✝', '🙏', '🕊'], P::Dust, Fx::Rise, 0.9, &[(Gothic, 0.6), (Editorial, 0.4)])
            .tint([1.0, 0.93, 0.75])
            .voice(Voice::Gothic)
            .back(Back::Rays),
        Idea::Devil => t(&['😈', '🔥'], P::Embers, Fx::Shake, 1.0, &[(Gothic, 0.9), (Street, 0.4)])
            .tint(BLOOD)
            .voice(Voice::Gothic)
            .back(Back::Smoke),
        Idea::Death => t(&['💀', '⚰', '🪦'], P::Ash, Fx::Flicker, 1.0, &[(Gothic, 1.0), (Street, 0.3)])
            .tint(BONE)
            .voice(Voice::Gothic),
        Idea::Ghost => t(&['👻'], P::Dust, Fx::Flicker, 0.8, &[(Gothic, 0.5), (Dream, 0.4), (Neon, 0.2)])
            .tint(BONE),
        Idea::Blood => t(&['🩸'], P::None, Fx::Melt, 0.95, &[(Gothic, 0.8), (Street, 0.4)])
            .tint(BLOOD)
            .voice(Voice::Drip),
        Idea::Weapon => t(&['🎯', '💥'], P::None, Fx::Shake, 0.9, &[(Street, 0.8), (Gothic, 0.3)]).tint(RED),
        Idea::Explode => t(&['💥'], P::Confetti, Fx::Explode, 1.0, &[(Street, 0.6), (Poster, 0.4), (Chrome, 0.3)])
            .tint(ORANGE)
            .voice(Voice::Shout)
            .layout(Layout::Burst),
        Idea::Speed => t(&['💨', '🏎'], P::Dust, Fx::Stretch, 0.8, &[(Street, 0.5), (Retro, 0.3)])
            .back(Back::Stripes),
        Idea::Car => t(&['🚗', '🏎'], P::Dust, Fx::None, 0.7, &[(Street, 0.5), (Retro, 0.4), (Neon, 0.2)]),
        Idea::Space => t(&['🪐', '🚀', '☄'], P::Sparkles, Fx::Rise, 0.85, &[(Chrome, 0.5), (Swiss, 0.3), (Dream, 0.3)])
            .back(Back::Stars),
        Idea::Party => t(&['🎉', '🪩'], P::Confetti, Fx::Wave, 0.8, &[(Retro, 0.5), (Chrome, 0.5), (Poster, 0.4)]),
        Idea::Dance => t(&['🪩', '💃'], P::Confetti, Fx::Wave, 0.75, &[(Retro, 0.6), (Chrome, 0.4)]),
        Idea::Drink => t(&['🥂', '🍾', '🍷'], P::Bubbles, Fx::Wave, 0.7, &[(Retro, 0.3), (Neon, 0.4), (Street, 0.3)])
            .tint([0.95, 0.7, 0.3]),
        Idea::Smoke => t(&['💨', '🚬'], P::Dust, Fx::None, 0.75, &[(Gothic, 0.4), (Neon, 0.4), (Film, 0.3)])
            .back(Back::Smoke),
        Idea::Drugs => t(&['💊'], P::Dust, Fx::Wave, 0.8, &[(Gothic, 0.5), (Neon, 0.3), (Street, 0.4)]).tint(VIOLET),
        Idea::Crazy => t(&['🌀'], P::None, Fx::Glitch, 0.9, &[(Street, 0.6), (Chrome, 0.4)]).voice(Voice::Glitch),
        Idea::Time => t(&['⏳', '⏰', '🕰'], P::None, Fx::None, 0.6, &[(Swiss, 0.5), (Film, 0.4)]).voice(Voice::Mono),
        Idea::Phone => t(&['📱', '📞', '💬'], P::None, Fx::None, 0.8, &[(Swiss, 0.4), (Chrome, 0.4)])
            .voice(Voice::Screen)
            .layout(Layout::Bubbles),
        Idea::Eyes => t(&['👁', '👀'], P::None, Fx::None, 0.65, &[(Gothic, 0.3), (Swiss, 0.3), (Cover, 0.3)]),
        Idea::Music => t(&['🎵', '🎤', '🎧'], P::Icons, Fx::Wave, 0.6, &[(Retro, 0.4), (Neon, 0.3)]),
        Idea::City => t(&['🏙', '🌃'], P::Dust, Fx::None, 0.6, &[(Neon, 0.6), (Street, 0.4)]),
        Idea::Flower => t(&['🌹', '🌸'], P::Petals, Fx::None, 0.75, &[(Dream, 0.5), (Retro, 0.3), (Editorial, 0.3)])
            .tint(PINK)
            .voice(Voice::Script),
        Idea::Nature => t(&['🌿', '🍃', '🌲'], P::Petals, Fx::None, 0.55, &[(Film, 0.5), (Dream, 0.3)]).tint(GREEN),
        Idea::Storm => t(&['⚡', '🌩'], P::Rain, Fx::Shake, 0.95, &[(Street, 0.5), (Gothic, 0.4)])
            .tint([0.85, 0.9, 1.0])
            .back(Back::Smoke),
        Idea::Wind => t(&['💨'], P::Dust, Fx::Wave, 0.55, &[(Dream, 0.4), (Film, 0.3)]),
        Idea::Dream => t(&['💭', '💤', '☁'], P::Dust, Fx::Wave, 0.7, &[(Dream, 0.9)]).back(Back::Aura),
        Idea::Sad => t(&['🖤', '🥀'], P::Ash, Fx::Melt, 0.65, &[(Film, 0.5), (Dream, 0.4), (Gothic, 0.3)]).tint(GREY),
        Idea::Happy => t(&['🌈', '✨'], P::Confetti, Fx::Wave, 0.6, &[(Retro, 0.5), (Chrome, 0.4), (Poster, 0.3)]),
        Idea::Anger => t(&['💢'], P::Embers, Fx::Shake, 0.85, &[(Street, 0.8)]).tint(RED).voice(Voice::Shout),
        Idea::Chains => t(&['⛓', '🔒'], P::None, Fx::Shake, 0.75, &[(Gothic, 0.5), (Street, 0.4)]),
        Idea::Key => t(&['🗝', '🔑', '🔒'], P::None, Fx::None, 0.55, &[(Editorial, 0.4)]),
        Idea::Mind => t(&['🧠'], P::None, Fx::Glitch, 0.6, &[(Swiss, 0.4), (Chrome, 0.2)]),
        Idea::World => t(&['🌍'], P::None, Fx::Spin, 0.6, &[(Swiss, 0.4), (Retro, 0.3)]),
        Idea::Snake => t(&['🐍'], P::None, Fx::Wave, 0.75, &[(Gothic, 0.5), (Street, 0.4)]).tint(GREEN),
        Idea::Butterfly => t(&['🦋'], P::Icons, Fx::Rise, 0.7, &[(Dream, 0.7)]),
        Idea::Beast => t(&['🐺', '🦁'], P::None, Fx::Shake, 0.75, &[(Street, 0.6), (Gothic, 0.3)]),
        Idea::Big => t(&[], P::None, Fx::Big, 0.7, &[(Street, 0.3), (Poster, 0.3)]),
        Idea::Small => t(&[], P::None, Fx::Small, 0.5, &[]),
        Idea::Up => t(&[], P::None, Fx::Rise, 0.5, &[]),
        Idea::Down => t(&[], P::None, Fx::Fall, 0.55, &[]),
        Idea::Spin => t(&['🌀'], P::None, Fx::Spin, 0.65, &[]).layout(Layout::Arc),
        Idea::Shake => t(&[], P::None, Fx::Shake, 0.6, &[]),
        Idea::Stop => t(&[], P::None, Fx::Freeze, 0.55, &[]),
        Idea::Echo => t(&[], P::None, Fx::Echo, 0.7, &[]).layout(Layout::Echo),
        Idea::Repeat => t(&['🔁'], P::None, Fx::Echo, 0.6, &[]).layout(Layout::Tile),
        Idea::Scream => t(&['📢'], P::None, Fx::Shake, 0.85, &[(Street, 0.6)]).voice(Voice::Shout),
        Idea::Whisper => t(&[], P::None, Fx::Small, 0.55, &[(Dream, 0.3), (Editorial, 0.3)]).voice(Voice::Script),
        Idea::Light => t(&['✨', '💡'], P::Sparkles, Fx::Flicker, 0.6, &[(Dream, 0.4), (Neon, 0.4), (Chrome, 0.3)])
            .back(Back::Rays),
        Idea::Dark => t(&['🌑'], P::Dust, Fx::None, 0.6, &[(Gothic, 0.6), (Neon, 0.3)]),
        Idea::Home => t(&['🏠'], P::None, Fx::None, 0.5, &[(Film, 0.5)]),
        Idea::Camera => t(&['📸'], P::None, Fx::Flicker, 0.6, &[(Film, 0.5), (Cover, 0.3)]),
        Idea::Screen => t(&['📺', '💻'], P::None, Fx::Glitch, 0.65, &[(Swiss, 0.4), (Chrome, 0.4)])
            .voice(Voice::Screen)
            .back(Back::Screen),
        Idea::Robot => t(&['🤖'], P::None, Fx::Glitch, 0.65, &[(Chrome, 0.5), (Swiss, 0.4)]).voice(Voice::Screen),
        Idea::Alien => t(&['👽', '🛸'], P::Sparkles, Fx::Rise, 0.75, &[(Chrome, 0.6)]),
        Idea::Wedding => t(&['💍'], P::Sparkles, Fx::None, 0.65, &[(Editorial, 0.5), (Dream, 0.4)]),
        Idea::Gamble => t(&['🎲', '🎰', '🃏'], P::None, Fx::Spin, 0.65, &[(Retro, 0.4), (Street, 0.4)]),
        Idea::Hospital => t(&['💉'], P::None, Fx::Flicker, 0.65, &[(Gothic, 0.4), (Swiss, 0.3)]),
        Idea::Sound => t(&['💥'], P::None, Fx::Shake, 0.9, &[(Poster, 0.3), (Street, 0.3)])
            .voice(Voice::Shout)
            .layout(Layout::Burst),
        Idea::Number => t(&[], P::None, Fx::Big, 0.6, &[(Swiss, 0.3)]).layout(Layout::Giant),
    }
}

/// `idea: word word=icon word ...`. A word may name its own pictogram after `=`.
const WORDS: &str = "
Fire: fire fires fireball flame flames flaming blaze blazing burn burns burning burned burnt ablaze inferno lighter spark sparks ignite torch heat scorching sizzle lava=🌋 volcano=🌋 molten matches ember embers
Rain: rain rains raining rained rainy drizzle pour pouring umbrella puddle puddles soaked drenched
Tears: teardrop teardrops tears=💧 tear cry cries crying cried weep weeping wept sob sobbing
Ocean: ocean oceans sea seas wave waves tide tides shore shores beach surf water waters river rivers lake swim swimming drown drowning underwater float floating sail sailing boat boats island=🏝 harbor harbour anchor=⚓
Ice: snowflake snowflakes ice icy cold colder coldest freeze freezing frozen froze snow snowing winter frost frosty chill chilly chills shiver shivering glacier arctic polar
Love: love loves loved loving lover lovers heart=♥ hearts=♥ baby babe darling honey sweetheart adore crush romance romantic valentine beloved affection
Heartbreak: heartbreak heartbroken broken-heart=💔 broken-hearts=💔 broken shatter shattered crack cracked goodbye goodbyes apart hurt hurts hurting pain painful scar scars wound wounds bleeding-heart wilted=🥀
Kiss: kiss kisses kissing kissed lips lipstick
Money: money cash dollar dollars bucks racks bands stacks bank banks rich richer richest wealth wealthy paid payday check cheque checks millions million billion billions millionaire billionaire broke expensive rent bills mansion=🏠 bag bags
Diamond: diamond diamonds jewel jewels jewelry jewellery bling crystal crystals glitter glittering sparkle sparkling gem gems pearl pearls flawless
Win: gold golden platinum treasure trophy trophies medal medals champion champions champ win wins winning won victory winner winners legend legendary goat greatest
Royal: king kings queen queens crown crowned throne prince princess royal royalty kingdom empire emperor reign majesty palace castle
Night: night nights midnight tonight evening dusk nocturnal 3am 2am 4am
Moon: moon moons moonlight moonlit lunar
Stars: star stars starlight starry twinkle twinkling constellation constellations wish wishes wishing shooting-star
Sun: sun suns sunny sunshine sunlight sunrise=🌅 sunset=🌇 summer daylight morning dawn
Sky: sky skies cloud=☁ clouds=☁ cloudy horizon above atmosphere
Fly: fly flies flying flew flown wings wing soar soaring glide gliding bird=🕊 birds=🕊 plane=✈ planes=✈ jet=✈ jets=✈ airplane=✈ takeoff=✈
Holy: hallelujah amen god gods lord jesus christ holy heaven heavens heavenly pray=🙏 prayer=🙏 prayers=🙏 praying=🙏 angel=👼 angels=👼 church=⛪ chapel=⛪ amen bless blessed blessing blessings soul souls saint saints faith grace gospel bible cross=✝ crucified=✝ divine miracle miracles worship hallelujah eden paradise candle=🕯 candles=🕯
Devil: devil devils demon demons satan lucifer hell hellfire sin sins sinner sinners evil wicked damn damned damnation curse cursed underworld 666 inferno
Death: death dead die dies dying died kill kills killing killed killer murder murdered murderer grave=🪦 graves=🪦 coffin=⚰ casket=⚰ funeral=⚰ tomb=🪦 tombstone=🪦 skull skulls bones skeleton rip corpse bury buried suicide lifeless afterlife reaper morgue
Ghost: ghost ghosts haunt haunted haunting spirit spirits phantom vanish vanished disappear disappeared invisible fade fading faded
Blood: blood bloody bleed bleeding bled vein veins
Weapon: gun guns shoot shoots shooting shot shots bullet bullets pistol glock rifle trigger blade=🔪 knife=🔪 knives=🔪 sword=🗡 swords=🗡 dagger=🗡 weapon weapons ammo aim war=⚔ battle=⚔ fight fights fighting soldier=⚔ army=⚔ shield=🛡
Explode: explode explodes exploding exploded explosion blast blasting bomb=💣 bombs=💣 dynamite=🧨 detonate grenade burst bursting smash smashed destroy destroyed wreck wrecked erupt
Speed: fast faster fastest speed speeding race racing rush rushing hurry quick quickly run runs running ran runaway chase chasing escape accelerate
Car: car cars drive drives driving drove ride rides riding wheel wheels benz mercedes porsche ferrari lambo lamborghini bentley coupe truck highway road roads freeway cruise cruising
Space: galaxy=🌌 galaxies=🌌 space universe=🌌 cosmos=🌌 cosmic planet planets mars venus jupiter saturn orbit rocket=🚀 rockets=🚀 astronaut=🚀 gravity comet=☄ comets=☄ meteor=☄ asteroid=☄ nebula=🌌 satellite=🛰 satellites=🛰 launch=🚀
Party: party parties partying club clubs celebrate celebration turnt disco rave festival weekend fireworks=🎆 firework=🎆 confetti
Dance: dance dances dancing danced dancer dancefloor groove grooving swing sway bounce bouncing twerk rhythm
Drink: drink drinks drinking drunk wine=🍷 whiskey whisky vodka tequila champagne=🍾 bottle=🍾 bottles=🍾 cup cups liquor booze beer beers sip sipping toast cheers wasted tipsy hangover
Smoke: smoke smokes smoking smoked cigarette=🚬 cigarettes=🚬 cig=🚬 blunt blunts joint weed kush puff haze hazy fog foggy mist misty vapor exhale inhale
Drugs: pill pills drug drugs xan xans xanax perc percs percocet molly lean codeine dope coke cocaine overdose addict addicted addiction dose syrup sedated prescription
Crazy: crazy insane insanity madness psycho psychotic lunatic paranoid paranoia mental chaos chaotic dizzy trippin tripping delirious manic hysteria
Time: time times clock clocks tick tock ticking hour hours minute minutes countdown deadline forever eternity eternal moment moments yesterday tomorrow decade hourglass
Phone: phone phones call calls calling called text texts texting texted message messages dm dms voicemail facetime notification notifications reply replied typing
Eyes: eye eyes see seeing saw seen look looking looked watch watching watched stare staring glance gaze vision visions sight blind witness
Music: music song songs sing sings singing sang melody melodies radio=📻 record records vinyl tune tunes mic=🎤 microphone=🎤 stereo speaker speakers bass guitar piano drum drums headphones=🎧 playlist harmony choir concert stage
City: city cities town downtown street streets block blocks avenue boulevard traffic skyline building buildings tower towers subway metro concrete hood neighborhood
Flower: flower flowers rose roses bloom blooms blooming blossom blossoms petal petals garden gardens daisy daisies lily lilies tulip tulips bouquet orchid sunflower lavender
Nature: tree=🌲 trees=🌲 forest=🌲 woods=🌲 leaf leaves grass field fields mountain=⛰ mountains=⛰ valley nature roots seed seeds grow growing desert=🌵 canyon jungle=🌴 palm palms palm-tree=🌴 palm-trees=🌴
Storm: storm storms stormy thunder thunderstorm lightning hurricane tornado typhoon cyclone flood flooding earthquake shock electric electricity voltage static
Wind: wind winds windy breeze blow blowing blew blown gust gale whirlwind
Dream: dream dreams dreaming dreamed dreamt dreamer sleep sleeping slept asleep awake wake waking bed pillow nightmare nightmares fantasy imagine imagination wonder wonderland lullaby
Sad: sad sadness sorrow lonely loneliness alone empty emptiness hollow depressed depression misery miserable grief grieve mourning mourn regret regrets sorry tired lost lose losing loser numb heavy weary gone
Happy: happy happiness happier joy joyful smile smiles smiling laugh laughs laughing laughter glad cheerful rainbow=🌈 rainbows=🌈 yay wonderful lucky=🍀 luck=🍀
Anger: angry anger rage raging furious fury mad hate hates hating hated hatred revenge vengeance enemy enemies violent violence beef
Chains: chain chains chained cage caged prison jail locked trapped prisoner handcuffs cuffs shackles
Key: key=🔑 keys=🔑 padlock=🔒 lock locks unlock=🗝 unlocked=🗝 door doors secret secrets password
Mind: mind minds brain brains thoughts memories conscious subconscious
World: world worlds earth globe everywhere nation nations map
Snake: snake snakes serpent viper venom poison poisonous toxic rattlesnake cobra
Butterfly: butterfly butterflies moth moths cocoon
Beast: wolf wolves lion=🦁 lions=🦁 tiger tigers beast beasts predator
Big: big bigger biggest huge giant giants massive monster monsters enormous mega titan colossal godzilla
Small: small smaller smallest little tiny mini
Up: up rise rises rising climb climbing high higher highest lift elevate elevator ascend skyrocket
Down: down fall falls falling fell drop drops dropping dropped sink sinking sank low lower lowest below beneath underground collapse collapsing tumble
Spin: spin spins spinning spun around round turn turns turning twist twisted twisting circle circles circling rotate rotating revolve revolving whirl swirl spiral carousel loop loops
Shake: shake shakes shaking shook tremble trembling vibrate vibrating rattle nervous
Stop: stop stops stopping stopped still pause paused wait waiting halt stuck
Echo: echo echoes echoing reverb
Repeat: again repeat repeating replay rewind
Scream: scream screams screaming screamed shout shouts shouting yell yells yelling loud louder loudest roar roaring holler
Whisper: whisper whispers whispering quiet quieter silence silent hush shh softly
Light: light lights bright brighter brightest glow glows glowing shine shines shining shone shimmer flash flashes flashing spotlight lamp
Dark: dark darker darkest darkness shadow shadows shade blackout void abyss gloom gloomy grim
Home: home house houses room rooms bedroom kitchen hometown
Camera: camera cameras photo photos picture pictures pic pics snapshot video videos paparazzi selfie
Screen: tv television screen screens computer=💻 laptop=💻 internet digital pixel pixels virtual game games gaming=🕹 controller=🕹
Robot: robot robots machine machines android cyborg program programmed system systems wired circuits
Alien: alien aliens ufo martian extraterrestrial abducted
Wedding: wedding marry married marriage bride husband wife engaged vow vows
Gamble: dice gamble gambling bet bets betting casino jackpot poker cards roulette vegas
Hospital: hospital doctor doctors nurse needle needles syringe medicine sick sickness illness disease cure ambulance
Sound: boom bang pow pop crash bam wham splash skrrt skrr skrt brr brrr grr woo woah whoa ayy kaboom kapow zap buzz beep honk vroom pew click clack bling-bling
";

struct Entry {
    idea: Idea,
    icon: Option<char>,
    /// One of the first words listed for the idea: the thing itself, not a turn of phrase.
    head: bool,
}

fn table() -> &'static HashMap<String, Entry> {
    static TABLE: OnceLock<HashMap<String, Entry>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut map = HashMap::new();
        for line in WORDS.lines() {
            let Some((name, words)) = line.split_once(':') else {
                continue;
            };
            let Some(idea) = idea_named(name.trim()) else {
                continue;
            };
            for (n, item) in words.split_whitespace().enumerate() {
                let (word, icon) = match item.split_once('=') {
                    Some((w, i)) => (w, i.chars().next()),
                    None => (item, None),
                };
                // The first idea a word is listed under wins.
                map.entry(word.replace('-', " ")).or_insert(Entry {
                    idea,
                    icon,
                    head: n < 2 || word.contains('-'),
                });
            }
        }
        map
    })
}

fn idea_named(name: &str) -> Option<Idea> {
    use Idea::*;
    Some(match name {
        "Fire" => Fire,
        "Rain" => Rain,
        "Tears" => Tears,
        "Ocean" => Ocean,
        "Ice" => Ice,
        "Love" => Love,
        "Heartbreak" => Heartbreak,
        "Kiss" => Kiss,
        "Money" => Money,
        "Diamond" => Diamond,
        "Win" => Win,
        "Royal" => Royal,
        "Night" => Night,
        "Moon" => Moon,
        "Stars" => Stars,
        "Sun" => Sun,
        "Sky" => Sky,
        "Fly" => Fly,
        "Holy" => Holy,
        "Devil" => Devil,
        "Death" => Death,
        "Ghost" => Ghost,
        "Blood" => Blood,
        "Weapon" => Weapon,
        "Explode" => Explode,
        "Speed" => Speed,
        "Car" => Car,
        "Space" => Space,
        "Party" => Party,
        "Dance" => Dance,
        "Drink" => Drink,
        "Smoke" => Smoke,
        "Drugs" => Drugs,
        "Crazy" => Crazy,
        "Time" => Time,
        "Phone" => Phone,
        "Eyes" => Eyes,
        "Music" => Music,
        "City" => City,
        "Flower" => Flower,
        "Nature" => Nature,
        "Storm" => Storm,
        "Wind" => Wind,
        "Dream" => Dream,
        "Sad" => Sad,
        "Happy" => Happy,
        "Anger" => Anger,
        "Chains" => Chains,
        "Key" => Key,
        "Mind" => Mind,
        "World" => World,
        "Snake" => Snake,
        "Butterfly" => Butterfly,
        "Beast" => Beast,
        "Big" => Big,
        "Small" => Small,
        "Up" => Up,
        "Down" => Down,
        "Spin" => Spin,
        "Shake" => Shake,
        "Stop" => Stop,
        "Echo" => Echo,
        "Repeat" => Repeat,
        "Scream" => Scream,
        "Whisper" => Whisper,
        "Light" => Light,
        "Dark" => Dark,
        "Home" => Home,
        "Camera" => Camera,
        "Screen" => Screen,
        "Robot" => Robot,
        "Alien" => Alien,
        "Wedding" => Wedding,
        "Gamble" => Gamble,
        "Hospital" => Hospital,
        "Sound" => Sound,
        _ => return None,
    })
}

/// The word reduced to letters, digits and apostrophes, lower case: how it is looked up.
pub fn bare(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric() || *c == '\'' || *c == '’')
        .map(|c| if c == '’' { '\'' } else { c })
        .collect::<String>()
        .to_lowercase()
        .trim_matches('\'')
        .to_string()
}

/// Forms a word may take on the way to its entry: runnin' → running → run, cities → city.
fn stems(word: &str) -> Vec<String> {
    let mut out = vec![word.to_string()];
    let w = word;
    let push = |out: &mut Vec<String>, s: String| {
        if s.len() >= 2 && !out.contains(&s) {
            out.push(s);
        }
    };
    if let Some(base) = w.strip_suffix("in'").or_else(|| w.strip_suffix("in")) {
        if base.len() >= 2 {
            push(&mut out, format!("{base}ing"));
        }
    }
    let forms: Vec<String> = out.clone();
    for f in forms {
        if let Some(b) = f.strip_suffix("'s") {
            push(&mut out, b.to_string());
        }
        if let Some(b) = f.strip_suffix("ies") {
            push(&mut out, format!("{b}y"));
        }
        if let Some(b) = f.strip_suffix("ing") {
            push(&mut out, b.to_string());
            push(&mut out, format!("{b}e"));
            // runn-ing → run
            let bytes = b.as_bytes();
            if bytes.len() >= 3 && bytes[bytes.len() - 1] == bytes[bytes.len() - 2] {
                push(&mut out, b[..b.len() - 1].to_string());
            }
        }
        if let Some(b) = f.strip_suffix("ed") {
            push(&mut out, b.to_string());
            push(&mut out, format!("{b}e"));
        }
        if let Some(b) = f.strip_suffix("es") {
            push(&mut out, b.to_string());
        }
        if let Some(b) = f.strip_suffix('s') {
            if !b.ends_with('s') {
                push(&mut out, b.to_string());
            }
        }
        if let Some(b) = f.strip_suffix("ly") {
            push(&mut out, b.to_string());
        }
    }
    out
}

/// What a word brings to mind, with its own pictogram if it names one.
pub fn idea(word: &str) -> Option<(Idea, Option<char>)> {
    let w = bare(word);
    if w.is_empty() {
        return None;
    }
    if is_number(&w) {
        return Some((Idea::Number, None));
    }
    let table = table();
    for form in stems(&w) {
        if let Some(entry) = table.get(&form) {
            return Some((entry.idea, entry.icon));
        }
    }
    None
}

/// Ideas a pictogram can stand for on its own: things, not feelings, directions or times.
pub fn pictorial(idea: Idea) -> bool {
    use Idea::*;
    matches!(
        idea,
        Fire | Rain
            | Tears
            | Ocean
            | Ice
            | Love
            | Kiss
            | Money
            | Diamond
            | Royal
            | Moon
            | Stars
            | Sun
            | Holy
            | Devil
            | Death
            | Ghost
            | Blood
            | Car
            | Space
            | Drink
            | Smoke
            | Drugs
            | Flower
            | Storm
            | Chains
            | Key
            | Snake
            | Butterfly
            | Beast
            | Phone
            | Camera
            | Robot
            | Alien
            | Wedding
            | Gamble
            | Hospital
    )
}

/// The pictogram a word brings, if any: its own, or its idea's when the word is the thing
/// itself. "Fire" brings a flame; "burning" and "see" bring nothing.
pub fn icon_for(word: &str) -> Option<char> {
    let w = bare(word);
    if w.is_empty() {
        return None;
    }
    let table = table();
    for form in stems(&w) {
        if let Some(entry) = table.get(&form) {
            if entry.icon.is_some() {
                return entry.icon;
            }
            if entry.head && pictorial(entry.idea) {
                return treatment(entry.idea).icons.first().copied();
            }
            return None;
        }
    }
    None
}

/// Two words that together mean something neither does alone: no picture for either.
const IDIOMS: &[&str] = &[
    "low key", "high key", "dope game", "rap game", "the game", "long game", "game over",
    "oh god", "my god", "to god", "thank god", "god damn", "oh lord", "my lord", "lord knows",
    "jesus christ", "holy shit", "holy moly", "some space", "my space", "your space",
    "need space", "dead serious", "dead wrong", "drop dead", "dead ass", "cold blooded",
    "cold hearted", "heart attack", "stone cold", "cash out", "smoke out",
];

/// Whether word `i` of a line is half of an idiom.
pub fn idiom_at(words: &[String], i: usize) -> bool {
    let pair = |a: usize| {
        let p = format!("{} {}", bare(&words[a]), bare(&words[a + 1]));
        IDIOMS.contains(&p.as_str())
    };
    (i + 1 < words.len() && pair(i)) || (i > 0 && i < words.len() && pair(i - 1))
}

/// Ideas of two-word phrases in a line ("shooting star", "bling bling"), by word index.
pub fn phrase_ideas(words: &[String]) -> Vec<(usize, Idea, Option<char>)> {
    let table = table();
    let mut out = Vec::new();
    for i in 0..words.len().saturating_sub(1) {
        let pair = format!("{} {}", bare(&words[i]), bare(&words[i + 1]));
        if let Some(entry) = table.get(&pair) {
            out.push((i, entry.idea, entry.icon));
        }
    }
    out
}

const NUMBER_WORDS: &[&str] = &[
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
    "twelve", "thirteen", "fifteen", "twenty", "thirty", "forty", "fifty", "hundred", "thousand",
];

pub fn is_number(bare: &str) -> bool {
    let digits = bare.chars().filter(|c| c.is_ascii_digit()).count();
    (digits > 0 && digits * 2 >= bare.chars().count()) || NUMBER_WORDS.contains(&bare)
}

/// The colour a word names, if it names one.
pub fn tint(word: &str) -> Option<[f32; 3]> {
    let w = bare(word);
    let c = match w.as_str() {
        "red" | "reds" | "cherry" | "scarlet" => [0.91, 0.19, 0.16],
        "crimson" | "maroon" | "burgundy" => [0.69, 0.06, 0.16],
        "blue" | "blues" | "cobalt" => [0.2, 0.43, 1.0],
        "navy" | "indigo" => [0.15, 0.18, 0.55],
        "cyan" | "aqua" | "turquoise" | "teal" => [0.15, 0.85, 0.85],
        "green" | "greens" | "emerald" | "jade" => [0.2, 0.78, 0.38],
        "lime" => [0.62, 0.9, 0.18],
        "yellow" | "lemon" => [1.0, 0.85, 0.22],
        "gold" | "golden" => [0.98, 0.76, 0.24],
        "orange" | "tangerine" => [1.0, 0.54, 0.12],
        "pink" | "rosy" => [1.0, 0.44, 0.68],
        "purple" | "violet" | "lilac" | "lavender" => [0.58, 0.36, 1.0],
        "black" => [0.05, 0.05, 0.06],
        "white" | "snow-white" => [0.97, 0.97, 0.95],
        "silver" | "chrome" | "platinum" => [0.8, 0.82, 0.86],
        "grey" | "gray" => [0.55, 0.57, 0.6],
        "brown" => [0.55, 0.35, 0.22],
        _ => return None,
    };
    Some(c)
}

/// A word whose letters are drawn out ("sooo", "yeahhh", "ooooh"): sung long.
pub fn drawn_out(word: &str) -> bool {
    let w = bare(word);
    let mut run = 1;
    let mut last = '\0';
    for c in w.chars() {
        if c == last {
            run += 1;
            if run >= 3 {
                return true;
            }
        } else {
            run = 1;
            last = c;
        }
    }
    false
}

/// Small joining words that never carry a line.
pub const STOPWORDS: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "if", "of", "to", "in", "on", "at", "by", "for", "with",
    "from", "out", "is", "am", "are", "was", "were", "be", "been", "it", "its", "it's", "i",
    "i'm", "me", "my", "you", "your", "you're", "we", "us", "our", "they", "them", "he", "she",
    "him", "her", "his", "this", "that", "these", "those", "so", "as", "just", "do", "don't",
    "did", "can", "can't", "will", "would", "could", "should", "oh", "yeah", "ooh", "ah", "uh",
    "na", "la", "da", "got", "get", "gonna", "wanna", "gotta", "like", "all", "no", "not",
    "what", "when", "where", "who", "how", "there", "here", "then", "than", "too", "into", "i'll",
    "i've", "i'd", "we're", "they're", "ain't", "cause", "'cause", "let", "let's", "yo", "hey",
    "ya", "ima", "imma", "y'all", "em", "'em", "aye",
];

/// Calls a rapper or a backing singer throws in around the lines.
const ADLIBS: &[&str] = &[
    "yeah", "yeh", "yea", "ayy", "ay", "aye", "ayo", "uh", "uhh", "huh", "woo", "woah", "whoa",
    "skrrt", "skrt", "skrrrt", "brr", "brrr", "grr", "yuh", "yah", "ooh", "oh", "ah", "hey",
    "ha", "haha", "sheesh", "yessir", "uh-huh", "mmm", "mm", "hmm", "ugh", "wooh", "bow", "pew",
    "okay", "ok", "what", "go", "damn", "yo", "ya", "eh",
];

/// A word thrown in rather than sung: "yeah", "ayy", "skrrt".
pub fn is_adlib(word: &str) -> bool {
    let w = bare(word);
    !w.is_empty() && ADLIBS.contains(&w.as_str())
}

pub fn is_stopword(word: &str) -> bool {
    STOPWORDS.contains(&bare(word).as_str())
}

/// The ending a word rhymes on: its last vowel sound and what follows, roughly.
pub fn rhyme_key(word: &str) -> Option<String> {
    let w: String = bare(word)
        .chars()
        .filter(|c| c.is_alphabetic())
        .collect();
    if w.chars().count() < 2 {
        return None;
    }
    // Sung endings: -in' rhymes with -ing.
    let w = if w.ends_with("in") && w.len() > 4 {
        format!("{w}g")
    } else {
        w
    };
    let chars: Vec<char> = w.chars().collect();
    let vowel = |c: char| matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y');
    // A silent final e belongs to the vowel before it: "fire", "time".
    let mut end = chars.len();
    if end > 2 && chars[end - 1] == 'e' && !vowel(chars[end - 2]) {
        end -= 1;
    }
    let mut i = end;
    while i > 0 && !vowel(chars[i - 1]) {
        i -= 1;
    }
    if i == 0 {
        return None;
    }
    let mut start = i - 1;
    while start > 0 && vowel(chars[start - 1]) {
        start -= 1;
    }
    let key: String = chars[start..].iter().collect();
    // Common spellings of the same sound.
    let key = key
        .replace("igh", "i")
        .replace("ie", "i")
        .replace("ai", "a")
        .replace("ay", "a")
        .replace("ee", "e")
        .replace("ea", "e")
        .replace("ck", "k")
        .replace("ph", "f");
    Some(key)
}

/// Words that weigh on a line: pain, loss, death, being alone. 1 for the heaviest, about 0.5
/// for words that darken a line without carrying it alone.
pub fn gravity(word: &str) -> f32 {
    const HEAVIEST: &[&str] = &[
        "isolation", "isolated", "alone", "lonely", "loneliness", "suicide", "suicidal", "die",
        "dying", "died", "death", "dead", "kill", "killing", "killed", "murder", "pain", "painful",
        "agony", "misery", "miserable", "depression", "depressed", "trauma", "traumatized",
        "demons", "demon", "hell", "grave", "graves", "coffin", "casket", "funeral", "overdose",
        "noose", "numb", "empty", "emptiness", "hollow", "void", "worthless", "hopeless",
        "nobody", "abandoned", "despair", "torment", "tormented", "tortured", "suffer",
        "suffering", "bleed", "bleeding", "scars", "wounds", "shattered", "grief", "mourn",
        "mourning", "sorrow", "regret", "guilt", "ashamed", "shame", "hatred", "abyss",
        "darkness", "rot", "rotting", "decay", "cancer", "poison", "poisoned", "heartbreak",
        "heartbroken", "goodbye", "forgotten", "lifeless", "cursed", "damned", "insane",
        "anxiety", "paranoia", "paranoid", "self-harm", "cutting", "razor", "pills", "relapse",
        "withdrawal", "fentanyl", "heroin", "corpse", "skeleton", "tomb", "afterlife", "ghost",
        "haunted", "hate", "end",
    ];
    const HEAVY: &[&str] = &[
        "hurt", "hurts", "hurting", "sad", "sadness", "lost", "lose", "cold", "dark", "tired",
        "afraid", "fear", "scared", "nightmare", "nightmares", "shadow", "shadows", "blood",
        "bloody", "war", "chains", "cage", "prison", "trapped", "drown", "drowning", "fall",
        "falling", "fade", "fading", "gone", "never", "nothing", "forget", "crying", "cry",
        "tears", "broken", "sick", "dope", "drugs", "lean", "xans", "percs", "devil", "sin",
        "sins", "pray", "praying", "heaven", "god", "weak", "bury", "buried", "ashes", "dust",
        "silence", "sinking", "drowned", "strangers", "goodbyes", "leave", "left", "bottom",
        "low", "vacant", "lonesome", "tragedy", "victim", "hollowed", "voices", "monster",
        "monsters", "mental", "therapy", "sorry",
    ];
    let w = bare(word);
    if w.len() < 2 {
        return 0.0;
    }
    for form in stems(&w) {
        if HEAVIEST.contains(&form.as_str()) {
            return 1.0;
        }
        if HEAVY.contains(&form.as_str()) {
            return 0.5;
        }
    }
    0.0
}

/// Turns of phrase that weigh more than their words: "kill myself", "on my own".
pub fn grave_phrase(words: &[String]) -> f32 {
    const PHRASES: &[&str] = &[
        "kill myself", "want to die", "wanna die", "end it all", "end my life", "take my life",
        "on my own", "by myself", "no one", "nobody cares", "all alone", "can't breathe",
        "cannot breathe", "rest in peace", "six feet", "let me go", "let go", "no way out",
        "don't wanna live", "dont wanna live", "hate myself", "lost my mind", "losing my mind",
        "in my head", "inside my head", "pull the trigger", "my own grave",
    ];
    let text = words.iter().map(|w| bare(w)).collect::<Vec<_>>().join(" ");
    let padded = format!(" {text} ");
    PHRASES
        .iter()
        .filter(|p| padded.contains(&format!(" {p} ")))
        .count() as f32
        * 0.9
}

/// Words of lust and late nights, for a song's colour.
pub fn sensual(word: &str) -> bool {
    const WORDS: &[&str] = &[
        "sex", "sexy", "naked", "nude", "body", "bodies", "lick", "licking", "thighs", "hips",
        "booty", "ass", "freak", "freaky", "nasty", "kinky", "horny", "moan", "moaning",
        "sheets", "strip", "stripper", "lingerie", "wet", "grind", "grinding", "seduce",
        "seduction", "lust", "desire", "touch", "touching", "skin", "bedroom", "pussy", "dick",
        "neck", "waist", "curves", "tongue", "bite", "panties", "thong", "fuck", "fucking",
        "climax", "sweat", "sweaty", "hot", "hottie", "baddie", "lips", "kiss", "kissing",
    ];
    let w = bare(word);
    stems(&w).iter().any(|f| WORDS.contains(&f.as_str()))
}

/// How a pictogram lives once it is on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Life {
    /// Bobs gently and leans with the beat.
    Bob,
    /// Beats like a heart, on the beat.
    Beat,
    /// Flickers and licks upward, throwing embers.
    Flame,
    /// Flutters, and notes like it drift down around it.
    Flutter,
    /// Bursts of buzzing.
    Buzz,
    /// Ticks round in steps.
    Tick,
    /// Sparkles glint around it.
    Glint,
    /// Drops fall from it.
    Drip,
    /// Puffs rise from it.
    Puff,
    /// Floats up and down, fading in and out.
    Haunt,
    /// Kicks back on the beat with a flash.
    Recoil,
    /// Drives in from the side.
    Drive,
    /// Turns slowly.
    Turn,
    /// Swings from the top like a pendulum.
    Swing,
}

/// The way pictogram `icon` moves.
pub fn life(icon: char) -> Life {
    match icon {
        '💰' | '💵' | '💸' | '🤑' | '🧾' => Life::Flutter,
        '🔥' | '🌋' | '🕯' | '🧨' => Life::Flame,
        '♥' | '❤' | '💔' | '💘' | '💖' | '💗' | '💓' | '🫀' | '💋' => Life::Beat,
        '📱' | '📞' | '☎' | '🔔' | '⏰' => Life::Buzz,
        '⏳' | '⌛' | '🕰' | '⏱' | '🕛' => Life::Tick,
        '💎' | '👑' | '⭐' | '🌟' | '✨' | '🏆' | '🥇' | '💍' | '🪙' => Life::Glint,
        '💧' | '🌧' | '😢' | '😭' | '🩸' | '🌊' | '☔' => Life::Drip,
        '🚬' | '💨' | '☁' | '🌫' | '🍃' | '☕' => Life::Puff,
        '👻' | '💀' | '☠' | '🕸' | '🦇' | '🌙' | '🌕' | '🪦' | '⚰' => Life::Haunt,
        '🔫' | '💣' | '💥' | '🗡' | '🔪' | '⚔' | '🎯' => Life::Recoil,
        '🚗' | '🏎' | '🚓' | '🚀' | '✈' | '🚕' | '🛸' | '🏍' => Life::Drive,
        '🌍' | '🌎' | '🌏' | '☀' | '🌀' | '💿' | '📀' | '🎰' | '🎲' | '💊' | '🌌' | '🪐' => Life::Turn,
        '⛓' | '🔒' | '🔑' | '🗝' | '⚓' | '🥀' | '🔗' => Life::Swing,
        _ => Life::Bob,
    }
}

/// A smaller thing a pictogram throws off as it lives, if any: bills for money, drops for
/// tears. `None` where the movement says enough.
pub fn shed(icon: char) -> Option<char> {
    match icon {
        '💰' | '💵' | '💸' | '🤑' => Some('💸'),
        '💧' | '😢' | '😭' | '🌧' | '☔' => Some('💧'),
        '💔' | '♥' | '❤' | '💘' | '💖' => Some('♥'),
        '⭐' | '🌟' | '✨' | '💎' | '👑' | '🏆' => Some('✨'),
        '🎵' | '🎶' | '🎤' | '🎧' | '📻' => Some('🎵'),
        '🌸' | '🌹' | '🥀' | '🌷' => Some('🌸'),
        '🍾' | '🥂' => Some('🫧'),
        _ => None,
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_ideas_through_endings() {
        assert_eq!(idea("Fire").map(|i| i.0), Some(Idea::Fire));
        assert_eq!(idea("burnin'").map(|i| i.0), Some(Idea::Fire));
        assert_eq!(idea("runnin'").map(|i| i.0), Some(Idea::Speed));
        assert_eq!(idea("cities,").map(|i| i.0), Some(Idea::City));
        assert_eq!(idea("Diamonds").map(|i| i.0), Some(Idea::Diamond));
        assert_eq!(idea("crying").map(|i| i.0), Some(Idea::Tears));
        assert_eq!(idea("24/7").map(|i| i.0), Some(Idea::Number));
        assert_eq!(idea("sword"), Some((Idea::Weapon, Some('🗡'))));
        assert_eq!(idea("the"), None);
        assert!(idea("Godzilla").is_some());
    }

    #[test]
    fn every_idea_has_a_treatment_and_words() {
        for line in WORDS.lines().filter(|l| !l.trim().is_empty()) {
            let name = line.split(':').next().unwrap().trim();
            let idea = idea_named(name).unwrap_or_else(|| panic!("unknown idea {name}"));
            let t = treatment(idea);
            assert!(t.weight > 0.0);
        }
    }

    #[test]
    fn rhymes_and_drawn_out_words() {
        assert_eq!(rhyme_key("fire").as_deref(), Some("ire"));
        assert_eq!(rhyme_key("desire"), rhyme_key("fire"));
        assert_eq!(rhyme_key("night"), rhyme_key("light"));
        assert_eq!(rhyme_key("runnin'"), rhyme_key("gunning"));
        assert_ne!(rhyme_key("night"), rhyme_key("day"));
        assert!(drawn_out("sooooo"));
        assert!(drawn_out("yeahhh"));
        assert!(!drawn_out("hello"));
    }

    #[test]
    fn colours_and_numbers() {
        assert!(tint("Red").is_some());
        assert!(tint("gold,").is_some());
        assert!(tint("bread").is_none());
        assert!(is_number("100"));
        assert!(is_number("two"));
        assert!(!is_number("tonight"));
    }
}

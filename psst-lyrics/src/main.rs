//! `psst-lyrics`: the lyrics window on its own, for trying it out and for measuring it. Psst
//! itself runs the window from its own executable.

use std::path::PathBuf;

use psst_lyrics::{FilmShot, Mode, Options, Shot};

const USAGE: &str = "\
psst-lyrics                    play the built-in demo songs
psst-lyrics --ipc              be driven by Psst over stdin and stdout
psst-lyrics --state FILE       where window preferences are kept
psst-lyrics --render OUT.png   save one demo frame; with --at SECONDS --size WxH --scale S
                               --track N --paused --help-overlay --idle --pointer X,Y
psst-lyrics --bench FRAMES     measure the CPU cost of a frame (takes the --render options)
psst-lyrics --film OUT.png     a sheet of Dynamic Lyrics frames; with --size WxH --track N
                               --frames N --into SECONDS --all-kinds --times T1,T2,..
                               --columns N, and for a song of your own --lrc FILE --title T
                               --artist A --track-id ID --genres G1,G2 --cover IMAGE --photo IMAGE
                               --sleeve IMAGE (another record's cover) --records A|B
                               --bio TEXT --related A|B
                               --analysis JSON --bpm N --look NAME, and with --bpm, as if
                               heard with an intro until --intro SECONDS; --calm,
                               --no-grain, --no-flashes and --no-singers as in the settings;
                               --song FOLDER directs a song Psst kept again (prints no
                               words), and
                               --clip FROM,TO,FPS saves those frames into the OUT folder
psst-lyrics --film-bench N     measure the CPU cost of a Dynamic Lyrics frame (takes the
                               --film options)
psst-lyrics --film-load        count what a film has the graphics card draw (takes the
                               --film options)
psst-lyrics --film-cost N      time each pass of N frames of a film on the graphics card
                               (takes the --film options)";

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    if let Err(err) = run() {
        eprintln!("psst-lyrics: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut mode = Mode::Demo;
    let mut state = None;
    let mut render: Option<PathBuf> = None;
    let mut bench: Option<usize> = None;
    let mut shot = Shot::default();
    let mut film: Option<PathBuf> = None;
    let mut film_bench: Option<usize> = None;
    let mut film_load = false;
    let mut crew: Option<PathBuf> = None;
    let mut singer: Option<PathBuf> = None;
    let mut film_cost: Option<usize> = None;
    let mut audit = false;
    let mut film_shot = FilmShot::default();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "--ipc" => mode = Mode::Ipc,
            "--demo" => mode = Mode::Demo,
            "--state" => state = Some(PathBuf::from(value("--state")?)),
            "--render" => render = Some(PathBuf::from(value("--render")?)),
            "--bench" => {
                bench = Some(
                    value("--bench")?
                        .parse()
                        .map_err(|_| "--bench needs a number")?,
                )
            }
            "--at" => shot.at = value("--at")?.parse().map_err(|_| "--at needs seconds")?,
            "--track" => {
                shot.track = value("--track")?
                    .parse()
                    .map_err(|_| "--track needs a number")?
            }
            "--scale" => {
                shot.scale = value("--scale")?
                    .parse()
                    .map_err(|_| "--scale needs a number")?
            }
            "--size" => {
                let size = value("--size")?;
                let (w, h) = size.split_once('x').ok_or("--size looks like 1600x900")?;
                shot.width = w.parse().map_err(|_| "bad width")?;
                shot.height = h.parse().map_err(|_| "bad height")?;
            }
            "--pointer" => {
                let at = value("--pointer")?;
                let (x, y) = at.split_once(',').ok_or("--pointer looks like 800,400")?;
                shot.pointer = Some((
                    x.parse().map_err(|_| "bad x")?,
                    y.parse().map_err(|_| "bad y")?,
                ));
            }
            "--film" => film = Some(PathBuf::from(value("--film")?)),
            "--film-load" => film_load = true,
            "--crew" => crew = Some(PathBuf::from(value("--crew")?)),
            "--singer" => singer = Some(PathBuf::from(value("--singer")?)),
            "--film-cost" => {
                film_cost = Some(
                    value("--film-cost")?
                        .parse()
                        .map_err(|_| "--film-cost needs a number")?,
                )
            }
            "--film-bench" => {
                film_bench = Some(
                    value("--film-bench")?
                        .parse()
                        .map_err(|_| "--film-bench needs a number")?,
                )
            }
            "--frames" => {
                film_shot.frames = value("--frames")?
                    .parse()
                    .map_err(|_| "--frames needs a number")?
            }
            "--into" => {
                film_shot.into = value("--into")?
                    .parse()
                    .map_err(|_| "--into needs seconds")?
            }
            "--audit" => audit = true,
            "--calm" => film_shot.options.reduce_motion = true,
            "--no-grain" => film_shot.options.grain = false,
            "--no-flashes" => film_shot.options.no_flashes = true,
            "--no-singers" => film_shot.options.singers = false,
            "--all-kinds" => film_shot.all_kinds = true,
            "--song" => {
                film_shot.song = Some(PathBuf::from(value("--song")?));
                shot.song = film_shot.song.clone();
            }
            "--center" => shot.center = true,
            "--open" => shot.open = Some(value("--open")?.parse().map_err(|_| "--open needs seconds")?),
            "--change" => shot.change = Some(value("--change")?.parse().map_err(|_| "--change needs seconds")?),
            "--clip" => {
                let spec = value("--clip")?;
                let parts: Vec<f32> = spec
                    .split(',')
                    .map(|p| p.trim().parse::<f32>())
                    .collect::<Result<_, _>>()
                    .map_err(|_| "--clip looks like FROM,TO,FPS")?;
                match parts[..] {
                    [from, to, fps] => film_shot.clip = Some((from, to, fps)),
                    _ => return Err("--clip looks like FROM,TO,FPS".into()),
                }
            }
            "--lrc" => film_shot.lrc = Some(PathBuf::from(value("--lrc")?)),
            "--title" => film_shot.title = Some(value("--title")?),
            "--artist" => film_shot.artist = Some(value("--artist")?),
            "--track-id" => film_shot.track_id = Some(value("--track-id")?),
            "--genres" => {
                film_shot.genres = value("--genres")?
                    .split(',')
                    .map(|g| g.trim().to_string())
                    .filter(|g| !g.is_empty())
                    .collect()
            }
            "--bio" => film_shot.about.bio = value("--bio")?,
            "--related" => film_shot.about.related = value("--related")?.split('|').map(|r| r.trim().to_string()).collect(),
            "--records" => film_shot.about.records = value("--records")?.split('|').map(|r| r.trim().to_string()).collect(),
            "--cover" => film_shot.cover = Some(PathBuf::from(value("--cover")?)),
            "--photo" => film_shot.photos.push(PathBuf::from(value("--photo")?)),
            "--sleeve" => film_shot.sleeves.push(PathBuf::from(value("--sleeve")?)),
            "--analysis" => film_shot.analysis = Some(PathBuf::from(value("--analysis")?)),
            "--live" => film_shot.live = Some(PathBuf::from(value("--live")?)),
            "--intro" => {
                film_shot.intro = Some(value("--intro")?.parse().map_err(|_| "--intro needs seconds")?)
            }
            "--bpm" => {
                film_shot.bpm = Some(value("--bpm")?.parse().map_err(|_| "--bpm needs a number")?);
                shot.bpm = film_shot.bpm;
            }
            "--look" => {
                let name = value("--look")?;
                film_shot.look = Some(
                    psst_lyrics::kinetic::Look::ALL
                        .into_iter()
                        .find(|l| format!("{l:?}").eq_ignore_ascii_case(&name))
                        .ok_or(format!("no look called {name}"))?,
                )
            }
            "--times" => {
                film_shot.at = value("--times")?
                    .split(',')
                    .map(|t| t.trim().parse::<f32>())
                    .collect::<Result<_, _>>()
                    .map_err(|_| "--times looks like 12.5,30,41")?;
                shot.times = film_shot.at.iter().map(|&t| t as f64).collect();
            }
            "--columns" => {
                film_shot.columns = value("--columns")?
                    .parse()
                    .map_err(|_| "--columns needs a number")?;
                shot.columns = film_shot.columns;
            }
            "--paused" => shot.paused = true,
            "--help-overlay" => shot.help = true,
            "--idle" => shot.idle = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    film_shot.width = shot.width;
    film_shot.height = shot.height;
    film_shot.track = shot.track;
    shot.lrc.clone_from(&film_shot.lrc);
    shot.title.clone_from(&film_shot.title);
    shot.artist.clone_from(&film_shot.artist);
    shot.cover.clone_from(&film_shot.cover);
    if audit {
        println!("{}", psst_lyrics::film_audit(&film_shot)?);
        return Ok(());
    }
    if let Some(out) = film {
        return psst_lyrics::film_sheet(&film_shot, &out);
    }
    if let Some(out) = singer {
        return psst_lyrics::singer_sheet(&film_shot, &out);
    }
    if let Some(out) = crew {
        return psst_lyrics::crew_sheet(&film_shot, &out);
    }
    if let Some(frames) = film_cost {
        println!("{}", psst_lyrics::film_cost(&film_shot, frames)?);
        return Ok(());
    }
    if film_load {
        println!("{}", psst_lyrics::film_load(&film_shot)?);
        return Ok(());
    }
    if let Some(frames) = film_bench {
        println!("{}", psst_lyrics::film_bench(&film_shot, frames)?);
        return Ok(());
    }
    if let Some(out) = render {
        return psst_lyrics::screenshot(&shot, &out);
    }
    if let Some(frames) = bench {
        println!("{}", psst_lyrics::bench(&shot, frames)?);
        return Ok(());
    }
    psst_lyrics::run(Options {
        mode,
        state_path: state,
    })
    .map_err(|err| err.to_string())
}

//! `psst-lyrics`: the lyrics window on its own, for trying it out and for measuring it. Psst
//! itself runs the window from its own executable.

use std::path::PathBuf;

use psst_lyrics::{Mode, Options, Shot};

const USAGE: &str = "\
psst-lyrics                    play the built-in demo songs
psst-lyrics --ipc              be driven by Psst over stdin and stdout
psst-lyrics --state FILE       where window preferences are kept
psst-lyrics --render OUT.png   save one demo frame; with --at SECONDS --size WxH --scale S
                               --track N --paused --help-overlay --idle --pointer X,Y
psst-lyrics --bench FRAMES     measure the CPU cost of a frame (takes the --render options)";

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

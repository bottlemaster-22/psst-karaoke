//! Getting shaders ready. A driver takes long over them, on Windows most of the time it takes
//! to open the lyrics, and it does so again at every start.

use std::{
    borrow::Cow,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
};

/// One of our own shaders.
///
/// wgpu puts a counter into every loop, so that a shader from anywhere ends some day. Ours all
/// run to a fixed number, which a test holds them to, and a counter keeps the driver's compiler
/// from unrolling them.
pub fn module<'a>(device: &wgpu::Device, label: &str, source: impl Into<Cow<'a, str>>) -> wgpu::ShaderModule {
    let checks = wgpu::ShaderRuntimeChecks {
        force_loop_bounding: false,
        ..wgpu::ShaderRuntimeChecks::checked()
    };
    let shader = wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    };
    // Safety: no loop goes on for ever; every other check stays.
    unsafe { device.create_shader_module_trusted(shader, checks) }
}

/// Does several things at once, on up to four threads, and gives back what came of them in
/// order. The first ones start first.
pub fn together<T: Send>(jobs: Vec<Box<dyn FnOnce() -> T + Send + '_>>) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 4).min(jobs.len());
    let jobs: Vec<_> = jobs.into_iter().map(|job| Mutex::new(Some(job))).collect();
    let done: Vec<_> = jobs.iter().map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    let work = || {
        while let Some(at) = Some(next.fetch_add(1, Ordering::Relaxed)).filter(|at| *at < jobs.len()) {
            let job = jobs[at].lock().unwrap().take().expect("each job is taken once");
            *done[at].lock().unwrap() = Some(job());
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..threads {
            scope.spawn(work);
        }
        work();
    });
    done.into_iter().map(|d| d.into_inner().unwrap().expect("every job was done")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What [`module`] promises the driver.
    #[test]
    fn every_loop_runs_to_a_fixed_number() {
        let sources = [
            include_str!("shaders/common.wgsl"),
            include_str!("shaders/backdrop.wgsl"),
            include_str!("shaders/composite.wgsl"),
            include_str!("shaders/shape.wgsl"),
            include_str!("shaders/glyph.wgsl"),
            include_str!("shaders/space.wgsl"),
            include_str!("shaders/doll.wgsl"),
            include_str!("shaders/post.wgsl"),
        ];
        let mut loops = 0;
        for line in sources.iter().flat_map(|s| s.lines()) {
            let code = line.split("//").next().unwrap_or_default().trim();
            let words: Vec<&str> = code.split(|c: char| !c.is_alphanumeric() && c != '_').collect();
            assert!(!words.contains(&"loop") && !words.contains(&"while"), "{line}");
            let Some(at) = code.find("for (") else { continue };
            // for (var i = 0; i < 4; i = i + 1) {
            let parts: Vec<&str> = code[at + 5..].split(';').map(str::trim).collect();
            let name = parts[0].strip_prefix("var ").and_then(|p| p.split_whitespace().next()).expect(line);
            let end = parts[1].strip_prefix(&format!("{name} < ")).and_then(|n| n.parse::<u32>().ok());
            assert!(end.is_some_and(|n| n <= 64), "{line}");
            assert!(parts[2].starts_with(&format!("{name} = {name} + 1)")), "{line}");
            loops += 1;
        }
        assert!(loops >= 8, "found only {loops} loops");
    }

    #[test]
    fn what_is_done_together_comes_back_in_order() {
        let jobs = (0..23u64)
            .map(|n| {
                Box::new(move || {
                    std::thread::sleep(std::time::Duration::from_micros(400 * (23 - n)));
                    n * n
                }) as Box<dyn FnOnce() -> u64 + Send>
            })
            .collect();
        assert_eq!(together(jobs), (0..23).map(|n| n * n).collect::<Vec<u64>>());
        assert!(together::<u8>(Vec::new()).is_empty());
    }
}

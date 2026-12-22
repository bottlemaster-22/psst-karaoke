//! Measures how long the GPU works on each frame, with timestamp queries around every render
//! pass. Results arrive a frame or two late and never make the CPU wait for the GPU.

use std::{
    cell::RefCell,
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc,
    },
};

/// Timestamps one frame can hold: a begin and an end for each render pass.
const CAPACITY: u32 = 48;
/// Frames whose timings can be on their way back at once.
const RING: usize = 3;

const FREE: u8 = 0;
const MAPPING: u8 = 1;
const READY: u8 = 2;

struct Slot {
    buffer: wgpu::Buffer,
    state: Arc<AtomicU8>,
    /// What the passes it times are called, in order.
    passes: Vec<&'static str>,
}

/// Times the render passes of each frame on the GPU.
pub struct GpuTimer {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    slots: Vec<Slot>,
    /// What the passes timed so far in this frame are called.
    passes: RefCell<Vec<&'static str>>,
    next: usize,
    period_ns: f64,
    /// Milliseconds by pass since somebody last asked.
    parts: Vec<(&'static str, f32)>,
}

impl GpuTimer {
    /// `None` when the device was made without timestamp queries.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("frame timer"),
            ty: wgpu::QueryType::Timestamp,
            count: CAPACITY,
        });
        let size = CAPACITY as u64 * 8;
        let resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame timer resolve"),
            size,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let slots = (0..RING)
            .map(|_| Slot {
                buffer: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("frame timer readback"),
                    size,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                state: Arc::new(AtomicU8::new(FREE)),
                passes: Vec::new(),
            })
            .collect();
        Some(Self {
            set,
            resolve,
            slots,
            passes: RefCell::default(),
            next: 0,
            period_ns: queue.get_timestamp_period() as f64,
            parts: Vec::new(),
        })
    }

    /// Timestamp writes for one more render pass of this frame, while there is room.
    pub fn pass(&self, name: &'static str) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let mut passes = self.passes.borrow_mut();
        let at = passes.len() as u32 * 2;
        if at + 2 > CAPACITY {
            return None;
        }
        passes.push(name);
        Some(wgpu::RenderPassTimestampWrites {
            query_set: &self.set,
            beginning_of_pass_write_index: Some(at),
            end_of_pass_write_index: Some(at + 1),
        })
    }

    /// Ends the frame: copies its timestamps out with `encoder`, which must be the frame's last
    /// submission. Gives the slot to pass to [`Self::submitted`], or `None` when this frame goes
    /// untimed because every readback is still busy.
    pub fn resolve(&mut self, encoder: &mut wgpu::CommandEncoder) -> Option<usize> {
        let index = self.next;
        let slot = &mut self.slots[index];
        let passes = self.passes.get_mut();
        if passes.is_empty() || slot.state.load(Ordering::Acquire) != FREE {
            passes.clear();
            return None;
        }
        let used = passes.len() as u32 * 2;
        encoder.resolve_query_set(&self.set, 0..used, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &slot.buffer, 0, used as u64 * 8);
        slot.passes.clear();
        slot.passes.append(passes);
        self.next = (index + 1) % RING;
        Some(index)
    }

    /// Once the encoder given to [`Self::resolve`] is submitted: asks for its timestamps.
    pub fn submitted(&self, index: usize) {
        let slot = &self.slots[index];
        slot.state.store(MAPPING, Ordering::Release);
        let state = slot.state.clone();
        slot.buffer
            .slice(..slot.passes.len() as u64 * 16)
            .map_async(wgpu::MapMode::Read, move |result| {
                state.store(if result.is_ok() { READY } else { FREE }, Ordering::Release);
            });
    }

    /// GPU milliseconds of each frame whose timings came back since the last call.
    pub fn collect(&mut self, device: &wgpu::Device) -> Vec<f32> {
        let _ = device.poll(wgpu::PollType::Poll);
        let mut frames = Vec::new();
        for slot in &mut self.slots {
            if slot.state.load(Ordering::Acquire) != READY {
                continue;
            }
            if let Ok(data) = slot
                .buffer
                .slice(..slot.passes.len() as u64 * 16)
                .get_mapped_range()
            {
                let stamps: &[u64] = bytemuck::cast_slice(&data[..]);
                let mut frame = 0.0;
                for (pair, name) in stamps.chunks_exact(2).zip(&slot.passes) {
                    let ticks = pair[1].saturating_sub(pair[0]);
                    let ms = (ticks as f64 * self.period_ns / 1e6) as f32;
                    frame += ms;
                    match self.parts.iter_mut().find(|p| p.0 == *name) {
                        Some(part) => part.1 += ms,
                        None => self.parts.push((name, ms)),
                    }
                }
                frames.push(frame);
            }
            slot.buffer.unmap();
            slot.state.store(FREE, Ordering::Release);
        }
        frames
    }

    /// GPU milliseconds spent on each kind of pass since the last call, over all the frames
    /// [`Self::collect`] gave in between.
    pub fn parts(&mut self) -> Vec<(&'static str, f32)> {
        std::mem::take(&mut self.parts)
    }
}

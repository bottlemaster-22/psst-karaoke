//! Measures how long the GPU works on each frame, with timestamp queries around every render
//! pass. Results arrive a frame or two late and never make the CPU wait for the GPU.

use std::{
    cell::Cell,
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc,
    },
};

/// Timestamps one frame can hold: a begin and an end for each render pass.
const CAPACITY: u32 = 16;
/// Frames whose timings can be on their way back at once.
const RING: usize = 3;

const FREE: u8 = 0;
const MAPPING: u8 = 1;
const READY: u8 = 2;

struct Slot {
    buffer: wgpu::Buffer,
    state: Arc<AtomicU8>,
    stamps: u32,
}

/// Times the render passes of each frame on the GPU.
pub struct GpuTimer {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    slots: Vec<Slot>,
    used: Cell<u32>,
    next: usize,
    period_ns: f64,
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
                stamps: 0,
            })
            .collect();
        Some(Self {
            set,
            resolve,
            slots,
            used: Cell::new(0),
            next: 0,
            period_ns: queue.get_timestamp_period() as f64,
        })
    }

    /// Timestamp writes for one more render pass of this frame, while there is room.
    pub fn pass(&self) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let at = self.used.get();
        if at + 2 > CAPACITY {
            return None;
        }
        self.used.set(at + 2);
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
        let used = self.used.replace(0);
        let index = self.next;
        let slot = &mut self.slots[index];
        if used == 0 || slot.state.load(Ordering::Acquire) != FREE {
            return None;
        }
        encoder.resolve_query_set(&self.set, 0..used, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &slot.buffer, 0, used as u64 * 8);
        slot.stamps = used;
        self.next = (index + 1) % RING;
        Some(index)
    }

    /// Once the encoder given to [`Self::resolve`] is submitted: asks for its timestamps.
    pub fn submitted(&self, index: usize) {
        let slot = &self.slots[index];
        slot.state.store(MAPPING, Ordering::Release);
        let state = slot.state.clone();
        slot.buffer
            .slice(..slot.stamps as u64 * 8)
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
                .slice(..slot.stamps as u64 * 8)
                .get_mapped_range()
            {
                let stamps: &[u64] = bytemuck::cast_slice(&data[..]);
                let ticks: u64 = stamps
                    .chunks_exact(2)
                    .map(|pair| pair[1].saturating_sub(pair[0]))
                    .sum();
                frames.push((ticks as f64 * self.period_ns / 1e6) as f32);
            }
            slot.buffer.unmap();
            slot.state.store(FREE, Ordering::Release);
        }
        frames
    }
}

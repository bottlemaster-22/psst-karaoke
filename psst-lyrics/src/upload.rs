//! Carries what changes from frame to frame to the graphics card, through memory that is used
//! again once the card has read it. The device's own way makes and drops a buffer for every
//! write, which costs a driver more time than everything else a lyrics frame does.

use wgpu::util::StagingBelt;

pub struct Uploads {
    belt: StagingBelt,
}

impl Uploads {
    /// `room` should hold what one frame writes, in bytes.
    pub fn new(device: &wgpu::Device, room: u64) -> Self {
        Self {
            belt: StagingBelt::new(device.clone(), room),
        }
    }

    /// Writes `bytes` into `to`, `at` bytes in, ahead of whatever `encoder` records next.
    pub fn put(&mut self, encoder: &mut wgpu::CommandEncoder, to: &wgpu::Buffer, at: u64, bytes: &[u8]) {
        if let Some(size) = wgpu::BufferSize::new(bytes.len() as u64) {
            self.belt.write_buffer(encoder, to, at, size).copy_from_slice(bytes);
        }
    }

    /// Ends a frame's writes. `encoder` must be submitted: that brings their memory back.
    pub fn seal(&mut self, encoder: &wgpu::CommandEncoder) {
        self.belt.finish_and_recall_on_submit(encoder);
    }
}

//! The pictures prints and screens show, on the GPU: one layer each.

use crate::cover::Photo;

/// One layer per photo, each with its whole mip chain.
pub fn upload(device: &wgpu::Device, queue: &wgpu::Queue, photos: &[Photo]) -> wgpu::TextureView {
    let side = photos.first().map_or(1, |p| p.mips[0].width());
    let mips = photos.iter().map(|p| p.mips.len()).min().unwrap_or(1) as u32;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("stage pictures"),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: photos.len().max(1) as u32,
        },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (layer, photo) in photos.iter().enumerate() {
        for (level, mip) in photo.mips.iter().take(mips as usize).enumerate() {
            if mip.width() != (side >> level).max(1) {
                continue;
            }
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                mip.as_raw(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(mip.width() * 4),
                    rows_per_image: Some(mip.height()),
                },
                wgpu::Extent3d {
                    width: mip.width(),
                    height: mip.height(),
                    depth_or_array_layers: 1,
                },
            );
        }
    }
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

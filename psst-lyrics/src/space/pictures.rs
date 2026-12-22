//! The pictures prints and screens show, on the GPU: one layer each. And one of nothing but
//! random numbers, from which the shader makes its noise.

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

/// The side of the picture of random numbers. The shader knows it too.
const SIDE: usize = 256;

/// Random numbers, one a texel. The second channel is the first shifted by (37, 17), as
/// `noise3` in `space.wgsl` expects.
pub fn random(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let mut state = 0x9e37_79b9_u32;
    let own: Vec<u8> = (0..SIDE * SIDE)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state >> 24) as u8
        })
        .collect();
    let at = |x: usize, y: usize| own[y % SIDE * SIDE + x % SIDE];
    let both: Vec<u8> = (0..SIDE * SIDE).flat_map(|i| [own[i], at(i % SIDE + 37, i / SIDE + 17)]).collect();
    let side = SIDE as u32;
    let size = wgpu::Extent3d {
        width: side,
        height: side,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("stage noise"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rg8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        texture.as_image_copy(),
        &both,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(side * 2),
            rows_per_image: Some(side),
        },
        size,
    );
    texture.create_view(&Default::default())
}

//! Filled buffers that survive the GPU running out of memory.

use std::sync::atomic::Ordering;

use wgpu::util::BufferInitDescriptor;

/// `wgpu::util::DeviceExt::create_buffer_init`, minus its panic: a buffer the
/// GPU had no memory for is invalid, and wgpu's own version unwraps mapping
/// it, which took the render thread down mid-rebuild. Here the buffer is
/// handed back invalid and the shortage counted in [`super::ooms`], so the
/// renderer steps down a rung on its next frame and rebuilds what it holds,
/// exactly as for an out-of-memory error reported any other way.
pub(crate) trait BufferInit {
    fn create_buffer_init(&self, descriptor: &BufferInitDescriptor<'_>) -> wgpu::Buffer;
}

impl BufferInit for wgpu::Device {
    fn create_buffer_init(&self, descriptor: &BufferInitDescriptor<'_>) -> wgpu::Buffer {
        let length = descriptor.contents.len() as wgpu::BufferAddress;
        // wgpu's rule: mapped at creation means a size that is a non-zero
        // multiple of `COPY_BUFFER_ALIGNMENT`.
        let align = wgpu::COPY_BUFFER_ALIGNMENT - 1;
        let buffer = self.create_buffer(&wgpu::BufferDescriptor {
            label: descriptor.label,
            size: if length == 0 {
                0
            } else {
                ((length + align) & !align).max(wgpu::COPY_BUFFER_ALIGNMENT)
            },
            usage: descriptor.usage,
            mapped_at_creation: length > 0,
        });
        if length > 0 && !fill(&buffer, descriptor.contents) {
            super::OOMS.fetch_add(1, Ordering::Relaxed);
        }
        buffer
    }
}

/// Copies `contents` into `buffer`, mapped at creation, and unmaps it;
/// `false` when the buffer is invalid and cannot be mapped.
fn fill(buffer: &wgpu::Buffer, contents: &[u8]) -> bool {
    let Ok(mut mapped) = buffer.get_mapped_range_mut(..) else {
        return false;
    };
    mapped.slice(..contents.len()).copy_from_slice(contents);
    drop(mapped);
    buffer.unmap();
    true
}

#[cfg(test)]
mod tests {
    use super::fill;

    /// What the render thread died on: a buffer the device refused
    /// (out of memory there, an impossible usage here) cannot be mapped,
    /// and filling it says so instead of panicking.
    #[test]
    fn a_refused_buffer_is_reported_not_a_panic() {
        let (device, _queue) = wgpu::Device::noop(&wgpu::DeviceDescriptor::default());
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("refused"),
            size: 4,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::MAP_WRITE,
            mapped_at_creation: true,
        });
        assert!(!fill(&buffer, &[1, 2, 3, 4]));
        assert!(pollster::block_on(scope.pop()).is_some());
    }

    #[test]
    fn a_valid_buffer_is_filled() {
        let (device, _queue) = wgpu::Device::noop(&wgpu::DeviceDescriptor::default());
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("filled"),
            size: 4,
            usage: wgpu::BufferUsages::VERTEX,
            mapped_at_creation: true,
        });
        assert!(fill(&buffer, &[1, 2, 3, 4]));
    }
}

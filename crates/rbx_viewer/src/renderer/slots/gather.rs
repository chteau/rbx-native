//! The writes a frame owes many buffers, sent as one.
//!
//! Every `Queue::write_buffer` allocates a staging buffer of its own and
//! frees it once the GPU is done. A crowd's limbs are spread over a hundred
//! batches in four passes, each owing its buffer a little every frame, and
//! making those staging buffers took longer than filling them.

/// Bytes on their way to a frame's buffers, and where each run of them goes.
#[derive(Default)]
pub(in crate::renderer) struct Gather {
    bytes: Vec<u8>,
    runs: Vec<Run>,
    /// Holds a frame's bytes on the GPU, grown to the largest so far.
    staging: Option<wgpu::Buffer>,
}

struct Run {
    onto: wgpu::Buffer,
    at: wgpu::BufferAddress,
    from: usize,
    len: usize,
}

/// This few writes cost less apart than a submission of their own does.
const FEW: usize = 4;

impl Gather {
    /// `bytes` are to stand at `at` in `onto`, a `COPY_DST` buffer, once
    /// [`Gather::send`] has run. Offset and length are multiples of four.
    pub(in crate::renderer) fn write(
        &mut self,
        onto: &wgpu::Buffer,
        at: wgpu::BufferAddress,
        bytes: &[u8],
    ) {
        self.runs.push(Run {
            onto: onto.clone(),
            at,
            from: self.bytes.len(),
            len: bytes.len(),
        });
        self.bytes.extend_from_slice(bytes);
    }

    /// Everything written since the last call, on its way ahead of whatever
    /// is submitted next.
    pub(in crate::renderer) fn send(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if self.runs.len() <= FEW {
            for run in self.runs.drain(..) {
                let bytes = &self.bytes[run.from..run.from + run.len];
                queue.write_buffer(&run.onto, run.at, bytes);
            }
            self.bytes.clear();
            return;
        }
        let size = self.bytes.len() as wgpu::BufferAddress;
        let fits = |held: &wgpu::Buffer| held.size() >= size;
        if !self.staging.as_ref().is_some_and(fits) {
            self.staging = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("owed instance records"),
                size: size.next_power_of_two(),
                usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        let Some(staging) = &self.staging else { return };
        queue.write_buffer(staging, 0, &self.bytes);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("owed instance records"),
        });
        for run in self.runs.drain(..) {
            encoder.copy_buffer_to_buffer(
                staging,
                run.from as wgpu::BufferAddress,
                &run.onto,
                run.at,
                run.len as wgpu::BufferAddress,
            );
        }
        queue.submit([encoder.finish()]);
        self.bytes.clear();
    }
}

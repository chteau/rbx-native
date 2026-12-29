//! Getting a rendered texture back into system memory, in the call that
//! drew it when the GPU is quick enough, one frame behind when it is not.
//!
//! A texture-to-buffer copy is only *queued* by the CPU; the bytes exist once the
//! GPU has run it, and waiting for that with no limit idles the CPU for as
//! long as the GPU takes. So two buffers alternate, and a caller says how
//! long it can wait (see [`Target::ready`]): a host pacing itself to a
//! display would only sleep that time away, so a frame the GPU finishes
//! within it is handed back at once, a whole frame sooner. A frame that
//! takes longer is left in flight and the one before it handed back
//! instead, as [`Pace`] decides: one frame of latency then buys the entire
//! overlap. Where the CPU's part of a frame is next to nothing beside the
//! GPU's there is no overlap worth that latency, and the frame is waited for
//! however long it takes.

use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

/// What frames are drawn into: sRGB, with the GUI overlay compositing through
/// its non-sRGB twin (see `renderer::gui::pipeline::encoded`). A device that
/// cannot view a texture as another format (OpenGL) gets the twin alone, and
/// the resolve encodes in its shader instead (see `renderer::post`). The
/// bytes read back are the same encoded sRGB either way.
pub(crate) fn format(device: &wgpu::Device) -> wgpu::TextureFormat {
    if crate::gpu::views_other_formats(device) {
        wgpu::TextureFormat::Rgba8UnormSrgb
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    }
}
const BYTES_PER_PIXEL: u32 = 4;
const SLOTS: usize = 2;

/// The texture frames are drawn into, plus the buffers they are read back
/// through. Kept between frames and rebuilt only on a size change, which is what
/// makes a continuously redrawn embedded view affordable.
pub(super) struct Target {
    texture: wgpu::Texture,
    readback: [wgpu::Buffer; SLOTS],
    /// Which buffer the next copy goes to. The other one is where the frame
    /// being handed back this very moment lives.
    next: usize,
    size: (u32, u32),
}

/// A copy the GPU has been asked for, not yet mapped.
///
/// Must reach [`Target::collect`]: a slot left mapped is one the next copy into
/// it cannot use.
pub(super) struct Pending {
    slot: usize,
    /// Which submission has to have run for the bytes to be there. Waiting on
    /// this one rather than on the queue keeps the newer frame out of the wait.
    submission: wgpu::SubmissionIndex,
    mapped: Receiver<Result<(), wgpu::BufferAsyncError>>,
}

impl Target {
    /// A target of `format`, [`format`]'s for a frame or the format of
    /// a picture copied in whole.
    pub(super) fn new(
        device: &wgpu::Device,
        size: (u32, u32),
        format: wgpu::TextureFormat,
    ) -> Self {
        let twins = [format.remove_srgb_suffix()];
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rbxview offscreen"),
            size: extent(size),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            // `COPY_DST` for a picture drawn elsewhere and only read back
            // through here, a `ViewportFrame`'s bake (`Offscreen::viewport_frame`).
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST
                // For a window on this device (`Offscreen::draw_frame`).
                | wgpu::TextureUsages::TEXTURE_BINDING,
            // The GUI overlay composites through the non-sRGB twin of this
            // format (see `renderer::gui::pipeline::encoded`), where the
            // device has views of another format at all.
            view_formats: if crate::gpu::views_other_formats(device) {
                &twins
            } else {
                &[]
            },
        });
        let bytes = u64::from(padded_row(size.0 * BYTES_PER_PIXEL)) * u64::from(size.1);
        let readback = std::array::from_fn(|_| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("rbxview readback"),
                size: bytes,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        });

        Target {
            texture,
            readback,
            next: 0,
            size,
        }
    }

    pub(super) fn size(&self) -> (u32, u32) {
        self.size
    }

    /// What the renderer draws into. The texture rather than a view: the GUI
    /// overlay needs to make one of its own in the non-sRGB twin format.
    pub(super) fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    /// Queues the copy out of the drawn texture and asks for its mapping.
    pub(super) fn copy(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> Pending {
        let slot = self.next;
        self.next = (self.next + 1) % SLOTS;

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("rbxview readback"),
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback[slot],
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row(self.size.0 * BYTES_PER_PIXEL)),
                    rows_per_image: Some(self.size.1),
                },
            },
            extent(self.size),
        );
        let submission = queue.submit(std::iter::once(encoder.finish()));

        let (sender, mapped) = mpsc::channel();
        self.readback[slot]
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                // The receiver is dropped only if the wait below already failed.
                let _ = sender.send(result);
            });

        Pending {
            slot,
            submission,
            mapped,
        }
    }

    /// Whether the GPU has `pending`'s bytes ready, waiting up to `patience`
    /// for them, or as long as it takes with `None`.
    pub(super) fn ready(
        &self,
        device: &wgpu::Device,
        pending: &Pending,
        patience: Option<Duration>,
    ) -> bool {
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(pending.submission.clone()),
                timeout: patience,
            })
            .is_ok()
    }

    /// Lets go of a copy nobody will read: a newer one is already [`ready`],
    /// so this one's mapping has landed and only has to be undone for its
    /// buffer to take another copy.
    ///
    /// [`ready`]: Target::ready
    pub(super) fn skip(&self, pending: Pending) {
        self.readback[pending.slot].unmap();
    }

    /// Waits for `pending` and returns its tightly packed RGBA8 (sRGB) rows.
    pub(super) fn collect(
        &self,
        device: &wgpu::Device,
        pending: Pending,
    ) -> Result<Vec<u8>, String> {
        let mut pixels = Vec::new();
        self.collect_into(device, pending, &mut pixels, false)?;
        Ok(pixels)
    }

    /// [`Target::collect`] into `pixels`, whatever it held before, and in
    /// BGRA order when `bgra`: swapped row by row while the row is still in
    /// cache, rather than in a second pass over the whole frame.
    pub(super) fn collect_into(
        &self,
        device: &wgpu::Device,
        pending: Pending,
        pixels: &mut Vec<u8>,
        bgra: bool,
    ) -> Result<(), String> {
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(pending.submission),
                timeout: None,
            })
            .map_err(|err| format!("the GPU never finished the frame: {err}"))?;
        pending
            .mapped
            .recv()
            .map_err(|_| "the GPU dropped the readback callback".to_string())?
            .map_err(|err| format!("failed to map the rendered frame: {err}"))?;

        let buffer = &self.readback[pending.slot];
        let mapped = buffer
            .slice(..)
            .get_mapped_range()
            .map_err(|err| format!("failed to read back the frame: {err}"))?;

        let row = (self.size.0 * BYTES_PER_PIXEL) as usize;
        // A buffer handed back from the frame before is already this long,
        // so this writes nothing.
        pixels.resize(row * self.size.1 as usize, 0);
        let padded = mapped.chunks(padded_row(self.size.0 * BYTES_PER_PIXEL) as usize);
        for (to, from) in pixels.chunks_exact_mut(row).zip(padded) {
            if bgra {
                to_bgra(to, &from[..row]);
            } else {
                to.copy_from_slice(&from[..row]);
            }
        }

        // The mapped range must go out of scope before the buffer may be unmapped.
        drop(mapped);
        buffer.unmap();

        Ok(())
    }
}

/// Whether a frame is waited for in the call that queued it.
///
/// It is, until one misses the wait. Then the frames come back one behind
/// for a while, since a GPU that missed once will likely miss again and
/// every miss costs the wait for nothing; after that a frame is tried
/// again, and each further miss doubles the stretch before the next try.
#[derive(Debug, Default)]
pub(super) struct Pace {
    /// Frames left to hand back one behind before the next try.
    sitting_out: u32,
    /// How many the last miss sat out, zero when the last try made it.
    stretch: u32,
    /// Whether a frame that misses its try is waited for all the same, see
    /// [`Pace::waited`].
    alone: bool,
    /// Frames in a row that spoke for overlapping again.
    level: u32,
}

/// How many times the CPU's share of a frame the wait for the GPU has to be
/// before the two stop overlapping. At six, drawing one frame at a time costs
/// at most an eighth of the frame rate, and the picture is up to a whole
/// frame fresher: at 10 fps that is a tenth of a second off what a drag or a
/// turn of the camera lags behind the hand.
const LOPSIDED: u32 = 6;
/// And under how many they overlap again, once [`LEVEL_FRAMES`] in a row say
/// so. Well apart and slow on purpose: each switch back leaves one call with
/// no picture to hand over.
const LEVEL: u32 = 3;
const LEVEL_FRAMES: u32 = 8;

/// A first miss sits out half a second of frames at 60 a second.
const FIRST_STRETCH: u32 = 30;
/// And however often it misses, a try comes at least this often.
const LONGEST_STRETCH: u32 = 480;

impl Pace {
    /// Whether the frame just queued is worth waiting for.
    pub(super) fn tries(&mut self) -> bool {
        if self.sitting_out == 0 {
            return true;
        }
        self.sitting_out -= 1;
        false
    }

    /// A frame that was waited for came `in_time`, or did not.
    pub(super) fn came(&mut self, in_time: bool) {
        if in_time {
            self.stretch = 0;
        } else {
            self.stretch = (self.stretch * 2).clamp(FIRST_STRETCH, LONGEST_STRETCH);
            self.sitting_out = self.stretch;
        }
    }

    /// Whether to wait for the frame just queued whatever it takes.
    pub(super) fn alone(&self) -> bool {
        self.alone
    }

    /// A frame had the CPU `busy` this long since the one before it, then
    /// waiting `idle` for the GPU.
    pub(super) fn waited(&mut self, busy: Duration, idle: Duration) {
        let times = if self.alone { LEVEL } else { LOPSIDED };
        if idle >= busy * times && !idle.is_zero() {
            self.alone = true;
            self.level = 0;
        } else if self.alone {
            self.level += 1;
            self.alone = self.level < LEVEL_FRAMES;
        }
    }
}

/// How the frames of a continuously redrawn view come back: in the channel
/// order their consumer wants, and in buffers it hands back once done with
/// them, so a frame costs no allocation (and no page faults on a fresh one,
/// at 8 to 33 MB a frame).
#[derive(Default)]
pub(super) struct Stream {
    pub(super) bgra: bool,
    spare: Vec<Vec<u8>>,
}

/// More than a frame in flight each way is never needed; more spares than
/// that would only hold memory.
const SPARES: usize = 2;

impl Stream {
    pub(super) fn recycle(&mut self, pixels: Vec<u8>) {
        if self.spare.len() < SPARES {
            self.spare.push(pixels);
        }
    }

    pub(super) fn buffer(&mut self) -> Vec<u8> {
        self.spare.pop().unwrap_or_default()
    }
}

/// `from`'s RGBA pixels into `to` as BGRA. Whole pixels at a time, which
/// the compiler vectorises; swapping two bytes of each in place did not,
/// and cost as much as the copy.
fn to_bgra(to: &mut [u8], from: &[u8]) {
    for (to, from) in to
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(from.as_chunks::<4>().0)
    {
        let rgba = u32::from_le_bytes(*from);
        let bgra = rgba & 0xff00_ff00 | (rgba >> 16) & 0xff | (rgba & 0xff) << 16;
        *to = bgra.to_le_bytes();
    }
}

// Texture-to-buffer copies need every row aligned, so the readback rows are wider
// than the image and have to be trimmed afterwards.
fn padded_row(row: u32) -> u32 {
    let alignment = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    row.div_ceil(alignment) * alignment
}

fn extent(size: (u32, u32)) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: size.0,
        height: size.1,
        depth_or_array_layers: 1,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{padded_row, to_bgra, Pace, Stream, FIRST_STRETCH, LEVEL_FRAMES, LONGEST_STRETCH};

    /// How many frames in a row `pace` hands back one behind.
    fn sat_out(pace: &mut Pace) -> u32 {
        let mut frames = 0;
        while !pace.tries() {
            frames += 1;
        }
        frames
    }

    #[test]
    fn a_quick_gpu_has_every_frame_waited_for() {
        let mut pace = Pace::default();
        for _ in 0..1000 {
            assert!(pace.tries());
            pace.came(true);
        }
    }

    #[test]
    fn a_missed_wait_sits_out_a_stretch_that_doubles_with_every_miss() {
        let mut pace = Pace::default();
        assert!(pace.tries());
        pace.came(false);
        assert_eq!(sat_out(&mut pace), FIRST_STRETCH);
        pace.came(false);
        assert_eq!(sat_out(&mut pace), FIRST_STRETCH * 2);
        for _ in 0..10 {
            pace.came(false);
            sat_out(&mut pace);
        }
        pace.came(false);
        assert_eq!(sat_out(&mut pace), LONGEST_STRETCH, "but never for good");
    }

    #[test]
    fn a_frame_that_makes_it_again_forgets_the_misses() {
        let mut pace = Pace::default();
        pace.came(false);
        sat_out(&mut pace);
        pace.came(false);
        sat_out(&mut pace);
        pace.came(true);
        assert!(pace.tries(), "waited for again at once");
        pace.came(false);
        assert_eq!(
            sat_out(&mut pace),
            FIRST_STRETCH,
            "and the stretch starts over"
        );
    }

    #[test]
    fn a_frame_is_drawn_alone_only_beside_a_far_slower_gpu() {
        let ms = Duration::from_millis;
        let mut pace = Pace::default();
        assert!(!pace.alone());
        pace.waited(ms(5), ms(90));
        assert!(pace.alone(), "nothing to gain from overlapping 5 ms");
        // In between, or level but for a frame now and then: it stays.
        for _ in 0..LEVEL_FRAMES {
            pace.waited(ms(40), ms(60));
            pace.waited(ms(10), ms(40));
        }
        assert!(pace.alone());
        for _ in 0..LEVEL_FRAMES {
            assert!(pace.alone());
            pace.waited(ms(40), ms(60));
        }
        assert!(!pace.alone(), "the CPU's 40 ms fit under the GPU's");
        pace.waited(ms(10), ms(40));
        assert!(!pace.alone(), "not lopsided enough to begin");
        pace.waited(Duration::ZERO, Duration::ZERO);
        assert!(!pace.alone());
    }

    #[test]
    fn red_and_blue_swap_places() {
        let mut to = [0; 8];
        to_bgra(&mut to, &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(to, [3, 2, 1, 4, 7, 6, 5, 8]);
    }

    #[test]
    fn spares_are_handed_back_and_capped() {
        let mut stream = Stream::default();
        assert_eq!(stream.buffer().capacity(), 0);
        for _ in 0..3 {
            stream.recycle(Vec::with_capacity(16));
        }
        assert_eq!(stream.buffer().capacity(), 16);
        assert_eq!(stream.buffer().capacity(), 16);
        assert_eq!(stream.buffer().capacity(), 0, "only two were kept");
    }

    #[test]
    fn rows_are_padded_up_to_the_copy_alignment() {
        assert_eq!(padded_row(256), 256);
        assert_eq!(padded_row(1280 * 4), 1280 * 4);
        // 300 pixels wide: 1200 bytes rounds up to 1280.
        assert_eq!(padded_row(1200), 1280);
    }
}

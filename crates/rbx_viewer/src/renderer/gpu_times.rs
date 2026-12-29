//! What the GPU spends on each stretch of a frame, printed now and then when
//! `RBXVIEW_GPU_TIMES=1` is set: a slow frame on a laptop nobody here owns
//! says little from its frame rate alone. A window asks for the frame as a
//! whole, to pick its quality level by (see [`WHOLE`]).
//!
//! A mark is a pass of its own over a single pixel, timed as it ends: the
//! one place every backend can write a timestamp (Apple's GPUs take none
//! between passes). A stretch holds every pass encoded since the mark before
//! it. On a tile-based GPU neighbouring passes overlap a little; the sum is
//! right either way.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;

const VARIABLE: &str = "RBXVIEW_GPU_TIMES";
/// Marks one frame may leave, the opening one included.
const MARKS: u32 = 24;
const BYTES: u64 = MARKS as u64 * 8;
/// Measured frames averaged into one printed line.
const FRAMES: u32 = 60;

/// The mark that ends a frame. Without the variable set only this one and the
/// opening one are written: a pass each, where every stretch would have its
/// own.
pub(crate) const WHOLE: &str = "frame";

const FREE: u8 = 0;
const WAITING: u8 = 1;
const READY: u8 = 2;

/// What the device has to be opened with for the marks to be written:
/// nothing unless they were asked for, or are for a window, and the adapter
/// has them.
pub(crate) fn features(adapter: &wgpu::Adapter, window: bool) -> wgpu::Features {
    let wanted = wgpu::Features::TIMESTAMP_QUERY;
    if !window && !printed() {
        return wgpu::Features::empty();
    }
    if !adapter.features().contains(wanted) {
        if printed() {
            eprintln!("rbxview: this GPU driver cannot time its passes");
        }
        return wgpu::Features::empty();
    }
    wanted
}

fn printed() -> bool {
    std::env::var_os(VARIABLE).is_some()
}

pub(crate) struct GpuTimes {
    set: wgpu::QuerySet,
    pixel: wgpu::TextureView,
    resolved: wgpu::Buffer,
    read: wgpu::Buffer,
    /// Nanoseconds in a tick.
    period: f32,
    /// Where `read` is: only one measured frame is on its way at a time,
    /// and the frames meanwhile go unmeasured.
    state: Arc<AtomicU8>,
    /// This frame's marks, what came before each.
    marks: Vec<&'static str>,
    totals: Totals,
    printed: bool,
    /// How long the last frame measured took, until it is asked for.
    latest: Option<Duration>,
}

impl GpuTimes {
    /// `None` on a device opened without [`features`].
    pub(super) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY)
            .then(|| GpuTimes {
                set: device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("rbxview gpu times"),
                    ty: wgpu::QueryType::Timestamp,
                    count: MARKS,
                }),
                pixel: super::post::attachment(
                    device,
                    "rbxview gpu times",
                    (1, 1),
                    wgpu::TextureFormat::Rgba8Unorm,
                    1,
                ),
                resolved: buffer(
                    device,
                    wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                ),
                read: buffer(
                    device,
                    wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                ),
                period: queue.get_timestamp_period(),
                state: Arc::new(AtomicU8::new(FREE)),
                marks: Vec::new(),
                totals: Totals::default(),
                printed: printed(),
                latest: None,
            })
    }

    /// Ends the stretch called `label`. A frame's first mark opens it, and
    /// its label is never shown.
    pub(super) fn mark(&mut self, encoder: &mut wgpu::CommandEncoder, label: &'static str) {
        let index = self.marks.len() as u32;
        if !self.printed && index > 0 && label != WHOLE {
            return;
        }
        if self.state.load(Ordering::Acquire) == FREE && index < MARKS {
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rbxview gpu times"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.pixel,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                    query_set: &self.set,
                    beginning_of_pass_write_index: None,
                    end_of_pass_write_index: Some(index),
                }),
                ..Default::default()
            });
            self.marks.push(label);
        }
    }

    /// How long the GPU took over the last frame it has answered for, once.
    pub(super) fn take_latest(&mut self) -> Option<Duration> {
        self.latest.take()
    }

    /// The frame is all submitted: sends its marks on their way back, and
    /// counts in the ones that arrived.
    pub(super) fn finish(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        match self.state.load(Ordering::Acquire) {
            READY => self.collect(),
            FREE if self.marks.len() > 1 => {
                let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("rbxview gpu times"),
                });
                let count = self.marks.len() as u32;
                encoder.resolve_query_set(&self.set, 0..count, &self.resolved, 0);
                encoder.copy_buffer_to_buffer(&self.resolved, 0, &self.read, 0, BYTES);
                queue.submit(std::iter::once(encoder.finish()));
                self.state.store(WAITING, Ordering::Release);
                let state = self.state.clone();
                self.read
                    .slice(..)
                    .map_async(wgpu::MapMode::Read, move |result| {
                        // A failed map leaves it waiting: no more lines, and
                        // nothing else to do about it.
                        if result.is_ok() {
                            state.store(READY, Ordering::Release);
                        }
                    });
            }
            _ => {}
        }
    }

    fn collect(&mut self) {
        if let Ok(mapped) = self.read.slice(..).get_mapped_range() {
            let ticks: Vec<u64> = mapped
                .as_chunks::<8>()
                .0
                .iter()
                .map(|bytes| u64::from_le_bytes(*bytes))
                .collect();
            self.latest = whole(&self.marks, &ticks, self.period);
            if self.printed {
                self.totals.add(&self.marks, &ticks, self.period);
            }
        }
        self.read.unmap();
        self.marks.clear();
        self.state.store(FREE, Ordering::Release);
        if self.totals.frames >= FRAMES {
            eprintln!("rbxview: {}", std::mem::take(&mut self.totals).line());
        }
    }
}

/// From the opening mark to [`WHOLE`], or `None` for a frame without one.
fn whole(marks: &[&'static str], ticks: &[u64], period: f32) -> Option<Duration> {
    let last = marks.iter().rposition(|label| *label == WHOLE)?;
    // A driver may hand back a tick older than the one before it.
    let took = ticks.get(last)?.saturating_sub(*ticks.first()?);
    Some(Duration::from_nanos(
        (took as f64 * f64::from(period)) as u64,
    ))
}

fn buffer(device: &wgpu::Device, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rbxview gpu times"),
        size: BYTES,
        usage,
        mapped_at_creation: false,
    })
}

/// The nanoseconds of each stretch over some frames, in frame order.
#[derive(Default)]
struct Totals {
    frames: u32,
    spent: Vec<(&'static str, f64)>,
}

impl Totals {
    fn add(&mut self, marks: &[&'static str], ticks: &[u64], period: f32) {
        self.frames += 1;
        for (index, label) in marks.iter().enumerate().skip(1) {
            let Some(pair) = ticks.get(index - 1..=index) else {
                break;
            };
            // A driver may hand back a tick older than the one before it.
            let took = pair[1].saturating_sub(pair[0]) as f64 * f64::from(period);
            match self.spent.iter_mut().find(|(known, _)| known == label) {
                Some((_, total)) => *total += took,
                None => self.spent.push((label, took)),
            }
        }
    }

    fn line(&self) -> String {
        let ms = |ns: f64| ns / 1e6 / f64::from(self.frames.max(1));
        let all: f64 = self.spent.iter().map(|(_, ns)| ns).sum();
        let mut line = format!("GPU {:.3} ms a frame", ms(all));
        for (label, ns) in &self.spent {
            line.push_str(&format!(" · {label} {:.3}", ms(*ns)));
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::{whole, Totals, WHOLE};
    use std::time::Duration;

    #[test]
    fn a_whole_frame_runs_from_its_first_mark_to_its_last() {
        let ticks = [1_000, 2_000, 5_000];
        let marks = ["start", "scene", WHOLE];
        assert_eq!(
            whole(&marks, &ticks, 2.0),
            Some(Duration::from_nanos(8_000))
        );
        assert_eq!(whole(&marks[..2], &ticks, 2.0), None);
        assert_eq!(whole(&marks, &[9, 9, 3], 1.0), Some(Duration::ZERO));
    }

    #[test]
    fn a_line_averages_each_stretch_over_its_frames() {
        let mut totals = Totals::default();
        let marks = ["start", "scene", "resolve"];
        totals.add(&marks, &[0, 1_000_000, 1_500_000], 1.0);
        totals.add(&marks, &[0, 3_000_000, 3_500_000], 1.0);
        assert_eq!(
            totals.line(),
            "GPU 2.500 ms a frame · scene 2.000 · resolve 0.500"
        );
    }

    #[test]
    fn a_tick_that_runs_backwards_counts_for_nothing() {
        let mut totals = Totals::default();
        totals.add(&["start", "scene"], &[500, 100], 1.0);
        assert_eq!(totals.line(), "GPU 0.000 ms a frame · scene 0.000");
    }
}

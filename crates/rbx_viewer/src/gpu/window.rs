//! A graphics card opened for a window: the renderer draws on the very
//! device that shows the picture, so a frame never leaves the card.

use std::sync::Arc;

use super::{adapter, backend_order, instance_on, timed_device};

/// A window's surface and the device that draws for it.
pub struct WindowGpu {
    instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub surface: wgpu::Surface<'static>,
    /// Ready for [`wgpu::Surface::configure`] at the size asked for.
    pub config: wgpu::SurfaceConfiguration,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl WindowGpu {
    /// Opens the first backend that can draw in `window`, `size` pixels big.
    pub fn open<W>(window: &Arc<W>, size: (u32, u32)) -> Result<WindowGpu, String>
    where
        W: wgpu::rwh::HasDisplayHandle + std::fmt::Debug + Send + Sync + 'static,
        Arc<W>: Into<wgpu::SurfaceTarget<'static>>,
    {
        let mut why = "no graphics backend here".to_owned();
        for backends in backend_order() {
            match WindowGpu::on(backends, window, size) {
                Ok(gpu) => return Ok(gpu),
                Err(err) => {
                    eprintln!("rbxview: {backends:?}: {err}");
                    why = err;
                }
            }
        }
        Err(why)
    }

    /// A surface of the same device for `window` again: a phone takes it
    /// away from an app put aside.
    pub fn reopen<W>(&mut self, window: &Arc<W>) -> Result<(), String>
    where
        Arc<W>: Into<wgpu::SurfaceTarget<'static>>,
    {
        self.surface = (self.instance.create_surface(window.clone()))
            .map_err(|err| format!("could not draw in the window: {err}"))?;
        self.surface.configure(&self.device, &self.config);
        Ok(())
    }

    fn on<W>(
        backends: wgpu::Backends,
        window: &Arc<W>,
        size: (u32, u32),
    ) -> Result<WindowGpu, String>
    where
        W: wgpu::rwh::HasDisplayHandle + std::fmt::Debug + Send + Sync + 'static,
        Arc<W>: Into<wgpu::SurfaceTarget<'static>>,
    {
        let instance = instance_on(backends, Box::new(window.clone()));
        let surface = instance
            .create_surface(window.clone())
            .map_err(|err| format!("could not draw in the window: {err}"))?;
        let adapter = adapter(&instance, Some(&surface))?;
        let mut config = surface
            .get_default_config(&adapter, size.0.max(1), size.1.max(1))
            .ok_or("the graphics card can't show this window")?;
        config.format = plain(config.format, &surface.get_capabilities(&adapter).formats);
        let (device, queue) = timed_device(&adapter)?;
        Ok(WindowGpu {
            instance,
            adapter,
            surface,
            config,
            device,
            queue,
        })
    }
}

/// `format`, or the one of `offered` that is the same but for taking colours
/// as they are. Frames come encoded already, and a window that encodes what it
/// is given would do it again: AMD's cards offer such a one first, and showed
/// every game washed out.
fn plain(format: wgpu::TextureFormat, offered: &[wgpu::TextureFormat]) -> wgpu::TextureFormat {
    use wgpu::TextureFormat::{Bgra8Unorm, Rgba8Unorm};
    let same = format.remove_srgb_suffix();
    [same, Bgra8Unorm, Rgba8Unorm]
        .into_iter()
        .find(|plain| offered.contains(plain))
        .unwrap_or(format)
}

#[cfg(test)]
mod tests {
    use wgpu::TextureFormat::*;

    use super::plain;

    #[test]
    fn a_window_takes_colours_as_they_are() {
        // NVIDIA, AMD, and one with nothing but formats that encode.
        assert_eq!(plain(Bgra8Unorm, &[Bgra8Unorm, Bgra8UnormSrgb]), Bgra8Unorm);
        let amd = [Rgba8UnormSrgb, Rgba8Unorm, Rgba16Float];
        assert_eq!(plain(Rgba8UnormSrgb, &amd), Rgba8Unorm);
        assert_eq!(
            plain(Bgra8UnormSrgb, &[Bgra8UnormSrgb, Rgba8Unorm]),
            Rgba8Unorm
        );
        assert_eq!(plain(Bgra8UnormSrgb, &[Bgra8UnormSrgb]), Bgra8UnormSrgb);
    }
}

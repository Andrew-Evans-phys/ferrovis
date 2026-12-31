//! Makes a GIF or an MP4 of the scene, on a thread of its own, while the window
//! goes on.
//!
//! Every frame is drawn for its own moment, so that the movie is smooth however
//! long a frame takes. A script runs again from its start, by the clock of the
//! movie.

use std::f64::consts::TAU;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, channel, sync_channel};
use std::time::Duration;

use eframe::egui::{Rect, Vec2};
use eframe::egui_wgpu::wgpu;

use crate::block::Picture;
use crate::document::Document;
use crate::movie::{Format, Movie};
use crate::script::{Film, Trouble, film};
use crate::stage::{StageCallback, StageMesh, StageRenderer};
use crate::values::Values;

/// What to make.
pub struct Order {
    pub doc: Document,
    /// A script to run from its start, and the scripts whose functions it may
    /// use.
    pub script: Option<(String, Vec<String>)>,
    pub path: PathBuf,
    pub format: Format,
    /// The size of the picture in the window, in points, and the height of the
    /// movie in pixels. Lines and dots keep their size relative to the picture.
    pub view: Vec2,
    pub height: u32,
    pub seconds: f64,
    /// Go once around the scene.
    pub turn: bool,
    /// Let the scene's clock run. A script does this itself.
    pub play: bool,
}

impl Order {
    fn frames(&self) -> u32 {
        ((self.seconds * f64::from(self.format.rate())).round() as u32).max(1)
    }

    /// Even numbers, which H.264 needs, and not wider than it can be.
    fn size(&self) -> [u32; 2] {
        let wide = f64::from(self.height) * f64::from(self.view.x / self.view.y);
        let even = |n: f64| 2 * (n / 2.0).round() as u32;
        [even(wide).clamp(2, 3840), even(self.height.into())]
    }
}

/// An export that is on its way.
pub struct Export {
    pub path: PathBuf,
    frames: u32,
    done: Arc<AtomicU32>,
    cancel: Arc<AtomicBool>,
    result: Receiver<Result<(), String>>,
}

impl Export {
    pub fn start(
        order: Order,
        (device, queue): (wgpu::Device, wgpu::Queue),
        wake: impl Fn() + Send + 'static,
    ) -> Export {
        let (tell, result) = channel();
        let export = Export {
            path: order.path.clone(),
            frames: order.frames(),
            done: Arc::default(),
            cancel: Arc::default(),
            result,
        };
        let (done, cancel) = (export.done.clone(), export.cancel.clone());
        std::thread::spawn(move || {
            let made = make(&order, &device, &queue, &cancel, |n| {
                done.store(n, Ordering::Relaxed);
                wake();
            });
            let _ = tell.send(made);
            wake();
        });
        export
    }

    /// From 0 to 1.
    pub fn progress(&self) -> f32 {
        self.done.load(Ordering::Relaxed) as f32 / self.frames as f32
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// Cancels it, and gives it a moment to clean up.
    pub fn abandon(&self) {
        self.cancel();
        let _ = self.result.recv_timeout(Duration::from_secs(2));
    }

    /// Whether it is complete or has failed, once it is over.
    pub fn result(&self) -> Option<Result<(), String>> {
        self.result.try_recv().ok()
    }
}

/// How many frames to write at once.
const BATCH: usize = 8;

fn make(
    order: &Order,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    cancel: &Arc<AtomicBool>,
    done: impl Fn(u32),
) -> Result<(), String> {
    let failed = |e: io::Error| format!("Could not export: {e}");
    let size = order.size();
    let mut scenes = scenes(order, cancel);
    let mut studio = Studio::new(device, queue, size, order.view);
    let mut movie = Movie::new(&order.path, order.format, size).map_err(failed)?;
    let mut fill = || -> Result<(), String> {
        let mut batch = Vec::new();
        for i in 0..order.frames() {
            let doc = scenes(i);
            if cancel.load(Ordering::SeqCst) {
                return Err("Export canceled".into());
            }
            let mut doc = doc?;
            if order.turn {
                doc.camera.yaw += TAU * f64::from(i) / f64::from(order.frames());
            }
            let step = 1.0 / f64::from(order.format.rate());
            batch.push(studio.shoot(doc, if i == 0 { None } else { Some(step) })?);
            if batch.len() == BATCH || i + 1 == order.frames() {
                movie.add(&batch).map_err(failed)?;
                batch.clear();
            }
            done(i + 1);
        }
        Ok(())
    };
    let filled = fill();
    // The script, if there is one, has nothing more to do.
    cancel.store(true, Ordering::SeqCst);
    match filled {
        Ok(()) => movie.finish().map_err(failed),
        Err(e) => {
            movie.discard();
            Err(e)
        }
    }
}

/// Gives the scene of each frame, when asked for them in order.
fn scenes(
    order: &Order,
    cancel: &Arc<AtomicBool>,
) -> Box<dyn FnMut(u32) -> Result<Document, String>> {
    let step = 1.0 / f64::from(order.format.rate());
    let doc = order.doc.clone();
    let Some((text, library)) = order.script.clone() else {
        let play = order.play;
        return Box::new(move |i| {
            let mut doc = doc.clone();
            if play {
                doc.t += f64::from(i) * step;
            }
            Ok(doc)
        });
    };
    // A few ahead, no more.
    let (send, frames) = sync_channel(2);
    let cancel = cancel.clone();
    std::thread::Builder::new()
        .name("film".into())
        // As much as for the scripts in the window.
        .stack_size(16 << 20)
        .spawn(move || {
            let frame = send.clone();
            let made = Film {
                step,
                show: Box::new(move |d| frame.send(Ok(d.clone())).is_ok()),
                cancel,
            };
            if let Err(Trouble { text, line }) = film(text, library, doc, made) {
                let at = line.map_or(String::new(), |n| format!(", line {n}"));
                let _ = send.send(Err(format!("The script failed{at}: {text}")));
            }
        })
        .expect("a thread for the film");
    Box::new(move |_| {
        let got = frames.recv();
        got.unwrap_or_else(|_| Err("The script stopped".into()))
    })
}

/// Draws scenes into memory, as the window draws them on screen.
struct Studio {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: StageRenderer,
    texture: wgpu::Texture,
    buffer: wgpu::Buffer,
    /// Bytes per row in the buffer.
    row: u32,
    size: [u32; 2],
    /// The size in points, and pixels per point.
    view: Vec2,
    scale: f32,
    picture: Picture,
    values: Option<Values>,
    flow: f64,
}

impl Studio {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, size: [u32; 2], view: Vec2) -> Studio {
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let [width, height] = size;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("export"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let row = (4 * width).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("export"),
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let scale = height as f32 / view.y;
        Studio {
            device: device.clone(),
            queue: queue.clone(),
            renderer: StageRenderer::new(device, format),
            texture,
            buffer,
            row,
            size,
            // Exactly the shape of the movie, or the picture would be stretched.
            view: Vec2::new(width as f32, height as f32) / scale,
            scale,
            picture: Picture::default(),
            values: None,
            flow: 0.0,
        }
    }

    /// The picture of a scene, `passed` seconds after the last one, with four
    /// bytes per pixel.
    fn shoot(&mut self, mut doc: Document, passed: Option<f64>) -> Result<Vec<u8>, String> {
        let values = self.values.get_or_insert_with(|| Values::new(&doc));
        values.refresh(&mut doc);
        if doc.vectors.flows() {
            self.flow += passed.unwrap_or(0.0);
        }
        let view = values.view(&doc, self.flow);
        // The first one is there at once, instead of fading in.
        let seconds = passed.map_or(1000.0, |s| s as f32);
        let content = &values.content;
        let mesh = (self.picture).update(&view, self.view, self.scale, content, seconds);
        self.draw(mesh, view.style.glow)
    }

    fn draw(&mut self, mesh: Arc<StageMesh>, glow: f32) -> Result<Vec<u8>, String> {
        let rect = Rect::from_min_size(Default::default(), self.view);
        let mut call = StageCallback::new(0, mesh, rect, self.scale, glow);
        call.size_px = self.size;
        self.renderer.prepare(&self.device, &self.queue, &call);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let target = self.texture.create_view(&Default::default());
        self.renderer.paint_into(&mut encoder, &target, 0);
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.row),
                    rows_per_image: None,
                },
            },
            self.texture.size(),
        );
        self.queue.submit([encoder.finish()]);

        let lost = |e: &dyn std::fmt::Display| format!("Could not export: {e}");
        let (tell, ready) = channel();
        self.buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |r| {
                let _ = tell.send(r);
            });
        (self.device.poll(wgpu::PollType::wait_indefinitely())).map_err(|e| lost(&e))?;
        ready.recv().map_err(|e| lost(&e))?.map_err(|e| lost(&e))?;
        let bytes = self
            .buffer
            .slice(..)
            .get_mapped_range()
            .map_err(|e| lost(&e))?;
        let wide = 4 * self.size[0] as usize;
        let rows = bytes.chunks(self.row as usize);
        let picture = rows.flat_map(|r| &r[..wide]).copied().collect();
        drop(bytes);
        self.buffer.unmap();
        Ok(picture)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::task::{Context, Poll, Waker};

    /// These futures are ready soon, and nothing wakes for them.
    fn wait<T>(f: impl Future<Output = T>) -> T {
        let mut f = std::pin::pin!(f);
        loop {
            if let Poll::Ready(done) = f.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
                return done;
            }
            std::thread::yield_now();
        }
    }

    /// None on a machine without graphics.
    fn gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
        let instance = wgpu::Instance::default();
        let adapter = wait(instance.request_adapter(&Default::default())).ok()?;
        wait(adapter.request_device(&Default::default())).ok()
    }

    fn order(name: &str) -> Order {
        let dir = std::env::temp_dir().join(format!("ferrovis-{name}-{}", std::process::id()));
        Order {
            doc: Document::default(),
            script: None,
            path: dir.join("a.gif"),
            format: Format::Gif,
            view: Vec2::new(401.0, 300.0),
            height: 120,
            seconds: 0.4,
            turn: true,
            play: false,
        }
    }

    fn wait_for(e: &Export) -> Result<(), String> {
        e.result.recv().unwrap()
    }

    /// The colors of each frame.
    fn read(path: &std::path::Path) -> Vec<Vec<u8>> {
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut read = options.read_info(File::open(path).unwrap()).unwrap();
        assert_eq!((read.width(), read.height()), (160, 120));
        let mut all = Vec::new();
        while let Some(f) = read.read_next_frame().unwrap() {
            all.push(f.buffer.to_vec());
        }
        all
    }

    #[test]
    fn exports_what_moves() {
        let Some(gpu) = gpu() else { return };
        let turning = order("turn");
        let mut still = order("still");
        still.turn = false;
        let mut script = order("script");
        script.turn = false;
        script.script = Some(("fn frame(t) { s1.x = 20 * t; }".into(), Vec::new()));
        for (order, moves) in [(turning, true), (still, false), (script, true)] {
            let dir = order.path.parent().unwrap().to_path_buf();
            let e = Export::start(order, gpu.clone(), || {});
            wait_for(&e).unwrap();
            assert_eq!(e.progress(), 1.0);
            let all = read(&e.path);
            assert_eq!(all.len(), 10);
            assert!(all[0].iter().any(|&b| b > 100 && b < 255), "all is black");
            assert_eq!(all[0] != all[5], moves);
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn a_failed_or_canceled_export_leaves_nothing() {
        let Some(gpu) = gpu() else { return };
        let mut broken = order("broken");
        broken.script = Some(("wait(0.1);\nfoo.x = 1;".into(), Vec::new()));
        let mut endless = order("endless");
        endless.script = Some(("loop {}".into(), Vec::new()));
        for (order, cancel, why) in [(broken, false, "line 2"), (endless, true, "canceled")] {
            let dir = order.path.parent().unwrap().to_path_buf();
            let e = Export::start(order, gpu.clone(), || {});
            if cancel {
                e.cancel();
            }
            let told = wait_for(&e).unwrap_err();
            assert!(told.contains(why), "{told}");
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}

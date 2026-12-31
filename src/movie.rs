//! Writes GIFs and MP4s.
//!
//! A GIF is written here. For an MP4 the frames go into a simple movie of JPEG
//! pictures, which `avconvert`, a part of macOS, turns into H.264.

use std::fs::File;
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::parallel;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Format {
    Gif,
    Mp4,
}

/// What this system can write.
pub const FORMATS: &[Format] = if cfg!(target_os = "macos") {
    &[Format::Mp4, Format::Gif]
} else {
    &[Format::Gif]
};

impl Format {
    pub fn ending(self) -> &'static str {
        match self {
            Format::Gif => "gif",
            Format::Mp4 => "mp4",
        }
    }

    /// Frames per second. A GIF counts in hundredths of a second.
    pub fn rate(self) -> u32 {
        match self {
            Format::Gif => 25,
            Format::Mp4 => 30,
        }
    }
}

/// A movie that is being written. It gets its name when it is complete.
pub struct Movie {
    path: PathBuf,
    draft: PathBuf,
    size: [u32; 2],
    writer: Writer,
}

enum Writer {
    Gif(Box<gif::Encoder<BufWriter<File>>>),
    Mov(Mov),
}

impl Movie {
    pub fn new(path: &Path, format: Format, size: [u32; 2]) -> io::Result<Movie> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let draft = beside(path, if format == Format::Gif { "gif" } else { "mov" });
        let file = BufWriter::new(File::create(&draft)?);
        let writer = match format {
            Format::Gif => {
                let [w, h] = size.map(|n| n as u16);
                let mut gif = gif::Encoder::new(file, w, h, &[]).map_err(io::Error::other)?;
                gif.set_repeat(gif::Repeat::Infinite)
                    .map_err(io::Error::other)?;
                Writer::Gif(Box::new(gif))
            }
            Format::Mp4 => Writer::Mov(Mov::new(file, size, format.rate())?),
        };
        Ok(Movie {
            path: path.into(),
            draft,
            size,
            writer,
        })
    }

    /// Adds frames, each with four bytes per pixel. Several at once are faster.
    pub fn add(&mut self, frames: &[Vec<u8>]) -> io::Result<()> {
        let [w, h] = self.size.map(|n| n as u16);
        match &mut self.writer {
            Writer::Gif(gif) => {
                let made = parallel::map(frames, |f| {
                    let mut frame = gif::Frame::from_rgba_speed(w, h, &mut f.clone(), 10);
                    frame.delay = (100 / Format::Gif.rate()) as u16;
                    frame.make_lzw_pre_encoded();
                    frame
                });
                for frame in &made {
                    gif.write_lzw_pre_encoded_frame(frame)
                        .map_err(io::Error::other)?;
                }
            }
            Writer::Mov(mov) => {
                let made = parallel::map(frames, |f| {
                    let mut out = Vec::new();
                    let mut jpeg = jpeg_encoder::Encoder::new(&mut out, 95);
                    // Thin colored lines need the color of every pixel.
                    jpeg.set_sampling_factor(jpeg_encoder::SamplingFactor::F_1_1);
                    jpeg.encode(f, w, h, jpeg_encoder::ColorType::Rgba)
                        .map(|_| out)
                });
                for picture in made {
                    mov.add(&picture.map_err(io::Error::other)?)?;
                }
            }
        }
        Ok(())
    }

    /// Completes the file and gives it its name.
    pub fn finish(self) -> io::Result<()> {
        match self.writer {
            Writer::Gif(gif) => {
                gif.into_inner().map_err(io::Error::other)?.flush()?;
                std::fs::rename(&self.draft, &self.path)
            }
            Writer::Mov(mov) => {
                mov.finish()?;
                let done = beside(&self.path, "mp4");
                let made = convert(&self.draft, &done);
                let _ = std::fs::remove_file(&self.draft);
                made.and_then(|_| std::fs::rename(&done, &self.path))
                    .inspect_err(|_| {
                        let _ = std::fs::remove_file(&done);
                    })
            }
        }
    }

    /// Leaves nothing behind.
    pub fn discard(self) {
        drop(self.writer);
        let _ = std::fs::remove_file(&self.draft);
    }
}

/// A hidden file next to `path`, for what isn't complete.
fn beside(path: &Path, ending: &str) -> PathBuf {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!(".{name}.draft.{ending}"))
}

fn convert(from: &Path, to: &Path) -> io::Result<()> {
    let ran = std::process::Command::new("/usr/bin/avconvert")
        .arg("--source")
        .arg(from)
        .arg("--output")
        .arg(to)
        .args(["--preset", "PresetHighestQuality", "--replace"])
        .output()?;
    if ran.status.success() && to.exists() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&ran.stderr);
    let why = why.trim().lines().last().unwrap_or("no reason given");
    Err(io::Error::other(format!("avconvert failed: {why}")))
}

/// A QuickTime movie with one track of JPEG pictures. All its parts are boxes: a
/// length, a name of four letters, and what is in it.
struct Mov {
    file: BufWriter<File>,
    size: [u32; 2],
    rate: u32,
    /// Where the pictures start, and where the next one goes.
    start: u64,
    end: u64,
    lengths: Vec<u32>,
}

impl Mov {
    fn new(mut file: BufWriter<File>, size: [u32; 2], rate: u32) -> io::Result<Mov> {
        let kind = atom(b"ftyp", &[b"qt  ", &[0; 4], b"qt  "]);
        file.write_all(&kind)?;
        // The length is filled in at the end. It is a long one, which the 1 says.
        file.write_all(&[0, 0, 0, 1])?;
        file.write_all(b"mdat")?;
        file.write_all(&[0; 8])?;
        let start = kind.len() as u64 + 16;
        Ok(Mov {
            file,
            size,
            rate,
            start,
            end: start,
            lengths: Vec::new(),
        })
    }

    fn add(&mut self, picture: &[u8]) -> io::Result<()> {
        self.file.write_all(picture)?;
        self.lengths.push(picture.len() as u32);
        self.end += picture.len() as u64;
        Ok(())
    }

    fn finish(mut self) -> io::Result<()> {
        self.file.write_all(&self.index())?;
        self.file.seek(SeekFrom::Start(self.start - 8))?;
        let length = self.end - self.start + 16;
        self.file.write_all(&length.to_be_bytes())?;
        self.file.flush()
    }

    /// Says where each picture is and how long it shows.
    fn index(&self) -> Vec<u8> {
        let count = self.lengths.len() as u32;
        let [w, h] = self.size;
        // Nothing is turned or stretched.
        let one = 0x1_0000;
        let matrix = words(&[one, 0, 0, 0, one, 0, 0, 0, 0x4000_0000]);

        // Colors are sRGB, stored the way of JPEG. Without this they come out
        // wrong, reds the most.
        let colors = atom(b"colr", &[b"nclc", &[0, 1, 0, 13, 0, 6]]);
        let picture = atom(
            b"jpeg",
            &[
                &[0, 0, 0, 0, 0, 0, 0, 1],
                &[0; 16],
                &words(&[w << 16 | h, 72 << 16, 72 << 16, 0]),
                // One picture per sample, no name, 24 bits, no palette.
                &[0, 1],
                &[0; 32],
                &[0, 24, 255, 255],
                &colors,
            ],
        );
        let mut at = self.start;
        let places: Vec<u8> = (self.lengths.iter())
            .flat_map(|&n| {
                let here = at.to_be_bytes();
                at += u64::from(n);
                here
            })
            .collect();
        let samples = atom(
            b"stbl",
            &[
                &atom(b"stsd", &[&words(&[0, 1]), &picture]),
                &atom(b"stts", &[&words(&[0, 1, count, 1])]),
                &atom(b"stsc", &[&words(&[0, 1, 1, 1, 1])]),
                &atom(b"stsz", &[&words(&[0, 0, count]), &words(&self.lengths)]),
                &atom(b"co64", &[&words(&[0, count]), &places]),
            ],
        );
        let here = atom(b"url ", &[&words(&[1])]);
        let media = atom(
            b"minf",
            &[
                &atom(b"vmhd", &[&words(&[1, 0, 0])]),
                &atom(b"dinf", &[&atom(b"dref", &[&words(&[0, 1]), &here])]),
                &samples,
            ],
        );
        let track = atom(
            b"trak",
            &[
                &atom(
                    b"tkhd",
                    &[
                        &words(&[3, 0, 0, 1, 0, count, 0, 0, 0, 0]),
                        &matrix,
                        &words(&[w << 16, h << 16]),
                    ],
                ),
                &atom(
                    b"mdia",
                    &[
                        &atom(b"mdhd", &[&words(&[0, 0, 0, self.rate, count, 0])]),
                        &atom(b"hdlr", &[&[0; 8], b"vide", &[0; 13]]),
                        &media,
                    ],
                ),
            ],
        );
        let header = atom(
            b"mvhd",
            &[
                &words(&[0, 0, 0, self.rate, count, one]),
                &[1, 0],
                &[0; 10],
                &matrix,
                &[0; 24],
                &words(&[2]),
            ],
        );
        atom(b"moov", &[&header, &track])
    }
}

fn atom(name: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let inside = parts.concat();
    let length = inside.len() as u32 + 8;
    [&length.to_be_bytes()[..], name, &inside].concat()
}

fn words(list: &[u32]) -> Vec<u8> {
    list.iter().flat_map(|w| w.to_be_bytes()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames() -> Vec<Vec<u8>> {
        let shade =
            |i: u32| (0..64 * 48).flat_map(move |p| [(p % 64) as u8 * 4, 40 * i as u8, 90, 255]);
        (0..5).map(|i| shade(i).collect()).collect()
    }

    fn folder(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("ferrovis-{name}-{}", std::process::id()))
    }

    #[test]
    fn a_gif_has_its_frames() {
        let dir = folder("gif");
        let path = dir.join("a.gif");
        let mut movie = Movie::new(&path, Format::Gif, [64, 48]).unwrap();
        movie.add(&frames()).unwrap();
        assert!(!path.exists(), "it isn't complete");
        movie.finish().unwrap();
        let mut read = gif::DecodeOptions::new()
            .read_info(File::open(&path).unwrap())
            .unwrap();
        assert_eq!((read.width(), read.height()), (64, 48));
        let mut count = 0;
        while let Some(f) = read.read_next_frame().unwrap() {
            assert_eq!(f.delay, 4);
            count += 1;
        }
        assert_eq!(count, 5);

        let mut movie = Movie::new(&path, Format::Gif, [64, 48]).unwrap();
        movie.add(&frames()).unwrap();
        movie.discard();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn an_mp4_is_one() {
        let dir = folder("mp4");
        let path = dir.join("a.mp4");
        let mut movie = Movie::new(&path, Format::Mp4, [64, 48]).unwrap();
        movie.add(&frames()).unwrap();
        movie.finish().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[4..8], b"ftyp");
        assert!(bytes.windows(4).any(|w| w == b"avc1"), "H.264");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

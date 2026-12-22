//! PDFs as Windows itself draws them.

use std::path::Path;

use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream};
use windows::core::Result;

use super::Drawn;

pub const DRAWS: bool = true;

pub struct Document(PdfDocument);

impl Document {
    pub fn open(path: &Path) -> Option<Self> {
        let bytes = std::fs::read(path).ok()?;
        load(&bytes).ok().map(Self)
    }

    pub fn sizes(&self, most: usize) -> Vec<[f32; 2]> {
        let count = self.0.PageCount().unwrap_or_default().min(most as u32);
        let size = |at| -> Result<[f32; 2]> {
            let size = self.0.GetPage(at)?.Size()?;
            Ok([size.Width.max(1.0), size.Height.max(1.0)])
        };
        (0..count).map_while(|at| size(at).ok()).collect()
    }

    pub fn draw(&self, at: usize, wide: u32) -> Option<Drawn> {
        draw(&self.0, at as u32, wide).ok().map(Drawn::File)
    }
}

/// From memory, so that the file can be written meanwhile.
fn load(bytes: &[u8]) -> Result<PdfDocument> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    PdfDocument::LoadFromStreamAsync(&stream)?.join()
}

/// The page as a PNG, this many dots wide.
fn draw(document: &PdfDocument, at: u32, wide: u32) -> Result<Vec<u8>> {
    let options = PdfPageRenderOptions::new()?;
    options.SetDestinationWidth(wide)?;
    let stream = InMemoryRandomAccessStream::new()?;
    document.GetPage(at)?.RenderWithOptionsToStreamAsync(&stream, &options)?.join()?;
    let long = stream.Size()? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(long)?.join()?;
    let mut bytes = vec![0; long as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

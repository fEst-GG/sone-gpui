use std::sync::{Arc, Mutex, RwLock};

use gst::prelude::*;
use gstreamer as gst;
use gstreamer_app as gst_app;

const URI_PREFIX: &str = "appsrc://";
const BLOCK_SIZE_BYTES: u32 = 64 * 1024;

pub trait MediaReader: Send {
    fn size_bytes(&self) -> u64;
    fn read_at(&mut self, offset: u64, buffer: &mut [u8]) -> Result<usize, String>;
}

pub trait MediaOpener: Send + Sync {
    fn open(&self, media_id: &str) -> Result<Box<dyn MediaReader>, String>;
}

pub fn make_local_uri(media_id: &str) -> String {
    format!("{URI_PREFIX}{media_id}")
}

pub(crate) fn is_local_uri(uri: &str) -> bool {
    uri.starts_with(URI_PREFIX)
}

#[derive(Clone, Default)]
pub(crate) struct LocalMedia(Arc<RwLock<Option<Arc<dyn MediaOpener>>>>);

struct ReadCursor {
    reader: Box<dyn MediaReader>,
    offset: u64,
}

impl LocalMedia {
    pub(crate) fn set_opener(&self, opener: Arc<dyn MediaOpener>) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = Some(opener);
    }

    pub(crate) fn open(&self, uri: &str) -> Result<Box<dyn MediaReader>, String> {
        let opener = self.0.read().unwrap_or_else(|e| e.into_inner()).clone();
        let opener = opener.ok_or("local media is not available")?;
        opener.open(uri.trim_start_matches(URI_PREFIX))
    }

    pub(crate) fn connect(&self, decodebin: &gst::Element, uri: &str) -> Result<(), String> {
        let reader = self.open(uri)?;
        let cursor = Arc::new(Mutex::new(Some(ReadCursor { reader, offset: 0 })));
        decodebin.connect("source-setup", false, move |values| {
            let source = values.get(1)?.get::<gst::Element>().ok()?;
            let source = source.downcast::<gst_app::AppSrc>().ok()?;
            let cursor = cursor.lock().unwrap_or_else(|e| e.into_inner()).take()?;
            feed(&source, cursor);
            None
        });
        Ok(())
    }
}

fn feed(source: &gst_app::AppSrc, cursor: ReadCursor) {
    source.set_format(gst::Format::Bytes);
    source.set_stream_type(gst_app::AppStreamType::RandomAccess);
    source.set_size(cursor.reader.size_bytes() as i64);
    source.set_property("blocksize", BLOCK_SIZE_BYTES);
    let cursor = Arc::new(Mutex::new(cursor));
    let seek_cursor = cursor.clone();
    source.set_callbacks(
        gst_app::AppSrcCallbacks::builder()
            .need_data(move |source, length| push_data(source, &cursor, length))
            .seek_data(move |_, offset| {
                seek_cursor.lock().unwrap_or_else(|e| e.into_inner()).offset = offset;
                true
            })
            .build(),
    );
}

fn push_data(source: &gst_app::AppSrc, cursor: &Mutex<ReadCursor>, length: u32) {
    let mut cursor = cursor.lock().unwrap_or_else(|e| e.into_inner());
    let length = match length {
        0 | u32::MAX => BLOCK_SIZE_BYTES,
        // In pull mode a buffer of another size than requested counts as a short read,
        // which demuxers take for the end of the file.
        length => length,
    };
    let offset = cursor.offset;
    let mut bytes = vec![0; length as usize];
    match cursor.reader.read_at(offset, &mut bytes) {
        Ok(0) => {
            let _ = source.end_of_stream();
        }
        Ok(count) => {
            bytes.truncate(count);
            cursor.offset += count as u64;
            drop(cursor);
            let mut buffer = gst::Buffer::from_mut_slice(bytes);
            if let Some(buffer) = buffer.get_mut() {
                buffer.set_offset(offset);
            }
            let _ = source.push_buffer(buffer);
        }
        Err(message) => {
            gst::element_error!(source, gst::ResourceError::Read, ("{message}"));
            let _ = source.end_of_stream();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;

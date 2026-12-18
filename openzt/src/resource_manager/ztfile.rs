use std::{ffi::CString, fmt, path::Path, str};

use anyhow::{anyhow, Context};
use openzt_configparser::ini::{Ini, WriteOptions};

use crate::{
    animation::Animation,
    resource_manager::{
        bfresourcemgr::BFResourcePtr,
        lazyresourcemap::{deref_resource_ptr, increment_ref_ptr, peek_file_ptr, replace_resource_data},
    },
    util::ref_from_memory,
};

/// File contents handed to the resource map. The `u32` is a size hint that callers do not keep accurate (several pass
/// 0); `ztfile_to_raw_resource` ignores it and sizes the resource from the data itself.
#[derive(Debug, Clone)]
pub enum ZTFile {
    Text(CString, ZTFileType, u32),
    RawBytes(Box<[u8]>, ZTFileType, u32),
}

#[derive(Debug, Clone, Copy)]
pub enum ZTFileType {
    Ai,
    Ani,
    Cfg,
    Lyt,
    Scn,
    Uca,
    Ucs,
    Ucb,
    Ini,
    Txt,
    Toml,
    Animation,
    Palette,
    Tga,
    Wav,
    Lle,
    Bmp,
    Zoo,
}

impl ZTFileType {
    /// Text types are read by vanilla as C strings, so their data is NUL-terminated (see [`alloc_text_data`]).
    pub fn is_text(self) -> bool {
        matches!(
            self,
            ZTFileType::Ai
                | ZTFileType::Ani
                | ZTFileType::Cfg
                | ZTFileType::Lyt
                | ZTFileType::Scn
                | ZTFileType::Uca
                | ZTFileType::Ucs
                | ZTFileType::Ucb
                | ZTFileType::Ini
                | ZTFileType::Txt
                | ZTFileType::Toml
        )
    }
}

impl fmt::Display for ZTFileType {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ZTFileType::Animation => write!(f, "animation"),
            ZTFileType::Palette => write!(f, "palette"),
            ZTFileType::Ani => write!(f, "ani"),
            ZTFileType::Ai => write!(f, "ai"),
            ZTFileType::Cfg => write!(f, "cfg"),
            ZTFileType::Lyt => write!(f, "lyt"),
            ZTFileType::Scn => write!(f, "scn"),
            ZTFileType::Uca => write!(f, "uca"),
            ZTFileType::Ucs => write!(f, "ucs"),
            ZTFileType::Ucb => write!(f, "ucb"),
            ZTFileType::Ini => write!(f, "ini"),
            ZTFileType::Txt => write!(f, "txt"),
            ZTFileType::Toml => write!(f, "toml"),
            ZTFileType::Tga => write!(f, "tga"),
            ZTFileType::Wav => write!(f, "wav"),
            ZTFileType::Lle => write!(f, "lle"),
            ZTFileType::Bmp => write!(f, "bmp"),
            ZTFileType::Zoo => write!(f, "zoo"),
        }
    }
}

impl TryFrom<&Path> for ZTFileType {
    type Error = &'static str;

    fn try_from(path: &Path) -> Result<Self, Self::Error> {
        let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
        Ok(match extension.to_str().unwrap_or_default() {
            "ai" => ZTFileType::Ai,
            "ani" => ZTFileType::Ani,
            "cfg" => ZTFileType::Cfg,
            "lyt" => ZTFileType::Lyt,
            "scn" => ZTFileType::Scn,
            "uca" => ZTFileType::Uca,
            "ucs" => ZTFileType::Ucs,
            "ucb" => ZTFileType::Ucb,
            "ini" => ZTFileType::Ini,
            "txt" => ZTFileType::Txt,
            "toml" => ZTFileType::Toml,
            "tga" => ZTFileType::Tga,
            "wav" => ZTFileType::Wav,
            "lle" => ZTFileType::Lle,
            "bmp" => ZTFileType::Bmp,
            "pal" => ZTFileType::Palette,
            "zoo" => ZTFileType::Zoo,
            "" => ZTFileType::Animation,
            _ => return Err("Invalid file type"),
        })
    }
}

impl ZTFile {
    pub fn builder() -> ZTFileBuilder<false, false, false, false> {
        ZTFileBuilder {
            file_name: None,
            file_size: None,
            type_: None,
            raw_data: None,
            cstring_data: None,
        }
    }
}

pub struct ZTFileBuilder<const HAS_FILE_NAME: bool, const HAS_FILE_SIZE: bool, const HAS_TYPE: bool, const HAS_DATA: bool> {
    file_name: Option<String>,
    file_size: Option<u32>,
    type_: Option<ZTFileType>,
    raw_data: Option<Box<[u8]>>,
    cstring_data: Option<CString>,
}

impl<const HAS_FILE_NAME: bool, const HAS_FILE_SIZE: bool, const HAS_TYPE: bool, const HAS_DATA: bool>
    ZTFileBuilder<HAS_FILE_NAME, HAS_FILE_SIZE, HAS_TYPE, HAS_DATA>
{
    pub fn file_name(self, file_name: String) -> ZTFileBuilder<true, HAS_FILE_SIZE, HAS_TYPE, HAS_DATA> {
        ZTFileBuilder {
            file_name: Some(file_name),
            file_size: self.file_size,
            type_: self.type_,
            raw_data: self.raw_data,
            cstring_data: self.cstring_data,
        }
    }

    pub fn file_size(self, file_size: u32) -> ZTFileBuilder<HAS_FILE_NAME, true, HAS_TYPE, HAS_DATA> {
        ZTFileBuilder {
            file_name: self.file_name,
            file_size: Some(file_size),
            type_: self.type_,
            raw_data: self.raw_data,
            cstring_data: self.cstring_data,
        }
    }

    pub fn type_(self, type_: ZTFileType) -> ZTFileBuilder<HAS_FILE_NAME, HAS_FILE_SIZE, true, HAS_DATA> {
        ZTFileBuilder {
            file_name: self.file_name,
            file_size: self.file_size,
            type_: Some(type_),
            raw_data: self.raw_data,
            cstring_data: self.cstring_data,
        }
    }
}

impl<const HAS_FILE_NAME: bool, const HAS_FILE_SIZE: bool, const HAS_TYPE: bool> ZTFileBuilder<HAS_FILE_NAME, HAS_FILE_SIZE, HAS_TYPE, false> {
    pub fn raw_data(self, raw_data: Box<[u8]>) -> ZTFileBuilder<HAS_FILE_NAME, HAS_FILE_SIZE, HAS_TYPE, true> {
        ZTFileBuilder {
            file_name: self.file_name,
            file_size: self.file_size,
            type_: self.type_,
            raw_data: Some(raw_data),
            cstring_data: self.cstring_data,
        }
    }

    pub fn cstring_data(self, cstring_data: CString) -> ZTFileBuilder<HAS_FILE_NAME, HAS_FILE_SIZE, HAS_TYPE, true> {
        ZTFileBuilder {
            file_name: self.file_name,
            file_size: self.file_size,
            type_: self.type_,
            raw_data: self.raw_data,
            cstring_data: Some(cstring_data),
        }
    }
}

impl ZTFileBuilder<true, true, true, true> {
    pub fn build(self) -> ZTFile {
        if self.raw_data.is_some() {
            unsafe { ZTFile::RawBytes(self.raw_data.unwrap_unchecked(), self.type_.unwrap_unchecked(), self.file_size.unwrap_unchecked()) }
        } else {
            unsafe { ZTFile::Text(self.cstring_data.unwrap_unchecked(), self.type_.unwrap_unchecked(), self.file_size.unwrap_unchecked()) }
        }
    }
}

// ---- Resource data ownership ----
//
// Every resource in the map owns its data as a `Box<[u8]>` allocated by the functions below, and nothing else:
// - binary types: exactly `content_size` bytes;
// - text types: `content_size` bytes of text followed by one NUL, so `content_size + 1` bytes, which vanilla can
//   read as a C string whatever the file contained.
// The size of the allocation is therefore always derivable from `content_size`, which is what lets the map free
// the data. Anything that changes `data_ptr` must allocate through these functions and change `content_size` with it.

/// Backing for a zero-length binary resource: `Box<[u8]>` of length 0 owns no allocation, but vanilla may still
/// be handed the pointer, so it points at readable memory.
static EMPTY_DATA: [u8; 1] = [0];

/// Allocates the data of a text resource: `text` plus a terminating NUL. Returns the data pointer; the
/// resource's `content_size` is `text.len()`.
pub(crate) fn alloc_text_data(text: &[u8]) -> u32 {
    let mut buffer = Vec::with_capacity(text.len() + 1);
    buffer.extend_from_slice(text);
    buffer.push(0);
    Box::into_raw(buffer.into_boxed_slice()) as *mut u8 as u32
}

/// Allocates the data of a binary resource; its `content_size` is `data.len()`.
pub(crate) fn alloc_binary_data(data: Box<[u8]>) -> u32 {
    if data.is_empty() {
        return EMPTY_DATA.as_ptr() as u32;
    }
    Box::into_raw(data) as *mut u8 as u32
}

/// Frees data made by [`alloc_text_data`].
///
/// # Safety
/// `data_ptr` came from `alloc_text_data` and `content_size` is the length of the text it was given.
pub(crate) unsafe fn free_text_data(data_ptr: u32, content_size: u32) {
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(data_ptr as *mut u8, content_size as usize + 1)) });
}

/// Frees data made by [`alloc_binary_data`].
///
/// # Safety
/// `data_ptr` came from `alloc_binary_data` and `content_size` is the length of the data it was given.
pub(crate) unsafe fn free_binary_data(data_ptr: u32, content_size: u32) {
    if content_size == 0 {
        return;
    }
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(data_ptr as *mut u8, content_size as usize)) });
}

/// Keeps a resource loaded and referenced while a patch helper works on it, so an unload pass triggered by anything the
/// modifier looks up cannot free the data being read.
struct ResourceHold(Option<u32>);

impl ResourceHold {
    /// Loads `file_name` if needed and takes a reference on it. Returns the `BFResourcePtr` address too.
    fn acquire(file_name: &str) -> anyhow::Result<(Self, u32)> {
        let resource_ptr = peek_file_ptr(file_name).ok_or_else(|| anyhow!("File not found: {}", file_name))?;
        Ok((Self(increment_ref_ptr(resource_ptr).then_some(resource_ptr)), resource_ptr))
    }
}

impl Drop for ResourceHold {
    fn drop(&mut self) {
        if let Some(resource_ptr) = self.0 {
            deref_resource_ptr(resource_ptr);
        }
    }
}

/// Installs `new_data` (from `alloc_text_data` or `alloc_binary_data`) as the data of `file_name`, or frees it if that fails.
fn install_data(file_name: &str, new_data: u32, new_size: usize, text: bool) -> anyhow::Result<()> {
    let result = u32::try_from(new_size)
        .map_err(|_| anyhow!("New data for {} is too large ({} bytes)", file_name, new_size))
        .and_then(|size| replace_resource_data(file_name, new_data, size));
    if result.is_err() {
        // `replace_resource_data` took no ownership: `new_data` is still ours (`new_size` fits `u32` whenever it was allocated).
        if text {
            unsafe { free_text_data(new_data, new_size as u32) };
        } else {
            unsafe { free_binary_data(new_data, new_size as u32) };
        }
    }
    result
}

/// Parses the resource `file_name` as an ini, applies `modifier` and installs the result as the resource's data.
/// On any error the resource is left as it was.
pub fn modify_ztfile_as_ini<F>(file_name: &str, modifier: F) -> anyhow::Result<()>
where
    F: Fn(&mut Ini) -> anyhow::Result<()>,
{
    let (_hold, resource_ptr) = ResourceHold::acquire(file_name)?;
    let file = unsafe { ref_from_memory::<BFResourcePtr>(resource_ptr) };

    // Read exactly `content_size` bytes, stopping at an embedded NUL as `strlen` would.
    let raw = unsafe { std::slice::from_raw_parts(file.data_ptr as *const u8, file.content_size as usize) };
    let bytes = raw.split(|&b| b == 0).next().unwrap_or(raw);
    let decoded_string = crate::encoding_utils::decode_game_text(bytes);
    let mut cfg = Ini::new_cs();
    cfg.set_comment_symbols(&[';', '#', ':']);

    cfg.read(decoded_string).map_err(|s| anyhow!("Error reading ini: {}", s))?;

    modifier(&mut cfg)?;

    let mut write_options = WriteOptions::default();
    write_options.space_around_delimiters = true;
    write_options.blank_lines_between_sections = 1;
    let new_string = cfg.pretty_writes(&write_options);
    if new_string.as_bytes().contains(&0) {
        return Err(anyhow!("Modified ini for {} contains a NUL byte", file_name));
    }

    let new_data = alloc_text_data(new_string.as_bytes());
    install_data(file_name, new_data, new_string.len(), true)
}

/// Parses the resource `file_name` as an animation, applies `modifier` and installs the result as the resource's data.
/// On any error the resource is left as it was.
pub fn modify_ztfile_as_animation<F>(file_name: &str, modifier: F) -> anyhow::Result<()>
where
    F: Fn(&mut Animation) -> anyhow::Result<()>,
{
    let (_hold, resource_ptr) = ResourceHold::acquire(file_name)?;
    let file = unsafe { ref_from_memory::<BFResourcePtr>(resource_ptr) };

    let old_data = unsafe { std::slice::from_raw_parts(file.data_ptr as *const u8, file.content_size as usize) };
    let mut animation = Animation::parse(old_data)?;

    modifier(&mut animation)?;

    let (new_animation_bytes, length) = animation.write()?;
    if new_animation_bytes.len() != length {
        return Err(anyhow!("Animation writer reported {} bytes for {} but produced {}", length, file_name, new_animation_bytes.len()));
    }
    let new_data = alloc_binary_data(new_animation_bytes.into_boxed_slice());
    install_data(file_name, new_data, length, false)
}

pub fn ztfile_to_raw_resource(path: &str, file_name: String, ztfile: ZTFile) -> anyhow::Result<(String, ZTFileType, u32)> {
    let mut ztd_path = path.to_string();
    ztd_path = ztd_path.replace('\\', "/").replace("./", "zip::./");
    let lowercase_filename = file_name.to_lowercase();

    let bf_zip_name = CString::new(ztd_path.clone()).with_context(|| format!("Error converting zip name to CString: {}", ztd_path))?;

    let bf_resource_name = CString::new(lowercase_filename.clone()).with_context(|| format!("Error converting resource name to CString: {}", lowercase_filename))?;

    let (type_, data_ptr, content_size) = match ztfile {
        ZTFile::Text(data, type_, _) => (type_, alloc_text_data(data.as_bytes()), data.as_bytes().len()),
        ZTFile::RawBytes(data, type_, _) if type_.is_text() => (type_, alloc_text_data(&data), data.len()),
        ZTFile::RawBytes(data, type_, _) => {
            let len = data.len();
            (type_, alloc_binary_data(data), len)
        }
    };

    let resource_ptr = Box::into_raw(Box::new(BFResourcePtr {
        num_refs: 100, // We set this very high to prevent the game from unloading the resource
        bf_zip_name: bf_zip_name.into(),
        bf_resource_name: bf_resource_name.into(),
        data_ptr,
        content_size: content_size as u32,
        _live: Default::default(),
    }));

    Ok((lowercase_filename, type_, resource_ptr as _))
}

//! Decodes pictures through macOS, so every format the Mac can open works, including HEIC.

use core_foundation::base::{CFType, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::data::{CFData, CFDataRef};
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use core_foundation::url::{CFURLRef, CFURL};
use std::ffi::c_void;
use std::path::Path;

type Ref = *const c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[link(name = "ImageIO", kind = "framework")]
extern "C" {
    static kCGImageSourceCreateThumbnailFromImageAlways: CFStringRef;
    static kCGImageSourceCreateThumbnailWithTransform: CFStringRef;
    static kCGImageSourceThumbnailMaxPixelSize: CFStringRef;
    static kCGImagePropertyPixelWidth: CFStringRef;
    static kCGImagePropertyPixelHeight: CFStringRef;
    fn CGImageSourceCreateWithURL(url: CFURLRef, options: CFDictionaryRef) -> Ref;
    fn CGImageSourceCreateWithData(data: CFDataRef, options: CFDictionaryRef) -> Ref;
    fn CGImageSourceCreateThumbnailAtIndex(source: Ref, index: usize, options: CFDictionaryRef) -> Ref;
    fn CGImageSourceCopyPropertiesAtIndex(source: Ref, index: usize, options: CFDictionaryRef) -> CFDictionaryRef;
    fn CGImageDestinationCreateWithData(data: Ref, kind: CFStringRef, count: usize, options: CFDictionaryRef) -> Ref;
    fn CGImageDestinationAddImage(destination: Ref, image: Ref, options: CFDictionaryRef);
    fn CGImageDestinationFinalize(destination: Ref) -> bool;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGColorSpaceCreateDeviceGray() -> Ref;
    fn CGBitmapContextCreate(data: *mut u8, w: usize, h: usize, bits: usize, row: usize, space: Ref, info: u32) -> Ref;
    fn CGContextSetInterpolationQuality(context: Ref, quality: i32);
    fn CGContextDrawImage(context: Ref, rect: Rect, image: Ref);
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(r: Ref);
    fn CFDataCreateMutable(allocator: Ref, capacity: isize) -> Ref;
}

/// Releases what a Create or Copy function returned. Never holds null.
struct Owned(Ref);
impl Owned {
    fn new(r: Ref) -> Option<Self> {
        (!r.is_null()).then_some(Owned(r))
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: non-null and owned, by construction.
        unsafe { CFRelease(self.0) }
    }
}

/// A picture reduced to what is needed to recognise it.
#[derive(Clone)]
pub struct Look {
    pub width: u32,
    pub height: u32,
    /// Which of each pair of neighbouring areas is brighter.
    hash: u64,
    tone: [u8; 256],
    pub sharp: f32,
}

impl Look {
    pub fn like(&self, o: &Look) -> bool {
        let shape = |l: &Look| l.width as f32 / l.height.max(1) as f32;
        let tone: u32 = self.tone.iter().zip(&o.tone).map(|(a, b)| a.abs_diff(*b) as u32).sum();
        (self.hash ^ o.hash).count_ones() <= 8 && tone / 256 < 14 && (shape(self) / shape(o) - 1.0).abs() < 0.03
    }
}

fn open(path: &Path) -> Option<Owned> {
    let url = CFURL::from_path(path, false)?;
    // SAFETY: the URL is valid; null options are allowed.
    Owned::new(unsafe { CGImageSourceCreateWithURL(url.as_concrete_TypeRef(), std::ptr::null()) })
}

fn thumb(source: &Owned, px: i32) -> Option<Owned> {
    // SAFETY: the keys are constants exported by ImageIO, and the source is valid.
    unsafe {
        let key = |k| CFString::wrap_under_get_rule(k);
        let options = CFDictionary::from_CFType_pairs(&[
            (key(kCGImageSourceCreateThumbnailFromImageAlways), CFBoolean::true_value().as_CFType()),
            (key(kCGImageSourceCreateThumbnailWithTransform), CFBoolean::true_value().as_CFType()),
            (key(kCGImageSourceThumbnailMaxPixelSize), CFNumber::from(px).as_CFType()),
        ]);
        Owned::new(CGImageSourceCreateThumbnailAtIndex(source.0, 0, options.as_concrete_TypeRef()))
    }
}

fn gray<const N: usize>(image: &Owned, w: usize, h: usize) -> Option<[u8; N]> {
    assert_eq!(N, w * h);
    let mut px = [0u8; N];
    // SAFETY: the buffer is w*h bytes, one per pixel, and outlives the context.
    unsafe {
        let space = Owned::new(CGColorSpaceCreateDeviceGray())?;
        let context = Owned::new(CGBitmapContextCreate(px.as_mut_ptr(), w, h, 8, w, space.0, 0))?;
        CGContextSetInterpolationQuality(context.0, 3);
        CGContextDrawImage(context.0, Rect { x: 0.0, y: 0.0, w: w as f64, h: h as f64 }, image.0);
    }
    Some(px)
}

pub fn look(path: &Path) -> Option<Look> {
    look_at(open(path)?)
}

pub fn look_data(bytes: &[u8]) -> Option<Look> {
    let data = CFData::from_buffer(bytes);
    // SAFETY: ImageIO retains the data it needs.
    look_at(Owned::new(unsafe { CGImageSourceCreateWithData(data.as_concrete_TypeRef(), std::ptr::null()) })?)
}

fn look_at(source: Owned) -> Option<Look> {
    // SAFETY: a Copy function, so the dictionary is ours; the keys are ImageIO constants.
    let (width, height) = unsafe {
        let d = CGImageSourceCopyPropertiesAtIndex(source.0, 0, std::ptr::null());
        if d.is_null() {
            return None;
        }
        let d: CFDictionary<CFString, CFType> = CFDictionary::wrap_under_create_rule(d);
        let n = |k| d.find(CFString::wrap_under_get_rule(k)).and_then(|v| v.downcast::<CFNumber>()).and_then(|n| n.to_i64()).unwrap_or(0) as u32;
        (n(kCGImagePropertyPixelWidth), n(kCGImagePropertyPixelHeight))
    };
    let image = thumb(&source, 256)?;
    let d: [u8; 72] = gray(&image, 9, 8)?;
    let hash = (0..64).fold(0u64, |h, i| h << 1 | (d[i / 8 * 9 + i % 8] < d[i / 8 * 9 + i % 8 + 1]) as u64);
    let s: [u8; 16384] = gray(&image, 128, 128)?;
    let edge = |i: usize| 4.0 * s[i] as f32 - s[i - 1] as f32 - s[i + 1] as f32 - s[i - 128] as f32 - s[i + 128] as f32;
    let inner = (1..127).flat_map(|y| (1..127).map(move |x| y * 128 + x));
    let sharp = inner.map(|i| edge(i).powi(2)).sum::<f32>() / (126.0 * 126.0);
    Some(Look { width, height, hash, tone: gray(&image, 16, 16)?, sharp })
}

/// A small JPEG for the interface.
pub fn thumbnail(path: &Path, px: i32) -> Option<Vec<u8>> {
    jpeg(&thumb(&open(path)?, px)?)
}

pub fn thumbnail_data(bytes: &[u8], px: i32) -> Option<Vec<u8>> {
    let data = CFData::from_buffer(bytes);
    // SAFETY: as in `look_data`.
    let source = Owned::new(unsafe { CGImageSourceCreateWithData(data.as_concrete_TypeRef(), std::ptr::null()) })?;
    jpeg(&thumb(&source, px)?)
}

fn jpeg(image: &Owned) -> Option<Vec<u8>> {
    let kind = CFString::from_static_string("public.jpeg");
    // SAFETY: the data is created here and wrapped so that it is released once.
    unsafe {
        let data = CFDataCreateMutable(std::ptr::null(), 0);
        let out = CFData::wrap_under_create_rule(data as CFDataRef);
        let destination = Owned::new(CGImageDestinationCreateWithData(data, kind.as_concrete_TypeRef(), 1, std::ptr::null()))?;
        CGImageDestinationAddImage(destination.0, image.0, std::ptr::null());
        CGImageDestinationFinalize(destination.0).then(|| out.bytes().to_vec())
    }
}
